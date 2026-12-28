//! Windows: gets Microsoft's ONNX Runtime once (checked against its published SHA-256) and copies
//! the DLL next to built programs and test runners, as `estream-media` does with FFmpeg. Without
//! it everything still builds and runs; face tracking then says that it isn't available.
//! Elsewhere the library is linked in.

use std::path::{Path, PathBuf};
use std::process::Command;

const NAME: &str = "onnxruntime-win-x64-1.24.4";
const URL: &str = "https://github.com/microsoft/onnxruntime/releases/download/v1.24.4";
const SHA256: &str = "d2319fddfb6ea4db99ccc4b60c85c517bcd855721f5daa6a06d40d7cb2ee2357";
const DLL: &str = "onnxruntime.dll";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../third_party/onnxruntime")
        .join(NAME);
    let dll = dir.join("lib").join(DLL);
    println!("cargo:rerun-if-changed={}", dll.display());
    if !dll.exists()
        && let Err(e) = download(&dir)
    {
        println!("cargo:warning=avatars won't work in this build: ONNX Runtime: {e}");
        return;
    }
    // OUT_DIR = target/<profile>/build/<crate>-<hash>/out
    let out = std::env::var_os("OUT_DIR").map(PathBuf::from);
    let Some(profile) = out.as_deref().and_then(|o| o.ancestors().nth(3)) else {
        return;
    };
    for dir in ["", "deps", "examples"] {
        let dir = profile.join(dir);
        let _ = std::fs::create_dir_all(&dir);
        let target = dir.join(DLL);
        let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
        if size(&target) != size(&dll)
            && let Err(e) = std::fs::copy(&dll, &target)
        {
            println!("cargo:warning={}: {e}", target.display());
        }
    }
}

fn run(command: &mut Command) -> Result<String, String> {
    let out = command.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}

/// Unpacks the DLL and its licenses into `dir`.
fn download(dir: &Path) -> Result<(), String> {
    let parent = dir.parent().ok_or("no folder")?;
    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    // Its own name per process: two builds may run at once.
    let zip = parent.join(format!("{NAME}-{}.zip", std::process::id()));
    let result = (|| {
        run(Command::new("curl.exe")
            .args(["-sSL", "--fail", "--retry", "3", "-o"])
            .arg(&zip)
            .arg(format!("{URL}/{NAME}.zip")))?;
        let hash = run(Command::new("certutil.exe")
            .arg("-hashfile")
            .arg(&zip)
            .arg("SHA256"))?;
        if !hash.lines().any(|l| l.trim() == SHA256) {
            return Err("the download doesn't match its checksum".into());
        }
        // Windows' own tar; Git's can't read ZIP files.
        let system = std::env::var_os("SystemRoot").map(PathBuf::from);
        let tar = system.ok_or("no Windows folder")?.join("System32/tar.exe");
        run(Command::new(tar)
            .arg("-xf")
            .arg(&zip)
            .arg("-C")
            .arg(parent)
            .args(
                ["lib/onnxruntime.dll", "LICENSE", "ThirdPartyNotices.txt"]
                    .map(|f| format!("{NAME}/{f}")),
            ))
        .map(|_| ())
    })();
    let _ = std::fs::remove_file(&zip);
    result
}
