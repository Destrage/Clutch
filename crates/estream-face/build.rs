//! Link arguments for the prebuilt ONNX Runtime on Windows. They only reach this crate's own tests:
//! a program that links the crate needs the same ones from its own build script.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let cfg = |name: &str| std::env::var(name).unwrap_or_default();
    if cfg("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    // It imports DirectML, which Clutch never uses. Loading it on first use means never.
    let mut args = vec!["/DELAYLOAD:DirectML.dll", "delayimp.lib"];
    // It expects the C runtime as a DLL, but releases have it built in. The part it misses (the
    // Universal CRT) belongs to Windows 10 and later, so take that from Windows. The C++ library
    // (`MSVCP140.dll`) can't be built in: it has to be installed with the program.
    if cfg("CARGO_CFG_TARGET_FEATURE")
        .split(',')
        .any(|f| f == "crt-static")
    {
        args.extend(["/NODEFAULTLIB:libucrt.lib", "/DEFAULTLIB:ucrt.lib"]);
    }
    for arg in args {
        println!("cargo:rustc-link-arg-tests={arg}");
        // Unit tests of the library.
        println!("cargo:rustc-link-arg={arg}");
    }
}
