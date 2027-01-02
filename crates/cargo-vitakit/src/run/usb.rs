//! Opens an app on a real PS Vita that is connected with a USB cable.
//!
//! The plugin vitacompanion on the Vita receives files and commands. The crate `vita-link` talks
//! to it.

mod crash_watch;
mod mac_pipe;

use std::{fs, io, thread, time};

use anyhow::Context as _;
use cargo_metadata::camino;
use vita_link::{Command, Device, TitleId, Vita, VitaPath, ops, usb};

use crash_watch::CrashWatch;
use mac_pipe::MacPipe;

const VITA_NOT_FOUND: &str = "\
There is no PS Vita on USB. Check that
  - the cable is plugged in, and is not one that only charges
  - the PS Vita is on and awake
  - the plugin vitacompanion 1.13 or newer is installed on it:
    https://github.com/devnoname120/vitacompanion";

const USB_MODE_IS_OFF: &str = "\
The PS Vita is connected, but vitacompanion does not use USB yet. Send it this command over Wi-Fi,
with the address from the network settings of the PS Vita:

    echo usb on | nc 192.168.1.20 1338

It lasts until the PS Vita restarts. `usb auto` instead of `usb on` turns USB on after each start.";

const APP_IS_STARTED: &str = "\
Started. If the PS Vita shows its lock screen, unlock it to see the app.
If the app crashes, this says why. Ctrl-C ends the log here, and the app stays open.";

const APP_HAS_NO_LOG: &str = "\
The app has not logged anything yet. If it is not open on the PS Vita, open it there. If it is,
check that its `main` begins with `vitakit_log::start();`.";

/// Installs the app, replacing an earlier version, starts it, and shows its log. The Vita does not
/// tell when an app is closed, so this goes on until the app crashes or the developer presses Ctrl-C.
/// Returns where the crash file is on the computer.
pub fn run_until_crash(
    vpk_path: &camino::Utf8Path,
    title_id: &str,
) -> anyhow::Result<camino::Utf8PathBuf> {
    let title_id: TitleId = title_id.parse()?;
    let mut vita = connect()?;

    println!("Installing the app on the PS Vita");
    // The system does not replace an app that is open.
    vita.run(&[Command::QuitAll])?;
    install_vpk(&mut vita, vpk_path, &title_id)?;

    let log_path = VitaPath::parse(&format!("ux0:data/{title_id}/app.log"))?;
    set_old_log_aside(&mut vita, &log_path, &title_id)?;

    let mut crash_watch = CrashWatch::start(&mut vita)?;
    vita.run(&[Command::Screen(true)])?;
    ops::launch(&mut vita, &title_id)?;
    println!("{APP_IS_STARTED}");

    let crash_file = show_log_until_crash(&mut vita, &log_path, &mut crash_watch)?;

    download_crash_file(&mut vita, &crash_file, vpk_path)
}

fn connect() -> anyhow::Result<Device<usb::Usb>> {
    let ports = usb::ports()?;
    let port = ports.first().context(VITA_NOT_FOUND)?;

    anyhow::ensure!(port.mode != usb::Mode::ContentManager, USB_MODE_IS_OFF);

    let connection = if cfg!(target_os = "macos") {
        usb::Usb::over(Box::new(MacPipe::open()?), "the PS Vita", 1)
    } else {
        usb::Usb::open(port)
    };
    let connection =
        connection.context("cannot talk to the PS Vita. Wake it up, or plug the cable in again")?;

    Ok(Device::new(connection))
}

/// The Vita installs apps from a directory with the files of the `.vpk`, and then removes it.
fn install_vpk(
    vita: &mut impl Vita,
    vpk_path: &camino::Utf8Path,
    title_id: &TitleId,
) -> anyhow::Result<()> {
    let directory = VitaPath::parse(&format!("ux0:data/vitakit/install/{title_id}"))?;
    let options = vita_link::WriteOptions {
        // An installation that was interrupted leaves its files behind.
        overwrite: true,
        verify: vita_link::Verify::Size,
    };

    let mut vpk = zip::ZipArchive::new(fs::File::open(vpk_path)?)?;
    for index in 0..vpk.len() {
        let mut file = vpk.by_index(index)?;
        let path = VitaPath::parse(&format!("{directory}/{}", file.name()?))?;

        if let Some(parent) = path.parent() {
            ops::make_dirs(vita, &parent)?;
        }
        vita.write(&path, file.size(), &mut file, options, &mut |_| {})
            .with_context(|| format!("cannot send {path}"))?;
    }

    vita.run(&[Command::Promote(directory)])
        .context("the PS Vita did not install the app")?;

    Ok(())
}

/// Without this, the log of the run before would show up until the app starts. The app itself
/// keeps it under the same name.
fn set_old_log_aside(
    vita: &mut impl Vita,
    log_path: &VitaPath,
    title_id: &TitleId,
) -> anyhow::Result<()> {
    let previous_log_path = VitaPath::parse(&format!("ux0:data/{title_id}/previous.log"))?;

    match vita.replace(log_path, &previous_log_path) {
        // The app runs for the first time.
        Err(vita_link::Error::NotFound(_)) => Ok(()),
        result => Ok(result?),
    }
}

/// Copies what the app adds to its log until it crashes. The lines already look like those in the
/// emulator. Returns where the crash file is on the Vita.
fn show_log_until_crash(
    vita: &mut impl Vita,
    log_path: &VitaPath,
    crash_watch: &mut CrashWatch,
) -> anyhow::Result<VitaPath> {
    let start = time::Instant::now();
    let mut shown_bytes = 0;
    let mut has_explained = false;

    loop {
        match vita.read(log_path, shown_bytes, u64::MAX, &mut io::stdout()) {
            // The app creates its log when it starts.
            Err(vita_link::Error::NotFound(_)) => {
                if !has_explained && start.elapsed() > time::Duration::from_secs(10) {
                    println!("{APP_HAS_NO_LOG}");
                    has_explained = true;
                }
            }
            result => {
                shown_bytes += result
                    .context("lost the PS Vita. It may be asleep, or the cable is unplugged")?;
            }
        }

        if let Some(crash_file) = crash_watch.find_crash_file(vita)? {
            return Ok(crash_file);
        }

        thread::sleep(time::Duration::from_millis(500));
    }
}

/// Puts the crash file next to the `.vpk`, and leaves it on the Vita too.
fn download_crash_file(
    vita: &mut impl Vita,
    crash_file: &VitaPath,
    vpk_path: &camino::Utf8Path,
) -> anyhow::Result<camino::Utf8PathBuf> {
    let path = vpk_path.with_file_name(crash_file.name());
    vita.read(crash_file, 0, u64::MAX, &mut fs::File::create(&path)?)
        .with_context(|| format!("cannot copy {crash_file}"))?;

    Ok(path)
}
