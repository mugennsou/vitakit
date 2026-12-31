//! Receives the changes of the views from NSH.

use std::sync::mpsc;

use nsh_engine::MountSink;

/// Passes the changes on to the main loop.
pub struct ChangeSender(pub mpsc::Sender<nsh_core::MountItem>);

impl MountSink for ChangeSender {
    fn submit(&self, batch: nsh_core::MountBatch) {
        for change in batch.items {
            // Fails only when the main loop has ended, and then nobody needs the change.
            let _ = self.0.send(change);
        }
    }

    fn request_frame(&self) {
        unimplemented!("waiting for the next frame is not supported yet");
    }

    fn report_error(&self, message: &str) {
        eprintln!("{message}");
    }
}
