//! How connections are encrypted, which is the S in HTTPS.

use std::sync::Arc;

use rustls::{CipherSuite, crypto::ring};
use ureq::tls;

pub fn create_config() -> tls::TlsConfig {
    #[expect(
        deprecated,
        reason = "it only lacks protection against future quantum computers"
    )]
    let mut provider = ring::default_provider();
    // The server and the app use the first way to encrypt that both know. The Vita's processor is
    // fastest with ChaCha20, as it has no instructions for AES.
    provider
        .cipher_suites
        .sort_by_key(|suite| !is_chacha20(suite.suite()));

    tls::TlsConfig::builder()
        .unversioned_rustls_crypto_provider(Arc::new(provider))
        // The certificates that Firefox trusts. Those of the Vita are too old for most websites.
        .root_certs(tls::RootCerts::WebPki)
        .build()
}

fn is_chacha20(suite: CipherSuite) -> bool {
    matches!(
        suite,
        CipherSuite::TLS13_CHACHA20_POLY1305_SHA256
            | CipherSuite::TLS_ECDHE_ECDSA_WITH_CHACHA20_POLY1305_SHA256
            | CipherSuite::TLS_ECDHE_RSA_WITH_CHACHA20_POLY1305_SHA256
    )
}
