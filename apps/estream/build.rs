fn main() {
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    if let Err(e) = slint_build::compile_with_config("ui/app.slint", config) {
        panic!("Slint UI failed to compile: {e:?}");
    }

    // Platform app credentials: from the environment, else `.secrets/clutch.env` (not in git).
    // Without them, connecting that platform says it isn't available in this build.
    println!("cargo:rerun-if-changed=../../.secrets/clutch.env");
    let file = std::fs::read_to_string("../../.secrets/clutch.env").unwrap_or_default();
    for key in [
        "CLUTCH_YOUTUBE_CLIENT_ID",
        "CLUTCH_JAMENDO_CLIENT_ID",
        // App secrets (Google, Kick) are never built in: they live in the events relay
        // (services/events-relay), which swaps sign-in codes and renewals for tokens.
        "CLUTCH_KICK_CLIENT_ID",
        // Clutch's own services, when not the defaults in services.rs.
        "CLUTCH_EVENTS_URL",
        "CLUTCH_RELEASES_REPO",
        "CLUTCH_SITE_URL",
    ] {
        println!("cargo:rerun-if-env-changed={key}");
        let value = std::env::var(key).ok().or_else(|| {
            file.lines()
                .filter_map(|l| l.trim().split_once('='))
                .find(|(k, _)| k.trim() == key)
                .map(|(_, v)| v.trim().to_owned())
        });
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            println!("cargo:rustc-env={key}={value}");
        }
    }

    embed_templates();

    // The app icon and version info in clutch.exe (Explorer, the taskbar, shortcuts).
    println!("cargo:rerun-if-changed=assets/clutch.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/clutch.ico")
            .set("ProductName", "Clutch")
            .set(
                "FileDescription",
                "Clutch streaming, recording and clipping studio",
            )
            .set("CompanyName", "Clutch");
        if let Err(e) = res.compile() {
            println!("cargo:warning=app icon not embedded: {e}");
        }
    }
}

/// Every file under `templates/`, built into the app (`templates.rs` writes them out), so the
/// templates ship on every platform without installer changes.
fn embed_templates() {
    use std::fmt::Write as _;
    use std::path::{Path, PathBuf};
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else {
                out.push(p);
            }
        }
    }
    let root = Path::new("templates");
    println!("cargo:rerun-if-changed=templates");
    let mut files = Vec::new();
    walk(root, &mut files);
    let mut code = String::from("pub static FILES: &[(&str, &[u8])] = &[\n");
    // A stamp of the contents: a changed template is written out again.
    let mut stamp: u64 = 0xcbf2_9ce4_8422_2325;
    for f in &files {
        println!("cargo:rerun-if-changed={}", f.display());
        let rel = f
            .strip_prefix(root)
            .unwrap_or(f)
            .to_string_lossy()
            .replace('\\', "/");
        let abs = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join(f);
        let bytes = std::fs::read(f).unwrap_or_default();
        for b in rel.bytes().chain(bytes) {
            stamp = (stamp ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
        let _ = writeln!(
            code,
            "    ({rel:?}, include_bytes!({:?})),",
            abs.to_string_lossy()
        );
    }
    code.push_str("];\n");
    let _ = writeln!(code, "pub const STAMP: &str = \"{stamp:016x}\";");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default()).join("templates.rs");
    if let Err(e) = std::fs::write(&out, code) {
        panic!("can't write {}: {e}", out.display());
    }
}
