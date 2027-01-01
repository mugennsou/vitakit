//! Finds the addresses of servers by their names.

use std::{io, sync::Mutex};

use ureq::{
    config::Config,
    http::Uri,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::NextTimeout,
    },
};

use crate::wifi;

/// The system has only one place for the answer, so two threads that ask at the same time could
/// get each other's addresses.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

#[derive(Debug)]
pub struct VitaResolver;

impl Resolver for VitaResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        // Without Wi-Fi, the system would say that the server does not exist.
        if !wifi::wait_until_connected() {
            let error = io::Error::new(io::ErrorKind::NetworkDown, "Wi-Fi is not connected");

            return Err(error.into());
        }

        let _guard = ONE_AT_A_TIME.lock().unwrap();

        DefaultResolver::default().resolve(uri, config, timeout)
    }
}
