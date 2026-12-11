use std::env;
use std::fs;
use std::io;

fn main() -> io::Result<()> {
    let version = env::var("CARGO_PKG_VERSION").map_err(io::Error::other)?;
    let name = fs::read_to_string("RELEASE_NAME")?;
    let name = name.trim();
    let full = if name.is_empty() {
        version
    } else {
        format!("{version} ({name})")
    };
    println!("cargo:rerun-if-changed=RELEASE_NAME");
    println!("cargo:rustc-env=DINOCULUS_VERSION={full}");
    Ok(())
}
