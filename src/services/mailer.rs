//! Sends email through Resend (https://resend.com).

use std::time::Duration;

use resend_rs::Resend;
use resend_rs::types::CreateEmailBaseOptions;

use crate::config::Config;
use crate::error::AppError;

/// Resend normally answers in well under a second. Without a limit a hung
/// connection would hold the request until the 10 s request timeout.
const SEND_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub enum Mailer {
    Resend { client: Resend, from: String },
    /// No API key configured: emails are written to the log instead.
    LogOnly,
}

impl Mailer {
    pub fn from_config(config: &Config) -> Self {
        match &config.resend_api_key {
            Some(key) => Mailer::Resend {
                client: Resend::new(key),
                from: config.email_from.clone(),
            },
            None => {
                tracing::warn!("RESEND_API_KEY is not set: emails will be logged, not sent");
                Mailer::LogOnly
            }
        }
    }

    pub async fn send_otp(&self, to: &str, code: &str, valid_minutes: i64) -> Result<(), AppError> {
        let (client, from) = match self {
            Mailer::Resend { client, from } => (client, from),
            Mailer::LogOnly => {
                tracing::info!(%to, %code, "Email not sent (no RESEND_API_KEY): OTP code");
                return Ok(());
            }
        };

        let subject = format!("{code} is your Scenic verification code");
        let text = format!(
            "Your Scenic verification code is {code}.\n\n\
             It expires in {valid_minutes} minutes. If you did not sign up for Scenic, \
             you can ignore this email."
        );
        let html = format!(
            "<p>Your Scenic verification code is:</p>\
             <p style=\"font-size:28px;font-weight:bold;letter-spacing:4px\">{code}</p>\
             <p>It expires in {valid_minutes} minutes. If you did not sign up for Scenic, \
             you can ignore this email.</p>"
        );
        let email = CreateEmailBaseOptions::new(from, [to], subject)
            .with_text(&text)
            .with_html(&html);

        let failed = || AppError::Unavailable(
            "Could not send the verification email, please try again".to_string(),
        );
        match tokio::time::timeout(SEND_TIMEOUT, client.emails.send(email)).await {
            Ok(Ok(_)) => Ok(()),
            Ok(Err(err)) => {
                tracing::error!(%to, "Resend failed: {err}");
                Err(failed())
            }
            Err(_) => {
                tracing::error!(%to, "Resend did not answer within {SEND_TIMEOUT:?}");
                Err(failed())
            }
        }
    }
}
