//! One rustls configuration for every connection this crate makes (HTTP, the WebSocket, WebDAV and S3).
//!
//! The ring provider is chosen explicitly so that the process never depends on rustls picking a default
//! provider (other crates in the app, such as LiveKit's, may enable a different one). Trusted roots are the
//! Mozilla set (webpki-roots) plus whatever the operating system trusts, so a company or self-hosted CA
//! installed on the machine works too.

use std::sync::{Arc, OnceLock};

use rustls::ClientConfig;

fn build() -> ClientConfig {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let native = rustls_native_certs::load_native_certs();
    for cert in native.certs {
        let _ = roots.add(cert);
    }
    #[allow(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    ClientConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("the ring provider supports the default TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth()
}

/// The shared client configuration (built once).
pub fn client_config() -> Arc<ClientConfig> {
    static CONFIG: OnceLock<Arc<ClientConfig>> = OnceLock::new();
    CONFIG.get_or_init(|| Arc::new(build())).clone()
}

/// A configuration that also offers HTTP/1.1 via ALPN (reqwest wants to set its own ALPN, so it gets a copy).
pub(crate) fn client_config_owned() -> ClientConfig {
    (*client_config()).clone()
}

/// A reqwest client builder with the shared TLS settings.
pub(crate) fn http_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder().use_preconfigured_tls(client_config_owned())
}
