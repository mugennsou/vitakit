//! Puts files from the internet on the memory card.

use std::{
    fs,
    io::{Read as _, Write as _},
    path,
    sync::{Arc, Mutex, atomic},
    thread, time,
};

use anyhow::Context as _;
use ureq::http;
use vitasdk_sys::*;

use crate::partial_file::PartialFile;

/// How often to try again in a row without getting any further. That takes more than a
/// minute, and longer without Wi-Fi.
const MAX_FAILURES: u32 = 10;

/// The time before the next try doubles each time, up to this.
const MAX_PAUSE: time::Duration = time::Duration::from_secs(10);

/// How often a download that waits looks whether it is cancelled.
const TIME_BETWEEN_CHECKS: time::Duration = time::Duration::from_millis(100);

/// How much is read before it is written to the memory card, in bytes.
const PART_SIZE: usize = 64 * 1024;

/// Several downloads would only make each other slow, and the Vita has little memory for what
/// arrives.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A file to download.
///
/// Until it is complete, it is at the same place with `.part` at the end of its name, and an older
/// file stays as it is. If the connection breaks, the download goes on where it was. So does one
/// that was cancelled, when the same download starts again.
pub struct Download {
    pub url: String,
    /// Where to put the file, for example `ux0:data/my-app/photo.jpg`. Missing directories are
    /// created.
    pub path: path::PathBuf,
    /// What the SHA-256 of the file has to be, in hexadecimal. None if it does not matter.
    pub sha256: Option<String>,
}

/// A download in another thread. It goes on if this is dropped.
pub struct RunningDownload {
    status: Arc<Status>,
    thread: thread::JoinHandle<anyhow::Result<()>>,
}

/// How far a download is, in bytes.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub received: u64,
    /// None if the server does not say it, or has not answered yet.
    pub total: Option<u64>,
}

/// What the thread of a download and the app share.
#[derive(Default)]
struct Status {
    received: atomic::AtomicU64,
    /// 0 if it is not known.
    total: atomic::AtomicU64,
    is_cancelled: atomic::AtomicBool,
}

impl Download {
    pub fn start(self, agent: &ureq::Agent) -> anyhow::Result<RunningDownload> {
        let agent = agent.clone();
        let status = Arc::new(Status::default());
        let thread_status = status.clone();
        let thread = thread::Builder::new()
            .name("download".into())
            .stack_size(512 * 1024)
            .spawn(move || self.run(&agent, &thread_status))
            .context("the thread for a download did not start")?;

        Ok(RunningDownload { status, thread })
    }

    fn run(&self, agent: &ureq::Agent, status: &Status) -> anyhow::Result<()> {
        let _guard = loop {
            status.check()?;
            match ONE_AT_A_TIME.try_lock() {
                Ok(guard) => break guard,
                Err(_) => thread::sleep(TIME_BETWEEN_CHECKS),
            }
        };

        let file = PartialFile::new(&self.path)?;
        self.receive(agent, &file, status)?;

        if let Some(sha256) = &self.sha256 {
            let found = file.sha256()?;
            if !found.eq_ignore_ascii_case(sha256) {
                file.remove()?;
                anyhow::bail!("the file is not the right one, its SHA-256 is {found}");
            }
        }

        file.finish()
    }

    /// Goes on when the connection breaks, until the file is complete.
    fn receive(
        &self,
        agent: &ureq::Agent,
        file: &PartialFile,
        status: &Status,
    ) -> anyhow::Result<()> {
        let mut most_received = 0;
        let mut failures = 0;
        loop {
            let Err(error) = self.receive_rest(agent, file, status) else {
                return Ok(());
            };

            let received = status.progress().received;
            if received > most_received {
                most_received = received;
                failures = 0;
            }
            failures += 1;

            // A server that never sent anything gets only one more try, so that the user does not
            // wait a minute for an address that is wrong.
            let max_failures = if most_received > 0 { MAX_FAILURES } else { 1 };
            if failures > max_failures || !is_temporary(&error) {
                return Err(error);
            }

            let pause = time::Duration::from_secs(1 << (failures - 1));
            status.sleep(pause.min(MAX_PAUSE))?;
        }
    }

    /// Asks the server for what is missing, and writes it to the file.
    fn receive_rest(
        &self,
        agent: &ureq::Agent,
        file: &PartialFile,
        status: &Status,
    ) -> anyhow::Result<()> {
        status.check()?;

        // Compressed data would have other sizes than the file.
        let mut request = agent.get(&self.url).header("accept-encoding", "identity");
        let start = file.find_start(&self.url);
        if let Some(start) = &start {
            // The server only sends the rest if it still has the same version of the file.
            request = request
                .header("range", format!("bytes={}-", start.size))
                .header("if-range", &start.version);
        }
        let response = match request.call() {
            // The server has nothing after what is there. The file may be complete, or wrong.
            Err(ureq::Error::StatusCode(416)) if start.is_some() => {
                file.remove()?;

                return self.receive_rest(agent, file, status);
            }
            response => response?,
        };

        // Some servers compress the file anyway, and ureq unpacks it. The size is unknown then, and
        // what is there does not say where to go on.
        let rest = response.body().content_length();
        let version = rest.and_then(|_| find_version(&response));

        // Any other status means that the server sends the whole file.
        let (output, size) = match start {
            Some(start) if response.status() == http::StatusCode::PARTIAL_CONTENT => {
                (file.append()?, start.size)
            }
            _ => (file.create(&self.url, version)?, 0),
        };
        status.start(size, rest.map(|rest| size + rest));

        copy(response.into_body(), output, status)
    }
}

impl RunningDownload {
    pub fn progress(&self) -> Progress {
        self.status.progress()
    }

    pub fn is_finished(&self) -> bool {
        self.thread.is_finished()
    }

    /// Keeps what is there. The download ends soon, but not before the server sends the next data
    /// or is silent for too long.
    pub fn cancel(&self) {
        self.status
            .is_cancelled
            .store(true, atomic::Ordering::Relaxed);
    }

    /// Waits for the end, and returns what went wrong. A download that was cancelled has failed
    /// too, unless it was complete already.
    pub fn wait(self) -> anyhow::Result<()> {
        match self.thread.join() {
            Ok(result) => result,
            Err(_) => anyhow::bail!("the download panicked"),
        }
    }
}

impl Status {
    fn progress(&self) -> Progress {
        let total = self.total.load(atomic::Ordering::Relaxed);

        Progress {
            received: self.received.load(atomic::Ordering::Relaxed),
            total: (total > 0).then_some(total),
        }
    }

    fn start(&self, received: u64, total: Option<u64>) {
        self.received.store(received, atomic::Ordering::Relaxed);
        self.total
            .store(total.unwrap_or(0), atomic::Ordering::Relaxed);
    }

    /// Fails if the download is cancelled.
    fn check(&self) -> anyhow::Result<()> {
        let is_cancelled = self.is_cancelled.load(atomic::Ordering::Relaxed);
        anyhow::ensure!(!is_cancelled, "the download was cancelled");

        Ok(())
    }

    /// Ends early if the download is cancelled.
    fn sleep(&self, duration: time::Duration) -> anyhow::Result<()> {
        let start = time::Instant::now();
        while start.elapsed() < duration {
            self.check()?;
            thread::sleep(TIME_BETWEEN_CHECKS);
        }

        Ok(())
    }
}

/// Whether it makes sense to try again. An answer such as "404 Not Found" stays the same, and so
/// does a memory card that is full.
fn is_temporary(error: &anyhow::Error) -> bool {
    match error.downcast_ref() {
        Some(ureq::Error::StatusCode(status)) => *status >= 500,
        Some(
            ureq::Error::Io(_)
            | ureq::Error::Timeout(_)
            | ureq::Error::HostNotFound
            | ureq::Error::ConnectionFailed,
        ) => true,
        _ => false,
    }
}

/// What the server calls this version of the file.
fn find_version(response: &http::Response<ureq::Body>) -> Option<&str> {
    let find_header = |name| response.headers().get(name)?.to_str().ok();

    // With a `W/` in front, the same tag can also stand for a file with other bytes.
    find_header("etag")
        .filter(|tag| !tag.starts_with("W/"))
        .or_else(|| find_header("last-modified"))
}

fn copy(body: ureq::Body, mut output: fs::File, status: &Status) -> anyhow::Result<()> {
    let mut input = body.into_reader();
    let mut part = vec![0; PART_SIZE];
    loop {
        status.check()?;
        stay_awake();

        // This error is one of the network, and those below are of the memory card.
        let size = input.read(&mut part).map_err(ureq::Error::from)?;
        if size == 0 {
            break;
        }
        output
            .write_all(&part[..size])
            .context("the file cannot be written")?;
        status
            .received
            .fetch_add(size as u64, atomic::Ordering::Relaxed);
    }

    output.sync_all().context("the file cannot be written")
}

/// The Vita goes to sleep when the user does nothing for a while, and that ends the connection.
/// This starts that time again. The screen still turns off.
fn stay_awake() {
    unsafe { sceKernelPowerTick(SCE_KERNEL_POWER_TICK_DISABLE_AUTO_SUSPEND) };
}
