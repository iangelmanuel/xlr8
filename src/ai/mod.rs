//! AI commit messages through OpenRouter (SPEC 17): the API key
//! ([`secret`]), the model list ([`models`]) and the `ai-worker` thread
//! that does the network work ([`worker`]).

#[allow(dead_code)] // used by Settings and the generator (SPEC 17, steps 23–24)
pub mod models;
#[allow(dead_code)] // used by Settings and the generator (SPEC 17, steps 23–24)
pub mod secret;
#[allow(dead_code)] // used by Settings and the generator (SPEC 17, steps 23–24)
pub mod worker;

/// Why an OpenRouter request failed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)] // NoKey and Cancelled come with the generator (SPEC 17, step 24)
pub enum AiError {
    /// No API key in the keyring nor in `OPENROUTER_API_KEY`.
    NoKey,
    /// OpenRouter answered with an error (`message`: its own).
    Http {
        status: u16,
        message: String,
    },
    /// The request did not reach OpenRouter, or the answer was not usable.
    Network(String),
    Timeout,
    Cancelled,
}

impl std::fmt::Display for AiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoKey => f.write_str(
                "Set an OpenRouter API key in Settings \u{203a} Source Control (or OPENROUTER_API_KEY)",
            ),
            Self::Http { status, message } => write!(f, "OpenRouter error {status}: {message}"),
            Self::Network(message) => write!(f, "Cannot reach OpenRouter: {message}"),
            Self::Timeout => f.write_str("OpenRouter took too long (60 s)"),
            Self::Cancelled => f.write_str("Cancelled"),
        }
    }
}

/// An `ureq` error as an [`AiError`]: the HTTP status with OpenRouter's
/// message (`{"error": {"message": …}}`), or the transport's.
pub fn http_error(err: ureq::Error) -> AiError {
    match err {
        ureq::Error::Status(status, response) => {
            let body = response.into_string().unwrap_or_default();
            AiError::Http {
                status,
                message: error_message(&body).unwrap_or_else(|| {
                    if body.trim().is_empty() {
                        format!("HTTP {status}")
                    } else {
                        body.chars().take(300).collect()
                    }
                }),
            }
        }
        ureq::Error::Transport(t) => {
            let text = t.to_string();
            if text.contains("timed out") || text.contains("Timeout") {
                AiError::Timeout
            } else {
                AiError::Network(text)
            }
        }
    }
}

/// `error.message` of an OpenRouter error body.
pub fn error_message(body: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let message = value.get("error")?.get("message")?.as_str()?;
    Some(message.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn openrouter_error_messages() {
        assert_eq!(
            error_message(r#"{"error": {"code": 401, "message": "No auth credentials found"}}"#)
                .as_deref(),
            Some("No auth credentials found")
        );
        assert_eq!(error_message("<html>"), None);
        let err = AiError::Http {
            status: 404,
            message: "Model not found".to_owned(),
        };
        assert_eq!(err.to_string(), "OpenRouter error 404: Model not found");
    }
}
