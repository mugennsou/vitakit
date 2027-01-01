//! Receives the changes of the views from NSH.

use std::sync::{Arc, atomic, mpsc};

use nsh_engine::MountSink;

/// Passes on to the main loop what NSH wants from the platform.
pub struct ChangeSender {
    pub changes: mpsc::Sender<nsh_core::MountItem>,
    /// Set when NSH has something to do after the next refresh of the screen.
    pub wants_frame: Arc<atomic::AtomicBool>,
}

impl MountSink for ChangeSender {
    fn submit(&self, batch: nsh_core::MountBatch) {
        for change in batch.items {
            // Fails only when the main loop has ended, and then nobody needs the change.
            let _ = self.changes.send(change);
        }
    }

    fn request_frame(&self) {
        self.wants_frame.store(true, atomic::Ordering::Relaxed);
    }

    fn report_error(&self, message: &str) {
        log::error!("{message}");
    }
}
