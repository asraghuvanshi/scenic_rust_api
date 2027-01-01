use std::time::Duration;

use resend_rs::Resend;
use resend_rs::types::CreateEmailBaseOptions;

use crate::config::Config;
use crate::error::{AppError, ErrorCode};
use crate::services::otp::Purpose;

const SEND_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Clone)]
pub enum Mailer {
    Resend { client: Resend, from: String },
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

    pub async fn send_otp(
        &self,
        to: &str,
        code: &str,
        valid_minutes: i64,
        purpose: Purpose,
    ) -> Result<(), AppError> {
        let (client, from) = match self {
            Mailer::Resend { client, from } => (client, from),
            Mailer::LogOnly => {
                tracing::info!(%to, %code, purpose = purpose.as_str(), "Email not sent (no RESEND_API_KEY): OTP code");
                return Ok(());
            }
        };

        let (subject, intro, ignore) = match purpose {
            Purpose::VerifyEmail => (
                format!("{code} is your Scenic verification code"),
                "Your Scenic verification code is",
                "If you did not sign up for Scenic, you can ignore this email.",
            ),
            Purpose::ResetPassword => (
                format!("{code} is your Scenic password reset code"),
                "Your Scenic password reset code is",
                "If you did not ask to reset your password, you can ignore this email: \
                 your password stays the same.",
            ),
        };
        let text = format!("{intro} {code}.\n\nIt expires in {valid_minutes} minutes. {ignore}");
        let html = format!(
            "<p>{intro}:</p>\
             <p style=\"font-size:28px;font-weight:bold;letter-spacing:4px\">{code}</p>\
             <p>It expires in {valid_minutes} minutes. {ignore}</p>"
        );
        let email = CreateEmailBaseOptions::new(from, [to], subject)
            .with_text(&text)
            .with_html(&html);

        let failed = || {
            AppError::new(
                ErrorCode::ServiceUnavailable,
                "Could not send the email, please try again",
            )
        };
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
