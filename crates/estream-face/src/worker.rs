//! Tracking on its own thread. The video thread only swaps buffers with it and never waits.

use crate::FaceError;
use crate::frame::Frame;
use crate::pose::{FaceFilter, FacePose};
use crate::tracker::{FaceTracker, Landmarks};
use estream_core::Timestamp;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Trackings start at least this far apart: about 30 a second, with room for uneven camera timing.
const INTERVAL: Duration = Duration::from_millis(30);
/// Failures in a row after which tracking is reported as not working.
const FAILURES: u32 = 10;
/// Buffers kept for reuse (one waiting, one being tracked, one finished, one shown).
const SPARES: usize = 4;

#[derive(Clone, Debug)]
pub struct Face {
    pub pose: FacePose,
    pub landmarks: Landmarks,
}

impl Face {
    /// The pose for a mask over this very frame. The steadied head can lag behind in fast moves, so
    /// its radius grows until it reaches every point of the face as found.
    pub fn covering_pose(&self) -> FacePose {
        let mut pose = self.pose;
        let reach = self
            .landmarks
            .points
            .iter()
            .map(|p| p.truncate().distance(pose.head.center))
            .fold(0.0, f32::max);
        pose.head.radius = pose.head.radius.max(reach);
        pose
    }
}

/// A camera frame with the face found in this very frame.
#[derive(Debug)]
pub struct TrackedFrame {
    pub frame: Frame,
    /// `None`: no face was found, so nothing says that the picture is safe to show.
    pub face: Option<Face>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkerState {
    Loading,
    Running,
    /// Tracking doesn't work (the reason is for the source's status).
    Failed(String),
}

struct Slots {
    input: Option<Frame>,
    output: Option<TrackedFrame>,
    spare: Vec<Vec<u8>>,
    state: WorkerState,
    stop: bool,
}

struct Shared {
    slots: Mutex<Slots>,
    wake: Condvar,
}

impl Shared {
    /// Held only to move buffers, never while tracking.
    fn slots(&self) -> MutexGuard<'_, Slots> {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn keep(spare: &mut Vec<Vec<u8>>, buffer: Vec<u8>) {
    if spare.len() < SPARES {
        spare.push(buffer);
    }
}

/// Tracks the face of one camera until it is dropped.
pub struct FaceWorker {
    shared: Arc<Shared>,
}

impl FaceWorker {
    /// Returns at once; the models load on the new thread.
    pub fn spawn() -> Self {
        Self::spawn_with(FaceTracker::new)
    }

    fn spawn_with<T: Track>(load: impl FnOnce() -> Result<T, FaceError> + Send + 'static) -> Self {
        let shared = Arc::new(Shared {
            slots: Mutex::new(Slots {
                input: None,
                output: None,
                spare: Vec::with_capacity(SPARES),
                state: WorkerState::Loading,
                stop: false,
            }),
            wake: Condvar::new(),
        });
        let thread = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("estream-face".into())
                .spawn(move || match load() {
                    Ok(tracker) => run(&shared, tracker),
                    Err(e) => {
                        tracing::error!(error = %e, "face tracking couldn't start");
                        shared.slots().state = WorkerState::Failed(e.to_string());
                    }
                })
        };
        if let Err(e) = thread {
            shared.slots().state = WorkerState::Failed(e.to_string());
        }
        Self { shared }
    }

    pub fn state(&self) -> WorkerState {
        self.shared.slots().state.clone()
    }

    /// An empty buffer for the next frame, reused where possible.
    pub fn buffer(&self) -> Vec<u8> {
        let mut buffer = self.shared.slots().spare.pop().unwrap_or_default();
        buffer.clear();
        buffer
    }

    /// Hands over a frame. One that is still waiting is replaced: only the newest matters.
    pub fn submit(&self, frame: Frame) {
        let mut slots = self.shared.slots();
        if let Some(old) = slots.input.replace(frame) {
            keep(&mut slots.spare, old.data);
        }
        drop(slots);
        self.shared.wake.notify_one();
    }

    /// The newest finished frame, once.
    pub fn take(&self) -> Option<TrackedFrame> {
        self.shared.slots().output.take()
    }

    /// Gives the buffer of a frame that is no longer needed back for reuse.
    pub fn recycle(&self, frame: Frame) {
        keep(&mut self.shared.slots().spare, frame.data);
    }
}

impl Drop for FaceWorker {
    fn drop(&mut self) {
        // The thread ends by itself. Waiting for it (it may be loading the models) would stop the
        // video thread.
        self.shared.slots().stop = true;
        self.shared.wake.notify_one();
    }
}

/// What the thread runs on each frame (replaced in tests).
trait Track {
    fn track(&mut self, frame: &Frame) -> Result<Option<Landmarks>, FaceError>;
}

impl Track for FaceTracker {
    fn track(&mut self, frame: &Frame) -> Result<Option<Landmarks>, FaceError> {
        FaceTracker::track(self, &frame.view()?)
    }
}

fn run(shared: &Shared, mut tracker: impl Track) {
    shared.slots().state = WorkerState::Running;
    let mut filter = FaceFilter::default();
    let mut last: Option<Timestamp> = None;
    let mut failures = 0;
    let mut next = Instant::now();
    loop {
        let frame = {
            let mut slots = shared.slots();
            loop {
                if slots.stop {
                    return;
                }
                let wait = next.saturating_duration_since(Instant::now());
                slots = if !wait.is_zero() {
                    let woken = shared.wake.wait_timeout(slots, wait);
                    woken.unwrap_or_else(|e| e.into_inner()).0
                } else if let Some(frame) = slots.input.take() {
                    break frame;
                } else {
                    let woken = shared.wake.wait(slots);
                    woken.unwrap_or_else(|e| e.into_inner())
                };
            }
        };
        next = Instant::now() + INTERVAL;
        let found = tracker.track(&frame);
        let failed = match &found {
            Ok(_) => {
                failures = 0;
                None
            }
            Err(e) => {
                failures += 1;
                if failures == 1 {
                    tracing::warn!(error = %e, "face tracking failed on a frame");
                }
                (failures >= FAILURES).then(|| e.to_string())
            }
        };
        let dt = last.map_or(0.033, |t| frame.time.0.saturating_sub(t.0) as f32 / 1e9);
        let face = found.ok().flatten().and_then(|landmarks| {
            let pose = filter.update(&landmarks, dt)?;
            Some(Face { pose, landmarks })
        });
        last = face.is_some().then_some(frame.time);
        if face.is_none() {
            filter.reset();
        }
        let mut slots = shared.slots();
        slots.state = failed.map_or(WorkerState::Running, WorkerState::Failed);
        if let Some(old) = slots.output.replace(TrackedFrame { frame, face }) {
            keep(&mut slots.spare, old.frame.data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(id: u8) -> Frame {
        Frame {
            data: vec![id; 6],
            width: 2,
            height: 2,
            stride: 2,
            time: Timestamp(id as _),
            ..Frame::default()
        }
    }

    fn wait<T>(mut f: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let Some(v) = f() {
                return v;
            }
            assert!(Instant::now() < end, "timed out");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    struct Broken;
    impl Track for Broken {
        fn track(&mut self, _: &Frame) -> Result<Option<Landmarks>, FaceError> {
            Err(FaceError::Frame)
        }
    }

    #[test]
    fn a_model_that_cannot_load_is_reported_and_no_frame_comes_back() {
        let w = FaceWorker::spawn_with::<Broken>(|| Err(FaceError::Model("missing".into())));
        wait(|| matches!(w.state(), WorkerState::Failed(_)).then_some(()));
        w.submit(frame(1));
        std::thread::sleep(Duration::from_millis(60));
        assert!(w.take().is_none());
    }

    #[test]
    fn repeated_failures_are_reported_and_frames_come_back_without_a_face() {
        let w = FaceWorker::spawn_with(|| Ok(Broken));
        for _ in 0..FAILURES {
            w.submit(frame(1));
            assert!(wait(|| w.take()).face.is_none());
        }
        assert!(matches!(w.state(), WorkerState::Failed(_)));
    }

    #[test]
    fn a_slow_tracker_skips_to_the_newest_frame() {
        struct Slow;
        impl Track for Slow {
            fn track(&mut self, _: &Frame) -> Result<Option<Landmarks>, FaceError> {
                std::thread::sleep(Duration::from_millis(80));
                Ok(None)
            }
        }
        let w = FaceWorker::spawn_with(|| Ok(Slow));
        w.submit(frame(1));
        wait(|| w.shared.slots().input.is_none().then_some(()));
        let started = Instant::now();
        for id in 2..=9 {
            w.submit(frame(id));
        }
        assert!(
            started.elapsed() < Duration::from_millis(40),
            "submit waited"
        );
        assert_eq!(wait(|| w.take()).frame.data[0], 1);
        assert_eq!(wait(|| w.take()).frame.data[0], 9);
        // Skipped frames gave their buffers back.
        assert!(w.buffer().capacity() >= 6);
    }
}
