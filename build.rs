use std::{env, process::Command};

// macOS builds link Sparkle.framework from the release that scripts/sparkle.sh downloads and verifies.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=scripts/sparkle.sh");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let script = format!("{}/scripts/sparkle.sh", env!("CARGO_MANIFEST_DIR"));
    let out = Command::new("sh")
        .arg(&script)
        .output()
        .expect("run scripts/sparkle.sh");
    if !out.status.success() {
        panic!(
            "scripts/sparkle.sh failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let dir = String::from_utf8(out.stdout).expect("Sparkle path is UTF-8");
    let dir = dir.trim();
    println!("cargo:rustc-link-search=framework={dir}");
    println!("cargo:rustc-link-lib=framework=Sparkle");
    // The bundle loads Sparkle from Contents/Frameworks; cargo run and cargo test load it from the cache,
    // whose rpath scripts/bundle-mac.sh removes from the bundled executable.
    println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path/../Frameworks");
    println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
}
