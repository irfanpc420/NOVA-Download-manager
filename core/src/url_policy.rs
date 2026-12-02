use thiserror::Error;
use url::Url;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum UrlPolicyError {
    #[error("only HTTP and HTTPS URLs are supported")]
    UnsupportedScheme,
    #[error("URL must include a host")]
    MissingHost,
    #[error("embedded username or password is not allowed")]
    EmbeddedCredentials,
    #[error("invalid URL: {0}")]
    InvalidUrl(String),
}

/// Parse and validate a user-supplied download URL.
/// Redirect targets must be passed through this policy again by the HTTP layer.
pub fn validate_download_url(input: &str) -> Result<Url, UrlPolicyError> {
    let parsed =
        Url::parse(input).map_err(|error| UrlPolicyError::InvalidUrl(error.to_string()))?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err(UrlPolicyError::UnsupportedScheme),
    }
    if parsed.host_str().is_none() {
        return Err(UrlPolicyError::MissingHost);
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(UrlPolicyError::EmbeddedCredentials);
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_http_and_https() {
        assert!(validate_download_url("https://example.com/file.zip").is_ok());
        assert!(validate_download_url("http://example.com/file.zip").is_ok());
    }

    #[test]
    fn rejects_non_http_schemes() {
        assert_eq!(
            validate_download_url("file:///etc/passwd"),
            Err(UrlPolicyError::UnsupportedScheme)
        );
        assert_eq!(
            validate_download_url("ftp://example.com/file"),
            Err(UrlPolicyError::UnsupportedScheme)
        );
    }

    #[test]
    fn rejects_embedded_credentials() {
        assert_eq!(
            validate_download_url("https://user:secret@example.com/file"),
            Err(UrlPolicyError::EmbeddedCredentials)
        );
    }

    #[test]
    fn rejects_malformed_input() {
        assert!(matches!(
            validate_download_url("not a URL"),
            Err(UrlPolicyError::InvalidUrl(_))
        ));
    }
}
