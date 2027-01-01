//! Makes the requests of the app, which it starts with `fetch`.
//!
//! A request blocks its thread until the server answers, so each one runs in another thread than
//! the app. NSH gets the answer in parts, as they arrive.

use std::{
    io::Read as _,
    sync::{Arc, Mutex, atomic, mpsc},
    thread,
};

use anyhow::Context as _;
use nsh_core::platform;
use vitakit_net::ureq;
use vitakit_net::ureq::{AsSendBody, ResponseExt as _, http};

/// How many requests run at the same time. The others wait. The Vita has little memory for what
/// arrives, and no app on it gets anything anymore when that is full.
const MAX_REQUESTS: usize = 3;

/// As many as browsers allow.
const MAX_REDIRECTS: u32 = 20;

/// The size of the parts in which NSH gets an answer, in bytes.
const PART_SIZE: usize = 64 * 1024;

/// NSH starts requests with this.
pub struct Network {
    /// To the threads that make requests.
    requests: mpsc::Sender<Request>,
}

struct Request {
    request: platform::HttpRequest,
    /// Tells NSH about the answer.
    events: nsh_engine::FetchEvents,
    is_cancelled: Arc<atomic::AtomicBool>,
}

/// What NSH keeps of a request while it runs.
struct Task {
    is_cancelled: Arc<atomic::AtomicBool>,
}

impl Network {
    pub fn new(agent: &ureq::Agent) -> anyhow::Result<Self> {
        let (sender, requests) = mpsc::channel();
        let requests = Arc::new(Mutex::new(requests));

        for _ in 0..MAX_REQUESTS {
            let agent = agent.clone();
            let requests = requests.clone();
            thread::Builder::new()
                .name("network".into())
                .stack_size(512 * 1024)
                .spawn(move || make_requests(&agent, &requests))
                .context("a thread for the network did not start")?;
        }

        Ok(Self { requests: sender })
    }
}

impl nsh_engine::Network for Network {
    fn fetch(
        &self,
        request: platform::HttpRequest,
        events: nsh_engine::FetchEvents,
    ) -> Box<dyn nsh_engine::FetchTask> {
        let is_cancelled = Arc::new(atomic::AtomicBool::new(false));
        // Fails only if the threads have ended, which they never do.
        let _ = self.requests.send(Request {
            request,
            events,
            is_cancelled: is_cancelled.clone(),
        });

        Box::new(Task { is_cancelled })
    }
}

/// Only apps in JavaScript send a request in parts, or stop reading an answer for a while.
impl nsh_engine::FetchTask for Task {
    fn send(&mut self, _: Vec<u8>) {}

    fn finish(&mut self) {}

    fn pause(&mut self, _: bool) {}

    fn cancel(self: Box<Self>) {
        self.is_cancelled.store(true, atomic::Ordering::Relaxed);
    }
}

/// Runs in several threads, until the app ends. Each takes the next request when it is free.
fn make_requests(agent: &ureq::Agent, requests: &Mutex<mpsc::Receiver<Request>>) {
    loop {
        let next_request = requests.lock().unwrap().recv();
        let Ok(mut request) = next_request else {
            return;
        };

        let last_event = match make_request(agent, &mut request) {
            Ok(()) => platform::FetchEvent::End,
            Err(error) => platform::FetchEvent::Failed(format!("{error:#}")),
        };
        (request.events)(last_event);
    }
}

/// Returns when the whole answer is there, or when the app does not want it anymore.
fn make_request(agent: &ureq::Agent, request: &mut Request) -> anyhow::Result<()> {
    if request.is_cancelled() {
        return Ok(());
    }

    let mut response = send(agent, &request.request)?;
    (request.events)(platform::FetchEvent::Head(describe(&response)));

    // ureq would only read 10 MB otherwise.
    let body = response.body_mut().with_config().limit(u64::MAX);
    let mut body = body.reader();
    let mut part = vec![0; PART_SIZE];
    while !request.is_cancelled() {
        let size = body.read(&mut part)?;
        if size == 0 {
            break;
        }
        (request.events)(platform::FetchEvent::Data(part[..size].to_vec()));
    }

    Ok(())
}

impl Request {
    fn is_cancelled(&self) -> bool {
        self.is_cancelled.load(atomic::Ordering::Relaxed)
    }
}

/// Returns when the answer begins.
fn send(
    agent: &ureq::Agent,
    request: &platform::HttpRequest,
) -> anyhow::Result<http::Response<ureq::Body>> {
    anyhow::ensure!(
        request.cache != platform::HttpCache::OnlyIfCached,
        "nsh-platform-vita keeps no answers, so there is none without the network"
    );

    let url = encode_url(&request.url)?;
    let mut builder = http::Request::builder()
        .method(request.method.as_str())
        .uri(url);
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }

    let max_redirects = match request.follow_redirects {
        true => MAX_REDIRECTS,
        false => 0,
    };
    match request.body.as_bytes() {
        Some(bytes) => run(agent, builder.body(bytes)?, max_redirects),
        None if request.body.is_empty() => run(agent, builder.body(())?, max_redirects),
        None => anyhow::bail!("nsh-platform-vita cannot send a request in parts yet"),
    }
}

fn run(
    agent: &ureq::Agent,
    request: http::Request<impl AsSendBody>,
    max_redirects: u32,
) -> anyhow::Result<http::Response<ureq::Body>> {
    let request = agent
        .configure_request(request)
        .max_redirects(max_redirects)
        .max_redirects_will_error(max_redirects > 0)
        .save_redirect_history(true)
        // An answer such as "404 Not Found" is still an answer for the app.
        .http_status_as_error(false)
        .build();

    Ok(agent.run(request)?)
}

/// An app can write an address as people do, such as with Chinese characters. Servers only
/// understand them as codes.
pub fn encode_url(url: &str) -> anyhow::Result<String> {
    let url = url::Url::parse(url).with_context(|| format!("{url} is not an address"))?;

    Ok(url.into())
}

/// What NSH wants to know about an answer before the rest arrives.
fn describe(response: &http::Response<ureq::Body>) -> platform::HttpHead {
    let status = response.status();
    let headers = response.headers().iter().map(|(name, value)| {
        let value = String::from_utf8_lossy(value.as_bytes());

        (name.to_string(), value.into_owned())
    });

    platform::HttpHead {
        status: status.as_u16(),
        status_text: status.canonical_reason().unwrap_or_default().into(),
        url: response.get_uri().to_string(),
        redirected: response
            .get_redirect_history()
            .is_some_and(|history| history.len() > 1),
        headers: headers.collect(),
    }
}
