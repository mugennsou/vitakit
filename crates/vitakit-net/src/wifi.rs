//! Turns on Wi-Fi.

use std::{net, sync::Once, thread, time};

use vitasdk_sys::*;

/// Connecting takes about 5 seconds.
const MAX_WAIT: time::Duration = time::Duration::from_secs(15);

const TIME_BETWEEN_CHECKS: time::Duration = time::Duration::from_millis(100);

/// The Vita only connects when an app needs it, and again after it was asleep. Returns whether it
/// is connected in the end.
pub fn wait_until_connected() -> bool {
    start_network();

    let start = time::Instant::now();
    while !is_connected() {
        if start.elapsed() > MAX_WAIT {
            return false;
        }
        thread::sleep(TIME_BETWEEN_CHECKS);
    }

    true
}

/// The first socket of an app starts the network, whatever it is for.
fn start_network() {
    static STARTED: Once = Once::new();

    STARTED.call_once(|| {
        let _ = net::UdpSocket::bind("0.0.0.0:0");
    });
}

fn is_connected() -> bool {
    let mut state = 0;
    let result = unsafe { sceNetCtlInetGetState(&mut state) };

    // If the system does not know, the request finds out by itself.
    result < 0 || state as SceNetCtlState == SCE_NETCTL_STATE_CONNECTED
}
