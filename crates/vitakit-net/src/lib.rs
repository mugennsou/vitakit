//! Makes HTTPS requests on the PlayStation Vita, and downloads files to its memory card.
//!
//! The package ureq does nearly everything. This one only adds what is different on the Vita.

mod download;
mod encryption;
mod partial_file;
mod resolver;
mod wifi;

use std::time;

/// For the types of requests and answers. Apps do not have to find out which version fits.
pub use ureq;
use ureq::{config::Config, unversioned::transport::DefaultConnector};

pub use crate::download::{Download, Progress, RunningDownload};
use crate::resolver::VitaResolver;

/// How long a server can take to accept a connection.
const MAX_CONNECT_TIME: time::Duration = time::Duration::from_secs(15);

/// How long a server can be silent. The whole answer may take longer.
const MAX_SILENCE: time::Duration = time::Duration::from_secs(30);

/// What an app makes requests with, for example `create_agent().get("https://…").call()`. Requests
/// of the same agent to the same server share a connection, so an app should keep its agent.
///
/// A request waits until Wi-Fi is connected, and blocks the thread until the server answers.
pub fn create_agent() -> ureq::Agent {
    let config = Config::builder()
        .tls_config(encryption::create_config())
        .timeout_connect(Some(MAX_CONNECT_TIME))
        .timeout_per_read(Some(MAX_SILENCE))
        .timeout_per_write(Some(MAX_SILENCE))
        .build();

    ureq::Agent::with_parts(config, DefaultConnector::default(), VitaResolver)
}
