//! Where photos live: a folder on local disk (`STORAGE=local`, for
//! development) or Cloudflare R2 (`STORAGE=r2`). Handlers only deal in storage
//! keys such as `posts/<uuid>.jpg`, which are the same in both.
//!
//! On R2, post photos go to the public bucket and profile photos to the
//! private one, readable only through signed links that expire. On local disk
//! everything is served at `/uploads`, protected only by its random name.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::http::Method;
use object_store::aws::{AmazonS3, AmazonS3Builder};
use object_store::path::Path as ObjectPath;
use object_store::signer::Signer;
use object_store::{
    Attribute, Attributes, ClientOptions, ObjectStore, ObjectStoreExt, PutOptions, RetryConfig,
};
use uuid::Uuid;

use crate::config::{R2Config, StorageConfig};
use crate::error::{AppError, AppResult, ErrorCode};
use crate::services::images::ProcessedPhoto;

/// URL prefix local files are served under (see routes.rs).
pub const PUBLIC_PREFIX: &str = "/uploads";

const SIGNED_URL_VALID: Duration = Duration::from_secs(60 * 60);
/// The same link is handed out again for this long, so the app can cache the
/// photo by its URL. Every link still has at least 30 minutes left.
const SIGNED_URL_REUSE: Duration = Duration::from_secs(30 * 60);
const MAX_CACHED_URLS: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Folder {
    /// Shown to every member in the feed.
    Posts,
    /// Members' own photos.
    Profiles,
}

impl Folder {
    fn name(self) -> &'static str {
        match self {
            Folder::Posts => "posts",
            Folder::Profiles => "profiles",
        }
    }
}

/// Storage keys of one saved photo.
#[derive(Debug, Clone)]
pub struct SavedPhoto {
    pub key: String,
    pub thumb_key: String,
}

#[derive(Clone)]
pub struct Storage(Arc<Backend>);

enum Backend {
    Local { root: PathBuf },
    R2(Box<R2>),
}

struct R2 {
    public: AmazonS3,
    private: AmazonS3,
    /// Address of the public bucket; signed links are used without one.
    public_url: Option<String>,
    signed_urls: Mutex<HashMap<String, (String, Instant)>>,
}

impl R2 {
    fn bucket(&self, key: &str) -> &AmazonS3 {
        if is_public(key) { &self.public } else { &self.private }
    }
}

/// Anything not known to be public is treated as private.
fn is_public(key: &str) -> bool {
    key.starts_with("posts/")
}

impl Storage {
    pub fn from_config(config: &StorageConfig) -> Self {
        Storage(Arc::new(match config {
            StorageConfig::Local { upload_dir } => {
                tracing::info!("Photos are stored on local disk in {upload_dir}");
                Backend::Local { root: PathBuf::from(upload_dir) }
            }
            StorageConfig::R2(r2) => {
                tracing::info!("Photos are stored in Cloudflare R2");
                if r2.public_url.is_none() {
                    tracing::warn!("R2_PUBLIC_URL is not set: post photos use signed links");
                }
                Backend::R2(Box::new(R2 {
                    public: bucket(r2, &r2.public_bucket),
                    private: bucket(r2, &r2.private_bucket),
                    public_url: r2.public_url.clone(),
                    signed_urls: Mutex::default(),
                }))
            }
        }))
    }

    /// The folder to serve at `/uploads`, when files are on local disk.
    pub fn local_root(&self) -> Option<&Path> {
        match &*self.0 {
            Backend::Local { root } => Some(root),
            Backend::R2(_) => None,
        }
    }

    /// Saves both sizes; if either fails, neither is kept.
    pub async fn save_photo(&self, folder: Folder, photo: ProcessedPhoto) -> AppResult<SavedPhoto> {
        let id = Uuid::new_v4();
        let saved = SavedPhoto {
            key: format!("{}/{id}.jpg", folder.name()),
            thumb_key: format!("{}/{id}_thumb.jpg", folder.name()),
        };
        let (full, thumb) = tokio::join!(
            self.put(&saved.key, photo.full),
            self.put(&saved.thumb_key, photo.thumb)
        );
        if let Err(err) = full.and(thumb) {
            self.delete_photo(&saved).await;
            return Err(err);
        }
        Ok(saved)
    }

    /// Best effort: a file left behind is only wasted space.
    pub async fn delete_photo(&self, photo: &SavedPhoto) {
        tokio::join!(self.delete(&photo.key), self.delete(&photo.thumb_key));
    }

    async fn put(&self, key: &str, bytes: Vec<u8>) -> AppResult<()> {
        match &*self.0 {
            Backend::Local { root } => {
                let path = root.join(key);
                if let Some(parent) = path.parent() {
                    tokio::fs::create_dir_all(parent).await.map_err(|err| {
                        AppError::internal(format!("Could not create {parent:?}: {err}"))
                    })?;
                }
                tokio::fs::write(&path, bytes)
                    .await
                    .map_err(|err| AppError::internal(format!("Could not write {path:?}: {err}")))
            }
            Backend::R2(r2) => {
                let visibility = if is_public(key) { "public" } else { "private" };
                let mut attributes = Attributes::new();
                attributes.insert(Attribute::ContentType, "image/jpeg".into());
                attributes.insert(
                    Attribute::CacheControl,
                    format!("{visibility}, max-age=86400").into(),
                );
                let options = PutOptions { attributes, ..Default::default() };
                r2.bucket(key)
                    .put_opts(&ObjectPath::from(key), bytes.into(), options)
                    .await
                    .map_err(|err| {
                        tracing::error!("Could not upload {key} to R2: {err}");
                        AppError::new(
                            ErrorCode::ServiceUnavailable,
                            "Could not save the photo, please try again",
                        )
                    })?;
                Ok(())
            }
        }
    }

    async fn delete(&self, key: &str) {
        let result = match &*self.0 {
            Backend::Local { root } => match tokio::fs::remove_file(root.join(key)).await {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => Err(err.to_string()),
                _ => Ok(()),
            },
            Backend::R2(r2) => match r2.bucket(key).delete(&ObjectPath::from(key)).await {
                Err(err) if !matches!(err, object_store::Error::NotFound { .. }) => {
                    Err(err.to_string())
                }
                _ => Ok(()),
            },
        };
        if let Err(err) = result {
            tracing::warn!("Could not delete photo {key}: {err}");
        }
    }

    /// What the app loads the photo from: a path to append to the API base URL
    /// on local disk, a full URL on R2. Signing is local, with no network call.
    pub async fn url(&self, key: &str) -> AppResult<String> {
        let r2 = match &*self.0 {
            Backend::Local { .. } => return Ok(format!("{PUBLIC_PREFIX}/{key}")),
            Backend::R2(r2) => r2,
        };
        if is_public(key) {
            if let Some(base) = &r2.public_url {
                return Ok(format!("{base}/{key}"));
            }
        }

        if let Some((url, signed_at)) = lock(&r2.signed_urls).get(key) {
            if signed_at.elapsed() < SIGNED_URL_REUSE {
                return Ok(url.clone());
            }
        }
        let url = r2
            .bucket(key)
            .signed_url(Method::GET, &ObjectPath::from(key), SIGNED_URL_VALID)
            .await
            .map_err(|err| AppError::internal(format!("Could not sign a link to {key}: {err}")))?
            .to_string();

        let mut cache = lock(&r2.signed_urls);
        if cache.len() >= MAX_CACHED_URLS {
            cache.retain(|_, (_, signed_at)| signed_at.elapsed() < SIGNED_URL_REUSE);
            if cache.len() >= MAX_CACHED_URLS {
                cache.clear();
            }
        }
        cache.insert(key.to_string(), (url.clone(), Instant::now()));
        Ok(url)
    }

    /// `url`, for a photo that may not exist.
    pub async fn url_opt(&self, key: Option<&str>) -> AppResult<Option<String>> {
        match key {
            Some(key) => self.url(key).await.map(Some),
            None => Ok(None),
        }
    }
}

/// The cache stays usable even if a thread panicked while holding it.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn bucket(config: &R2Config, name: &str) -> AmazonS3 {
    AmazonS3Builder::new()
        .with_endpoint(&config.endpoint)
        .with_region("auto")
        .with_bucket_name(name)
        .with_access_key_id(&config.access_key_id)
        .with_secret_access_key(&config.secret_access_key)
        .with_client_options(
            ClientOptions::new()
                .with_timeout(Duration::from_secs(30))
                // Only a local test server is reached over plain HTTP.
                .with_allow_http(config.endpoint.starts_with("http://")),
        )
        // Give up before the upload request itself times out.
        .with_retry(RetryConfig {
            max_retries: 2,
            retry_timeout: Duration::from_secs(40),
            ..Default::default()
        })
        .build()
        .unwrap_or_else(|err| panic!("The R2 settings are not valid: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r2(public_url: Option<&str>) -> Storage {
        Storage::from_config(&StorageConfig::R2(R2Config {
            endpoint: "https://account.r2.cloudflarestorage.com".to_string(),
            access_key_id: "test-key".to_string(),
            secret_access_key: "test-secret".to_string(),
            public_bucket: "pub".to_string(),
            private_bucket: "priv".to_string(),
            public_url: public_url.map(str::to_string),
        }))
    }

    #[tokio::test]
    async fn local_urls_are_paths() {
        let storage = Storage::from_config(&StorageConfig::Local { upload_dir: "x".to_string() });
        assert_eq!(storage.url("posts/a.jpg").await.unwrap(), "/uploads/posts/a.jpg");
    }

    #[tokio::test]
    async fn profile_photos_are_always_signed() {
        let storage = r2(Some("https://photos.example.com"));
        assert_eq!(
            storage.url("posts/a.jpg").await.unwrap(),
            "https://photos.example.com/posts/a.jpg"
        );
        let url = storage.url("profiles/a.jpg").await.unwrap();
        assert!(
            url.starts_with("https://account.r2.cloudflarestorage.com/priv/profiles/a.jpg?"),
            "{url}"
        );
        assert!(url.contains("X-Amz-Signature=") && url.contains("X-Amz-Expires=3600"), "{url}");
        assert!(!url.contains("test-secret"));
        assert_eq!(storage.url("profiles/a.jpg").await.unwrap(), url, "link should be reused");
    }

    #[tokio::test]
    async fn post_photos_are_signed_without_a_public_url() {
        let url = r2(None).url("posts/a.jpg").await.unwrap();
        assert!(url.contains("/pub/posts/a.jpg?") && url.contains("X-Amz-Signature="), "{url}");
    }
}
