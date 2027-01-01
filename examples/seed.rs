//! Loads dummy members, posts, likes and comments for development.
//!
//!     cargo run --example seed
//!
//! Applies any pending migrations, then replaces the previous seed data
//! (accounts ending in @seed.scenic.test) and copies the sample photos into
//! UPLOAD_DIR. Real accounts are never touched. Not for production.

use std::path::Path;

use argon2::Argon2;
use argon2::password_hash::PasswordHasher;
use sqlx::postgres::PgPoolOptions;

const SEED_SQL: &str = include_str!("../seeds/dev_seed.sql");
const PHOTOS_DIR: &str = "seeds/photos";
/// Every seed account can log in with this.
const SEED_PASSWORD: &str = "Seed@12345";

#[tokio::main]
async fn main() {
    dotenvy::dotenv().ok();
    let database_url = std::env::var("DATABASE_URL").expect("DATABASE_URL must be set");
    let upload_dir = std::env::var("UPLOAD_DIR").unwrap_or_else(|_| "uploads".to_string());

    let db = PgPoolOptions::new()
        .max_connections(1)
        .connect(&database_url)
        .await
        .expect("Could not connect to PostgreSQL");

    sqlx::migrate!("./migrations")
        .run(&db)
        .await
        .expect("Failed to run migrations");

    let hash = Argon2::default()
        .hash_password(SEED_PASSWORD.as_bytes())
        .expect("Could not hash the seed password")
        .to_string();
    let sql = SEED_SQL.replace("{{PASSWORD_HASH}}", &hash);

    let mut tx = db.begin().await.expect("Could not start a transaction");
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(&mut *tx)
        .await
        .expect("Seeding failed");
    tx.commit().await.expect("Could not commit the seed data");

    let copied = copy_photos(Path::new(&upload_dir).join("posts").as_path()).await;

    let counts: (i64, i64, i64, i64) = sqlx::query_as(
        "SELECT
            (SELECT COUNT(*) FROM users WHERE email LIKE '%@seed.scenic.test'),
            (SELECT COUNT(*) FROM posts p JOIN users u ON u.id = p.user_id WHERE u.email LIKE '%@seed.scenic.test'),
            (SELECT COUNT(*) FROM post_likes l JOIN users u ON u.id = l.user_id WHERE u.email LIKE '%@seed.scenic.test'),
            (SELECT COUNT(*) FROM post_comments c JOIN users u ON u.id = c.user_id WHERE u.email LIKE '%@seed.scenic.test')",
    )
    .fetch_one(&db)
    .await
    .expect("Could not count the seed data");

    println!("Seeded {} members, {} posts, {} likes, {} comments; copied {copied} photos.", counts.0, counts.1, counts.2, counts.3);
    if std::env::var("STORAGE").is_ok_and(|s| s.trim() == "r2") {
        println!("STORAGE=r2: seed photos were only copied to local disk, so they will not load.");
    }
    println!("Log in as any of them, e.g. arjun.malhotra@seed.scenic.test / {SEED_PASSWORD}");
}

async fn copy_photos(target: &Path) -> usize {
    tokio::fs::create_dir_all(target).await.expect("Could not create the upload folder");
    let mut entries = tokio::fs::read_dir(PHOTOS_DIR).await.expect("seeds/photos is missing");
    let mut copied = 0;
    while let Some(entry) = entries.next_entry().await.expect("Could not read seeds/photos") {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with("seed-") {
            tokio::fs::copy(entry.path(), target.join(&name)).await.expect("Could not copy a photo");
            copied += 1;
        }
    }
    copied
}
