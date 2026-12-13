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
use sqlx::PgPool;

use crate::auth::magic_link::{MagicLinkDelivery, MagicLinkPurpose};
use crate::auth::mail_delivery;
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

fn now_ms() -> Timestamp {
    Timestamp::from_millis(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |duration| {
                u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
            }),
    )
}

/// Classify a relay or transport failure into a stable, non-secret reason code.
///
/// Relay responses can contain a recipient address or a server detail; only the
/// bounded code is logged or persisted, so authentication mail diagnostics and
/// logs never carry personal or secret data.
#[must_use]
pub fn delivery_reason_code(detail: &str) -> &'static str {
    // The delivery closure reports an already-classified code; keep it exact
    // instead of re-classifying a code such as `mail.connection`.
    match detail {
        "mail.timeout" => return "mail.timeout",
        "mail.refused" => return "mail.refused",
        "mail.connection" => return "mail.connection",
        "mail.tls" => return "mail.tls",
        "mail.authentication" => return "mail.authentication",
        "mail.dns" => return "mail.dns",
        "mail.recipient" => return "mail.recipient",
        "mail.send" => return "mail.send",
        _ => {}
    }
    let detail = detail.to_ascii_lowercase();
    if detail.contains("timed out") || detail.contains("timeout") {
        "mail.timeout"
    } else if detail.contains("refused") {
        "mail.refused"
    } else if detail.contains("reset")
        || detail.contains("broken pipe")
        || detail.contains("closed")
        || detail.contains("unavailable")
    {
        "mail.connection"
    } else if detail.contains("tls")
        || detail.contains("certificate")
        || detail.contains("handshake")
    {
        "mail.tls"
    } else if detail.contains("auth")
        || detail.contains("credential")
        || detail.contains("535")
        || detail.contains("530")
    {
        "mail.authentication"
    } else if detail.contains("dns")
        || detail.contains("resolve")
        || detail.contains("lookup")
        || detail.contains("name or service")
    {
        "mail.dns"
    } else if detail.contains("recipient") || detail.contains("mailbox") || detail.contains("rcpt")
    {
        "mail.recipient"
    } else {
        "mail.send"
    }
}

/// Wrap a delivery with bounded, redacted state recording for operator
/// diagnostics.
///
/// The existing delivery trait is unchanged. Only the composed delivery records
/// outcomes, and only when a database pool is available; a recording failure is
/// logged as a reason code and never changes the delivery result or the public
/// response.
#[must_use]
pub fn instrument_delivery(pool: PgPool, delivery: MagicLinkDelivery) -> MagicLinkDelivery {
    std::sync::Arc::new(
        move |to: String, token: String, purpose: MagicLinkPurpose, expires: Timestamp| {
            let pool = pool.clone();
            let inner = std::sync::Arc::clone(&delivery);
            Box::pin(async move {
                let result = inner(to, token, purpose, expires).await;
                let now = now_ms();
                let recorded = match &result {
                    Ok(()) => mail_delivery::record_success(&pool, now).await,
                    Err(detail) => {
                        let reason = delivery_reason_code(detail);
                        tracing::warn!(reason, "authentication-mail delivery failed");
                        mail_delivery::record_failure(&pool, reason, purpose.as_str(), now).await
                    }
                };
                if let Err(error) = recorded {
                    tracing::warn!(
                        reason = error.reason_code(),
                        "authentication-mail delivery state could not be recorded"
                    );
                }
                result
            })
        },
    )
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

/// Open a connection to the configured SMTP relay and close it.
///
/// This is the operational connectivity probe used by System → Doctor. It
/// performs the transport handshake (including STARTTLS/implicit TLS and
/// credentials) without sending a message. The error is a bounded, non-secret
/// reason string.
///
/// # Errors
/// Returns [`MailError`] when the transport cannot be built or the relay does not
/// complete the handshake.
pub async fn verify_connection(settings: &SmtpSettings) -> Result<(), MailError> {
    if settings.tls == SmtpTls::None && !loopback(&settings.host) && !settings.allow_plaintext {
        return Err(MailError::Config(
            "plaintext SMTP is only allowed for a loopback relay or an explicitly allowed development host"
                .to_owned(),
        ));
    }
    let mailer = transport(settings)?;
    mailer
        .test_connection()
        .await
        .map_err(|error| MailError::Send(delivery_reason_code(&error.to_string()).to_owned()))?;
    Ok(())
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
                let recipient: Mailbox = to.parse().map_err(|_| "mail.recipient".to_owned())?;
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
                    .map_err(|error| delivery_reason_code(&error.to_string()).to_owned())?;
                mailer
                    .send(message)
                    .await
                    .map_err(|error| delivery_reason_code(&error.to_string()).to_owned())?;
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
    fn relay_details_are_reduced_to_stable_non_secret_reason_codes() {
        assert_eq!(delivery_reason_code("operation timed out"), "mail.timeout");
        assert_eq!(
            delivery_reason_code("connection refused by 127.0.0.1:25"),
            "mail.refused"
        );
        assert_eq!(
            delivery_reason_code("535 authentication failed"),
            "mail.authentication"
        );
        assert_eq!(
            delivery_reason_code("tls handshake error: certificate verify failed"),
            "mail.tls"
        );
        assert_eq!(
            delivery_reason_code("rcpt to <listener@example.test>"),
            "mail.recipient"
        );
        assert_eq!(delivery_reason_code("unknown relay failure"), "mail.send");
        assert_eq!(
            delivery_reason_code("mail.connection"),
            "mail.connection",
            "an already-classified closure code must survive instrumentation"
        );
        // A classification never echoes the detail it was given.
        for detail in [
            "recipient listener@example.test timed out after token=secret",
            "certificate for music.example.test failed",
        ] {
            assert!(!delivery_reason_code(detail).contains("example.test"));
            assert!(!delivery_reason_code(detail).contains("secret"));
        }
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
