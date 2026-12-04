//! Which video encoders open on this PC. Opening each candidate loads its driver runtime
//! (CUDA, AMF, QuickSync), which then stays in memory, and takes a couple of seconds. So the
//! probe runs in a short-lived `--probe-encoders` child process, and its result is cached in
//! settings until Clutch or a GPU driver changes. A driver that crashes while probing takes
//! only the child down; Clutch then probes in its own process.

use crate::settings::EncoderProbe;
use estream_media::encode;
use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The command-line flag that makes Clutch probe, print the encoders that open and exit.
pub const FLAG: &str = "--probe-encoders";

/// The longest the child may take.
const TIMEOUT: Duration = Duration::from_secs(25);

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

fn probe_in_child() -> Result<Vec<String>, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut command = Command::new(exe);
    command
        .arg(FLAG)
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
            None if started.elapsed() > TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("timed out".into());
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let text = reader.join().unwrap_or_default();
    if !status.success() {
        return Err(format!("exited with {status}"));
    }
    let encoders = parse(&text);
    tracing::info!(
        ms = started.elapsed().as_millis() as u64,
        ?encoders,
        "video encoders probed in a child process"
    );
    Ok(encoders)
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
    fn reads_encoder_names_only() {
        let out = "h264_nvenc\r\nlibopenh264\nsome driver chatter\n\nav1_nvenc\n";
        assert_eq!(parse(out), ["h264_nvenc", "libopenh264", "av1_nvenc"]);
    }
}
