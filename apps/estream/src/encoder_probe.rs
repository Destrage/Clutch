//! Which video encoders open on this PC. Opening each candidate loads its driver runtime
//! (CUDA, AMF, QuickSync), which then stays in memory, and takes a couple of seconds. So the
//! probe runs in a short-lived `--probe-encoders` child process, and its result is cached in
//! settings until Clutch or a GPU driver changes. A driver that crashes while probing takes
//! only the child down; Clutch then probes in its own process.

use crate::settings::EncoderProbe;
use estream_media::encode;
use estream_media::speed::EncoderSpeed;
use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

/// The command-line flag that makes Clutch probe, print the encoders that open and exit.
pub const FLAG: &str = "--probe-encoders";

/// Followed by encoder names (comma separated): makes Clutch measure them, print and exit.
pub const MEASURE_FLAG: &str = "--measure-encoders";

/// The longest the probing child may take.
const TIMEOUT: Duration = Duration::from_secs(25);
/// The longest the measuring child may take: about two seconds per encoder and preset.
const MEASURE_TIMEOUT: Duration = Duration::from_secs(60);

/// Runs in the child: prints one encoder name per line.
pub fn run_child() -> i32 {
    for name in encode::probe_names() {
        println!("{name}");
    }
    0
}

/// Makes the encoder list known. Uses `cached` when its key matches `key`; otherwise probes
/// in a child process on a helper thread and returns the new result through `done` (to be
/// saved). Until then, [`encode::available`] waits for it instead of probing itself.
pub fn start(
    cached: Option<&EncoderProbe>,
    key: String,
    done: impl FnOnce(EncoderProbe) + Send + 'static,
) {
    if let Some(c) = cached.filter(|c| c.key == key) {
        tracing::info!("video encoders from the last probe (same Clutch and drivers)");
        encode::seed(&c.encoders);
        return;
    }
    encode::external_probe_started();
    let spawned = std::thread::Builder::new()
        .name("encoder probe".into())
        .spawn(move || match probe_in_child() {
            Ok(encoders) => {
                encode::seed(&encoders);
                done(EncoderProbe { key, encoders });
            }
            Err(e) => {
                tracing::warn!(error = %e, "the encoder probe process failed; probing in Clutch");
                encode::external_probe_failed();
            }
        });
    if spawned.is_err() {
        encode::external_probe_failed();
    }
}

/// The encoders to measure, when these are the measuring child's arguments.
pub fn measure_request(args: impl Iterator<Item = String>) -> Option<Vec<String>> {
    let mut args = args.skip_while(|a| a != MEASURE_FLAG);
    args.next()?;
    let names = args.next().unwrap_or_default();
    Some(names.split(',').map(str::to_owned).collect())
}

/// Runs in the measuring child.
pub fn run_measure_child(names: &[String]) -> i32 {
    estream_media::speed::measure_and_print(names);
    0
}

/// What a measurement returns: the speeds, or why there are none.
pub type Speeds = Result<Vec<EncoderSpeed>, String>;

/// A running measurement. Dropping it ends the measuring process.
pub struct Measurement {
    rx: Receiver<Speeds>,
    stop: Arc<AtomicBool>,
}

impl Measurement {
    /// The result, once it is there.
    pub fn result(&self) -> Option<Speeds> {
        match self.rx.try_recv() {
            Ok(speeds) => Some(speeds),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("the test stopped".into())),
        }
    }
}

impl Drop for Measurement {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

/// Measures `encoders` in a child process, without blocking.
pub fn measure(encoders: Vec<String>) -> Measurement {
    let (tx, rx) = channel();
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = stop.clone();
    let _ = std::thread::Builder::new()
        .name("encoder speed".into())
        .spawn(move || {
            let names = encoders.join(",");
            let result = run(&[MEASURE_FLAG, &names], MEASURE_TIMEOUT, &stopped).and_then(|text| {
                let speeds: Vec<EncoderSpeed> =
                    text.lines().filter_map(EncoderSpeed::parse).collect();
                if speeds.is_empty() {
                    return Err("no encoder could be measured".into());
                }
                Ok(speeds)
            });
            let _ = tx.send(result);
        });
    Measurement { rx, stop }
}

fn probe_in_child() -> Result<Vec<String>, String> {
    let started = Instant::now();
    let encoders = parse(&run(&[FLAG], TIMEOUT, &AtomicBool::new(false))?);
    tracing::info!(
        ms = started.elapsed().as_millis() as u64,
        ?encoders,
        "video encoders probed in a child process"
    );
    Ok(encoders)
}

/// Runs Clutch with `args` and returns what it prints, killing it after `timeout` or on `stop`.
fn run(args: &[&str], timeout: Duration, stop: &AtomicBool) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let started = Instant::now();
    let mut child = command.spawn().map_err(|e| e.to_string())?;
    let mut stdout = child.stdout.take().ok_or("no output")?;
    // Read on another thread so a stuck child can be killed after the timeout.
    let reader = std::thread::spawn(move || {
        let mut text = String::new();
        let _ = stdout.read_to_string(&mut text);
        text
    });
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status,
            None if started.elapsed() > timeout || stop.load(Ordering::Acquire) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out or stopped".into());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("exited with {status}"));
    }
    Ok(text)
}

/// The encoder names in the child's output (other lines are ignored).
fn parse(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim)
        .filter(|l| encode::label(l).is_some())
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_measuring_child_gets_its_encoders() {
        let args = |list: &[&str]| {
            let list: Vec<String> = list.iter().map(|a| a.to_string()).collect();
            measure_request(list.into_iter())
        };
        let names = args(&["clutch", MEASURE_FLAG, "h264_nvenc,h264_qsv"]).unwrap();
        assert_eq!(names, ["h264_nvenc", "h264_qsv"]);
        assert_eq!(args(&["clutch", FLAG]), None);
    }

    #[test]
    fn reads_encoder_names_only() {
        let out = "h264_nvenc\r\nlibopenh264\nsome driver chatter\n\nav1_nvenc\n";
        assert_eq!(parse(out), ["h264_nvenc", "libopenh264", "av1_nvenc"]);
    }
}
