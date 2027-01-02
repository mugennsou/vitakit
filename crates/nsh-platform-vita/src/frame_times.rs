//! Logs how long the parts of a frame take, to find out what makes an app slow.

use std::{mem, sync::atomic, time};

/// How often to log. Each time, one frame takes longer, because the program has to wait for the GPU.
const LOG_INTERVAL: time::Duration = time::Duration::from_secs(5);

static IS_ON: atomic::AtomicBool = atomic::AtomicBool::new(false);

/// Logs every 5 seconds how many frames were drawn and how long their parts took. Has to be called in
/// `main`, before [`run_app`](crate::run_app).
///
/// Frames in which nothing changed on the screen are not drawn, and not counted.
pub fn log_frame_times() {
    IS_ON.store(true, atomic::Ordering::Relaxed);
}

/// Measures the frames since the last log entry.
pub struct FrameTimes {
    /// When the part that runs now has started.
    part_start: time::Instant,
    last_log: time::Instant,
    /// The frame that runs now.
    frame: PartTimes,
    /// The sum of all frames that were drawn.
    total: PartTimes,
    frame_count: u32,
}

#[derive(Default)]
struct PartTimes {
    app: time::Duration,
    renderers: time::Duration,
    views: time::Duration,
}

impl FrameTimes {
    pub fn new() -> Self {
        let now = time::Instant::now();

        Self {
            part_start: now,
            last_log: now,
            frame: PartTimes::default(),
            total: PartTimes::default(),
            frame_count: 0,
        }
    }

    /// The code of the app starts to run.
    pub fn start_frame(&mut self) {
        self.part_start = time::Instant::now();
    }

    /// The app is done.
    pub fn finish_app(&mut self) {
        self.frame.app = self.finish_part();
    }

    /// The app has moved what it draws itself.
    pub fn finish_renderers(&mut self) {
        self.frame.renderers = self.finish_part();
    }

    /// The shapes of all views are ready. Only called if the frame is drawn, so only such frames
    /// count.
    pub fn finish_views(&mut self) {
        self.frame.views = self.finish_part();

        self.total.app += self.frame.app;
        self.total.renderers += self.frame.renderers;
        self.total.views += self.frame.views;
        self.frame_count += 1;
    }

    /// Whether the frame should be measured and given to [`Self::log`].
    pub fn is_log_due(&self) -> bool {
        IS_ON.load(atomic::Ordering::Relaxed) && self.last_log.elapsed() >= LOG_INTERVAL
    }

    /// Logs everything since the last time, and starts again.
    pub fn log(&mut self, drawing: &vitakit_gxm::DrawingTimes) {
        let measured = mem::replace(self, Self::new());

        let seconds = measured.last_log.elapsed().as_secs_f32();
        let frames_per_second = measured.frame_count as f32 / seconds;
        let average = |sum: time::Duration| in_milliseconds(sum) / measured.frame_count as f32;
        log::info!(
            "{frames_per_second:.1} frames a second. Average: app {:.1} ms, renderers {:.1} ms, \
             views {:.1} ms. Last frame: preparation {:.1} ms, GPU {:.1} ms",
            average(measured.total.app),
            average(measured.total.renderers),
            average(measured.total.views),
            in_milliseconds(drawing.preparation),
            in_milliseconds(drawing.gpu),
        );
    }

    /// Returns how long the part took that runs now, and starts the next one.
    fn finish_part(&mut self) -> time::Duration {
        let now = time::Instant::now();

        now - mem::replace(&mut self.part_start, now)
    }
}

fn in_milliseconds(duration: time::Duration) -> f32 {
    duration.as_secs_f32() * 1000.0
}
