# Releasing

[Back to the README](../README.md)

Releases are built on a maintainer's Mac, not on CI. On a fresh Mac you need:

- the Rust targets: `rustup target add x86_64-apple-darwin aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu`;
- zig and cargo-zigbuild, for the Linux builds: `brew install zig`, `cargo install cargo-zigbuild --locked`;
- dist 0.34.0, the version `dist-workspace.toml` pins: `cargo install cargo-dist --version 0.34.0 --locked`;
- Docker (for example Colima), to try the Linux binaries;
- `jq`, and `gh` logged in.

The tag is annotated (`git tag -m`), so a `tag.gpgsign = true` git config signs it instead of failing.

1. Bump `version` in `Cargo.toml`, run `cargo build`, commit `Release X.Y.Z` and push to `main`.
2. Write the GitHub release notes to a file, starting with `## What's new in X.Y.Z`.
3. Run `scripts/release.sh X.Y.Z --notes-file <file>` (the version is `[package]`'s; a version with a `-`, such as `1.0.0-rc.1`, is published as a GitHub pre-release, never "latest", and checked at its own installer URL). It checks the tree, runs clippy, builds the four targets, the installer and the manifest, tags `vX.Y.Z`, creates the GitHub release with every artifact and checks the installer URL. For a stable release it also regenerates `Formula/dinoculus.rb` in [Poyoman39/homebrew-tap](https://github.com/Poyoman39/homebrew-tap), which installs the prebuilt binaries, with the new version and sha256s and pushes it to `main`.

## Testing

Run the installer or `dinoculus update` only with temporary `HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `CARGO_HOME`. The installer writes its receipt to `$XDG_CONFIG_HOME/dinoculus/dinoculus-receipt.json` (by default `~/.config/dinoculus/`), not under `CARGO_HOME`, so a test run with only a temporary `CARGO_HOME` overwrites your real receipt and stops your own install from updating.
