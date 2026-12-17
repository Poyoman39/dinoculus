use std::env;
use std::fs;
use std::io;
use std::path::Path;

fn main() -> io::Result<()> {
    let version = env::var("CARGO_PKG_VERSION").map_err(io::Error::other)?;
    let out_dir = env::var("OUT_DIR").map_err(io::Error::other)?;
    let art = fs::read_to_string(format!("assets/releases/v{version}.ans")).unwrap_or_default();
    fs::write(Path::new(&out_dir).join("release_art.ans"), art)?;
    let name = fs::read_to_string("RELEASE_NAME")?;
    let name = name.trim();
    let full = if name.is_empty() {
        version
    } else {
        format!("{version} ({name})")
    };
    println!("cargo:rerun-if-changed=RELEASE_NAME");
    println!("cargo:rerun-if-changed=assets/releases");
    println!("cargo:rustc-env=DINOCULUS_VERSION={full}");
    println!("cargo:rustc-env=DINOCULUS_RELEASE_NAME={name}");
    Ok(())
}
