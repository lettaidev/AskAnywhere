//! Where requests (and API keys) may go. Keys travel only to the origin they were saved for:
//! redirects are never followed, plain `http://` is allowed only to this machine, and URLs
//! with embedded credentials are refused.

use std::net::IpAddr;
use std::time::Duration;

use reqwest::Url;

/// The HTTP client type, so the app shell needs no direct reqwest dependency.
pub use reqwest::Client as HttpClient;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UrlError {
    Invalid,
    /// Not `https://` (or `http://` to a loopback host).
    UnsupportedScheme,
    /// `http://` to another machine would send the key unencrypted.
    InsecureRemote,
    /// `user:password@host` URLs.
    HasCredentials,
}

/// Checks a provider's complete endpoint URL such as
/// `https://api.openai.com/v1/chat/completions` (a query string is allowed: some servers want
/// `?api-version=…`). Requests go to exactly this URL.
pub fn check_endpoint_url(endpoint_url: &str) -> Result<Url, UrlError> {
    let url = Url::parse(endpoint_url.trim()).map_err(|_| UrlError::Invalid)?;
    if !url.username().is_empty() || url.password().is_some() {
        return Err(UrlError::HasCredentials);
    }
    if url.host().is_none() || url.fragment().is_some() {
        return Err(UrlError::Invalid);
    }
    match url.scheme() {
        "https" => Ok(url),
        "http" if is_loopback(&url) => Ok(url),
        "http" => Err(UrlError::InsecureRemote),
        _ => Err(UrlError::UnsupportedScheme),
    }
}

/// The URL points at this machine (`localhost`, 127.0.0.0/8, `::1`).
pub fn is_loopback(url: &Url) -> bool {
    match url.host_str() {
        Some(host) if host.eq_ignore_ascii_case("localhost") => true,
        Some(host) => host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback()),
        None => false,
    }
}

/// `scheme://host:port` (port always explicit): what an API key is bound to.
pub fn origin(url: &Url) -> String {
    let port = url.port_or_known_default().unwrap_or(0);
    format!("{}://{}:{port}", url.scheme(), url.host_str().unwrap_or(""))
}

/// The HTTP client for provider requests. TLS via the OS (system certificate store, so
/// HTTPS-inspecting company proxies work). Remote hosts use the system proxy settings;
/// `loopback` clients never use a proxy: a system proxy does not exempt localhost, and it
/// would receive the user's text over plain `http://` (and could not reach this machine's
/// server anyway).
pub fn build_client(loopback: bool) -> reqwest::Result<reqwest::Client> {
    let builder = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(CONNECT_TIMEOUT)
        .user_agent(concat!("AskAnywhere/", env!("CARGO_PKG_VERSION")));
    if loopback {
        builder.no_proxy().build()
    } else {
        builder.build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn https_anywhere_http_only_to_loopback() {
        assert!(check_endpoint_url("https://api.openai.com/v1/chat/completions").is_ok());
        assert!(check_endpoint_url("http://localhost:11434/v1").is_ok());
        assert!(check_endpoint_url("http://127.0.0.1:1234/v1").is_ok());
        assert!(check_endpoint_url("http://[::1]:8080/v1").is_ok());
        assert_eq!(
            check_endpoint_url("http://api.example.com/v1"),
            Err(UrlError::InsecureRemote)
        );
        assert_eq!(
            check_endpoint_url("http://localhost.evil.com/v1"),
            Err(UrlError::InsecureRemote)
        );
        assert_eq!(
            check_endpoint_url("ftp://example.com"),
            Err(UrlError::UnsupportedScheme)
        );
    }

    #[test]
    fn rejects_credentials_and_junk() {
        assert_eq!(
            check_endpoint_url("https://user:pw@api.example.com/v1"),
            Err(UrlError::HasCredentials)
        );
        assert_eq!(
            check_endpoint_url("https://user@api.example.com"),
            Err(UrlError::HasCredentials)
        );
        assert_eq!(check_endpoint_url("not a url"), Err(UrlError::Invalid));
        assert_eq!(
            check_endpoint_url("https://api.example.com/v1/chat/completions#top"),
            Err(UrlError::Invalid)
        );
    }

    #[test]
    fn keeps_path_and_query_as_typed() {
        let url = check_endpoint_url(
            " https://x.example.com/openai/deployments/d/chat/completions?api-version=2024-10-21 ",
        )
        .unwrap();
        assert_eq!(
            url.as_str(),
            "https://x.example.com/openai/deployments/d/chat/completions?api-version=2024-10-21"
        );
        let url = check_endpoint_url("http://localhost:11434/v1/chat/completions/").unwrap();
        assert_eq!(url.path(), "/v1/chat/completions/");
    }

    #[test]
    fn origin_has_explicit_port() {
        let url = check_endpoint_url("https://API.example.com/v1/").unwrap();
        assert_eq!(origin(&url), "https://api.example.com:443");
        let url = check_endpoint_url("http://localhost:11434/v1").unwrap();
        assert_eq!(origin(&url), "http://localhost:11434");
    }
}
