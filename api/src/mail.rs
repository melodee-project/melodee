//! SMTP delivery for one-time authentication mail (S3-01).
//!
//! The raw one-time token is placed only in the message body/link handed to the
//! relay; it is never logged. Plaintext SMTP is refused unless the relay host is
//! loopback, so credentials and tokens cannot be sent unencrypted to a remote host.

use std::sync::Arc;

use lettre::message::Mailbox;
use lettre::transport::smtp::authentication::Credentials;
use lettre::transport::smtp::client::Tls;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use melodee_domain::reporting::Timestamp;

use crate::auth::magic_link::{MagicLinkDelivery, MagicLinkPurpose};
use crate::config::{SmtpSettings, SmtpTls};

/// Mail configuration/delivery failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MailError {
    /// Configuration is invalid for safe delivery.
    Config(String),
    /// The relay rejected/failed the message.
    Send(String),
}

impl MailError {
    /// Stable reason code.
    #[must_use]
    pub fn reason_code(&self) -> &'static str {
        match self {
            Self::Config(_) => "mail.config",
            Self::Send(_) => "mail.send",
        }
    }
}

impl core::fmt::Display for MailError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Config(detail) => write!(formatter, "mail configuration: {detail}"),
            Self::Send(detail) => write!(formatter, "mail delivery failed: {detail}"),
        }
    }
}

impl core::error::Error for MailError {}

fn loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "::1" | "localhost")
}

/// Build the confirmation link for a purpose.
#[must_use]
pub fn link_for(base: &str, purpose: MagicLinkPurpose, token: &str) -> String {
    let path = match purpose {
        MagicLinkPurpose::SignIn => "auth/magic-links/confirm",
        MagicLinkPurpose::VerifyContact => "auth/contacts/verify",
        MagicLinkPurpose::Recovery => "auth/recovery/confirm",
    };
    format!("{}/{path}?token={token}", base.trim_end_matches('/'))
}

fn subject(purpose: MagicLinkPurpose) -> &'static str {
    match purpose {
        MagicLinkPurpose::SignIn => "Your Melodee sign-in link",
        MagicLinkPurpose::VerifyContact => "Verify your Melodee email",
        MagicLinkPurpose::Recovery => "Recover your Melodee account",
    }
}

/// Build an asynchronous SMTP delivery from validated settings.
///
/// # Errors
/// Returns [`MailError::Config`] for an invalid sender or unsafe plaintext relay.
fn transport(settings: &SmtpSettings) -> Result<AsyncSmtpTransport<Tokio1Executor>, MailError> {
    if settings.tls == SmtpTls::None && !loopback(&settings.host) && !settings.allow_plaintext {
        return Err(MailError::Config(
            "plaintext SMTP is only allowed for a loopback relay or an explicitly              allowed development host"
                .to_owned(),
        ));
    }
    let credentials = settings.username.as_ref().map(|username| {
        let password = settings
            .password
            .as_ref()
            .map_or_else(String::new, |value| value.expose().to_owned());
        Credentials::new(username.clone(), password)
    });
    let builder = match settings.tls {
        SmtpTls::StartTls => AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&settings.host)
            .map_err(|error| MailError::Config(error.to_string()))?,
        SmtpTls::Implicit => AsyncSmtpTransport::<Tokio1Executor>::relay(&settings.host)
            .map_err(|error| MailError::Config(error.to_string()))?,
        SmtpTls::None => {
            AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(&settings.host).tls(Tls::None)
        }
    };
    let mut builder = builder.port(settings.port);
    if let Some(credentials) = credentials {
        builder = builder.credentials(credentials);
    }
    Ok(builder.build())
}

/// Send one operational notification email to a verified contact address.
///
/// Only sanitized summaries are sent; tokens and listener data never reach this
/// path. TLS/plaintext rules are the same as authentication mail.
///
/// # Errors
/// Returns [`MailError`] for invalid settings/recipients or a relay failure.
pub async fn send_notification(
    settings: &SmtpSettings,
    to: &str,
    subject: &str,
    body: &str,
) -> Result<(), MailError> {
    let mailer = transport(settings)?;
    let from: Mailbox = settings
        .from
        .parse()
        .map_err(|_| MailError::Config("sender address is invalid".to_owned()))?;
    let recipient: Mailbox = to
        .parse()
        .map_err(|_| MailError::Config("recipient address is invalid".to_owned()))?;
    let message = Message::builder()
        .from(from)
        .to(recipient)
        .subject(subject)
        .body(body.to_owned())
        .map_err(|error| MailError::Send(error.to_string()))?;
    mailer
        .send(message)
        .await
        .map_err(|error| MailError::Send(error.to_string()))?;
    Ok(())
}

/// Build an asynchronous SMTP delivery from validated settings.
///
/// # Errors
/// Returns [`MailError::Config`] for an invalid sender or unsafe plaintext relay.
pub fn build_delivery(settings: &SmtpSettings) -> Result<MagicLinkDelivery, MailError> {
    if settings.tls == SmtpTls::None && !loopback(&settings.host) && !settings.allow_plaintext {
        return Err(MailError::Config(
            "plaintext SMTP is only allowed for a loopback relay or an explicitly              allowed development host"
                .to_owned(),
        ));
    }
    let from: Mailbox = settings
        .from
        .parse()
        .map_err(|_| MailError::Config("sender address is invalid".to_owned()))?;
    let mailer = transport(settings)?;
    let base = settings.public_base_url.clone();
    Ok(Arc::new(
        move |to: String, token: String, purpose: MagicLinkPurpose, expires: Timestamp| {
            let mailer = mailer.clone();
            let from = from.clone();
            let base = base.clone();
            Box::pin(async move {
                let recipient: Mailbox = to
                    .parse()
                    .map_err(|_| "recipient address is invalid".to_owned())?;
                let link = link_for(&base, purpose, &token);
                let body = format!(
                    "{}\n\nThis one-time link expires at epoch milliseconds {}.\n\n{}\n\nIf you did not request this, you can ignore the message.\n",
                    subject(purpose),
                    expires.as_millis(),
                    link
                );
                let message = Message::builder()
                    .from(from)
                    .to(recipient)
                    .subject(subject(purpose))
                    .body(body)
                    .map_err(|error| error.to_string())?;
                mailer
                    .send(message)
                    .await
                    .map_err(|error| error.to_string())?;
                Ok(())
            })
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{SmtpPassword, SmtpSettings, SmtpTls};

    fn settings(host: &str, tls: SmtpTls) -> SmtpSettings {
        SmtpSettings {
            host: host.to_owned(),
            port: 2525,
            username: None,
            password: Some(SmtpPassword::from_test("secret")),
            from: "melodee@example.test".to_owned(),
            tls,
            public_base_url: "https://music.example.test".to_owned(),
            allow_plaintext: false,
        }
    }

    #[test]
    fn links_are_purpose_specific_and_trim_base() {
        assert_eq!(
            link_for(
                "https://music.example.test/",
                MagicLinkPurpose::SignIn,
                "abc"
            ),
            "https://music.example.test/auth/magic-links/confirm?token=abc"
        );
        assert_eq!(
            link_for(
                "https://music.example.test",
                MagicLinkPurpose::Recovery,
                "abc"
            ),
            "https://music.example.test/auth/recovery/confirm?token=abc"
        );
        assert_eq!(
            link_for(
                "https://music.example.test",
                MagicLinkPurpose::VerifyContact,
                "abc"
            ),
            "https://music.example.test/auth/contacts/verify?token=abc"
        );
    }

    #[tokio::test]
    async fn delivery_reaches_a_controlled_local_smtp_relay() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let port = listener.local_addr().expect("address").port();
        let captured = Arc::new(std::sync::Mutex::new(String::new()));
        let sink = Arc::clone(&captured);
        let server = tokio::spawn(async move {
            let (stream, _) = listener.accept().await.expect("accept");
            let (read, mut write) = tokio::io::split(stream);
            let mut reader = BufReader::new(read);
            write
                .write_all(b"220 test.local ESMTP\r\n")
                .await
                .expect("greeting");
            let mut line = String::new();
            let mut in_data = false;
            loop {
                line.clear();
                if reader.read_line(&mut line).await.expect("read") == 0 {
                    break;
                }
                if in_data {
                    if line == ".\r\n" {
                        in_data = false;
                        write.write_all(b"250 queued\r\n").await.expect("queued");
                    } else {
                        sink.lock().expect("sink").push_str(&line);
                    }
                    continue;
                }
                let upper = line.to_ascii_uppercase();
                if upper.starts_with("EHLO") || upper.starts_with("HELO") {
                    write
                        .write_all(b"250-test.local\r\n250 8BITMIME\r\n")
                        .await
                        .expect("ehlo");
                } else if upper.starts_with("MAIL FROM") || upper.starts_with("RCPT TO") {
                    write.write_all(b"250 ok\r\n").await.expect("mail");
                } else if upper.starts_with("DATA") {
                    in_data = true;
                    write.write_all(b"354 send data\r\n").await.expect("data");
                } else if upper.starts_with("QUIT") {
                    write.write_all(b"221 bye\r\n").await.expect("quit");
                    break;
                } else {
                    write.write_all(b"250 ok\r\n").await.expect("ok");
                }
            }
        });

        let mut config = settings("127.0.0.1", SmtpTls::None);
        config.port = port;
        config.password = None;
        let delivery = build_delivery(&config).expect("delivery");
        tokio::time::timeout(
            std::time::Duration::from_secs(5),
            delivery(
                "listener@example.test".to_owned(),
                "one-time-token".to_owned(),
                MagicLinkPurpose::SignIn,
                Timestamp::from_millis(1_700_000_600_000),
            ),
        )
        .await
        .expect("timeout")
        .expect("delivered");
        server.await.expect("server");
        let body = captured.lock().expect("sink").clone();
        assert!(body.contains("one-time-token"), "{body}");
        assert!(body.contains("auth/magic-links/confirm"), "{body}");
    }

    #[test]
    fn plaintext_development_relay_requires_the_explicit_allowlist() {
        let mut config = settings("mailpit", SmtpTls::None);
        assert!(matches!(build_delivery(&config), Err(MailError::Config(_))));
        config.allow_plaintext = true;
        assert!(build_delivery(&config).is_ok());
    }

    #[test]
    fn plaintext_remote_relay_is_refused() {
        assert!(matches!(
            build_delivery(&settings("smtp.example.test", SmtpTls::None)),
            Err(MailError::Config(_))
        ));
        assert!(build_delivery(&settings("127.0.0.1", SmtpTls::None)).is_ok());
    }
}
