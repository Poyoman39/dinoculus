# Releasing

[Back to the README](../README.md)

Releases are built on a maintainer's Mac, not on CI. On a fresh Mac you need:

- the Intel Mac target: `rustup target add x86_64-apple-darwin`;
- dist at the version `dist-workspace.toml` pins (`cargo-dist-version`): `cargo install cargo-dist --version <that version> --locked`;
- Docker that runs both `linux/arm64` and `linux/amd64` images (for example Colima with Rosetta: `colima start --vm-type vz --vz-rosetta`), for the Linux builds and to try the Linux binaries;
- `uv`, for `scripts/release-art.py`;
- `jq`, and `gh` logged in.

The tag is annotated (`git tag -m`), so a `tag.gpgsign = true` git config signs it instead of failing.

1. Bump `version` in `Cargo.toml`, write a new release name in `RELEASE_NAME` and run `cargo build`. The release agent picks the name on its own, never asks. It shows in the release title (`vX.Y.Z — Name`) and in `dinoculus --version` (`dinoculus X.Y.Z (Name)`); `scripts/release.sh` refuses an empty `RELEASE_NAME`. A name is never reused: list past ones with `git tag -n` (`dinoculus X.Y.Z (Name)`) or `gh release list` (`vX.Y.Z — Name`); releases up to v0.8.1 have no name. Pick any of these schemes:
   - adjective + dinosaur (Sleepy Raptor, Grumpy Stegosaurus);
   - dinosaur + cat gesture (Kneading Raptor, Purring Diplodocus);
   - cat + geological era (Jurassic Tabby, Permian Persian);
   - animal + eye or gaze, a nod to "oculus" (Watchful Raptor, Side-Eye Sphynx);
   - cat mischief × dinosaur (Box-Stuck Raptor, Hairball Stegosaurus).
2. Draw the release name: call omp's `generate_image` once, at 1:1 and 1024x1024, with a subject from the release name (for example "a grumpy therizinosaurus ..., funny and endearing, no text") and this style: "low-resolution pixel-art sprite, chunky square pixels on a coarse grid, about 64 pixels wide character, shaded with light from the top-left: every color has exactly 3 tones (light, base, shadow), crisp pixel clusters, no gradients, no anti-aliasing, flat dark purple #21144a background; strict palette only: green #39d353 / #26a641 / #006d32 for the body, red #f28a7e / #e5484d / #9a2f4a for accents, white #fcfce6 for eye, beak and belly, dark indigo #04020e outline; no yellow, no orange, no pink, no lilac". Run `uv run --with pillow scripts/release-art.py <generated image> X.Y.Z`: it writes `assets/releases/vX.Y.Z.png` and its 48x24 terminal version `assets/releases/vX.Y.Z.ans` (`cat` it to see it). Commit both with the bump as `Release X.Y.Z` and push to `main`.
3. Write the GitHub release notes to a file, starting with `<img src="https://raw.githubusercontent.com/Poyoman39/dinoculus/vX.Y.Z/assets/releases/vX.Y.Z.png" alt="vX.Y.Z — Name" width="400">`, then `## What's new in X.Y.Z`. The image URL resolves once `scripts/release.sh` pushes the tag, before it creates the release.
4. Run `scripts/release.sh X.Y.Z --notes-file <file>` (the version is `[package]`'s; a version with a `-`, such as `1.0.0-rc.1`, is published as a GitHub pre-release, never "latest", and checked at its own installer URL). It checks the tree and that `scripts/linux-build.Dockerfile` uses the Rust version of `rust-toolchain.toml`, runs clippy and the tests, builds the two Linux targets in Debian bookworm containers (`scripts/linux-build.Dockerfile`, glibc 2.36; the binaries need glibc 2.35 or later) and the two macOS targets, then the installer and the manifest, tags `vX.Y.Z`, creates the GitHub release with every artifact and checks the installer URL. For a stable release it also regenerates `Formula/dinoculus.rb` in [Poyoman39/homebrew-tap](https://github.com/Poyoman39/homebrew-tap), which installs the prebuilt binaries, with the new version and sha256s and pushes it to `main`.

## Testing

Run the installer or `dinoculus update` only with temporary `HOME`, `XDG_CONFIG_HOME`, `XDG_STATE_HOME` and `CARGO_HOME`. The installer writes its receipt to `$XDG_CONFIG_HOME/dinoculus/dinoculus-receipt.json` (by default `~/.config/dinoculus/`), not under `CARGO_HOME`, so a test run with only a temporary `CARGO_HOME` overwrites your real receipt and stops your own install from updating.
