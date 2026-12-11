#!/bin/sh
set -eu

usage() {
  echo "usage: scripts/release.sh <version> --notes-file <file>" >&2
  exit 2
}

[ $# -eq 3 ] && [ "$2" = "--notes-file" ] || usage
version=$1
notes=$3
tag="v$version"
[ -f "$notes" ] || { echo "notes file not found: $notes" >&2; exit 1; }

cd "$(dirname "$0")/.."

[ -z "$(git status --porcelain)" ] || { echo "the working tree is not clean" >&2; exit 1; }
[ "$(git rev-parse --abbrev-ref HEAD)" = main ] || { echo "not on main" >&2; exit 1; }
current=$(sed -n '/^\[package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ "$current" = "$version" ] || { echo "Cargo.toml is at $current, not $version" >&2; exit 1; }
name=$(cat RELEASE_NAME)
[ -n "$name" ] || { echo "RELEASE_NAME is empty" >&2; exit 1; }
git fetch -q origin main
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/main)" ] || { echo "main is not in sync with origin/main" >&2; exit 1; }
! git rev-parse -q --verify "refs/tags/$tag" >/dev/null || { echo "tag $tag already exists" >&2; exit 1; }

toolchain=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
docker_rust=$(sed -n 's/^FROM rust:\([^-]*\)-.*$/\1/p' scripts/linux-build.Dockerfile)
[ "$toolchain" = "$docker_rust" ] || { echo "scripts/linux-build.Dockerfile uses Rust $docker_rust but rust-toolchain.toml uses $toolchain" >&2; exit 1; }

cargo clippy --all-targets --locked -- -D warnings
cargo test --locked

rm -rf target/distrib
for target in aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu; do
  platform="linux/${target%%-*}"
  image="dinoculus-linux-build:${target%%-*}"
  docker build -q --platform "$platform" -t "$image" -f scripts/linux-build.Dockerfile scripts >/dev/null
  docker run --rm --platform "$platform" -v "$PWD:/src" -w /src -e "CARGO_TARGET_DIR=target/docker/$target" "$image" \
    dist build --artifacts=local --tag="$tag" --target "$target"
done
dist build --artifacts=local --tag="$tag" --target aarch64-apple-darwin --target x86_64-apple-darwin
dist build --artifacts=global --tag="$tag"
grep -h . target/distrib/*.sha256 > target/distrib/sha256.sum
manifest=$(mktemp)
dist manifest --artifacts=all --output-format=json --no-local-paths --tag="$tag" > "$manifest"
mv "$manifest" target/distrib/dist-manifest.json
chmod 644 target/distrib/dist-manifest.json

assets="dist-manifest.json dinoculus-installer.sh sha256.sum source.tar.gz source.tar.gz.sha256"
for target in aarch64-apple-darwin x86_64-apple-darwin aarch64-unknown-linux-gnu x86_64-unknown-linux-gnu; do
  assets="$assets dinoculus-$target.tar.xz dinoculus-$target.tar.xz.sha256"
done
files=""
for asset in $assets; do
  [ -s "target/distrib/$asset" ] || { echo "missing artifact: $asset" >&2; exit 1; }
  files="$files target/distrib/$asset"
done

body=$(mktemp)
trap 'rm -f "$body"' EXIT
{ cat "$notes"; echo; jq -r .announcement_github_body target/distrib/dist-manifest.json; } > "$body"

git tag -m "dinoculus $version ($name)" "$tag"
git push -q origin "$tag"
case "$version" in
*-*)
  gh release create "$tag" --title "$tag — $name" --notes-file "$body" --prerelease $files
  installer="https://github.com/Poyoman39/dinoculus/releases/download/$tag/dinoculus-installer.sh"
  ;;
*)
  gh release create "$tag" --title "$tag — $name" --notes-file "$body" $files
  installer="https://github.com/Poyoman39/dinoculus/releases/latest/download/dinoculus-installer.sh"
  tap=$(mktemp -d)
  gh repo clone Poyoman39/homebrew-tap "$tap" -- -q
  sha() { cut -d ' ' -f 1 "target/distrib/dinoculus-$1.tar.xz.sha256"; }
  base="https://github.com/Poyoman39/dinoculus/releases/download/$tag"
  cat > "$tap/Formula/dinoculus.rb" <<EOF
class Dinoculus < Formula
  desc "Native code review window built with GPUI"
  homepage "https://github.com/Poyoman39/dinoculus"
  license "LGPL-3.0-only"

  on_macos do
    on_arm do
      url "$base/dinoculus-aarch64-apple-darwin.tar.xz"
      sha256 "$(sha aarch64-apple-darwin)"
    end
    on_intel do
      url "$base/dinoculus-x86_64-apple-darwin.tar.xz"
      sha256 "$(sha x86_64-apple-darwin)"
    end
  end

  on_linux do
    on_arm do
      url "$base/dinoculus-aarch64-unknown-linux-gnu.tar.xz"
      sha256 "$(sha aarch64-unknown-linux-gnu)"
    end
    on_intel do
      url "$base/dinoculus-x86_64-unknown-linux-gnu.tar.xz"
      sha256 "$(sha x86_64-unknown-linux-gnu)"
    end
  end

  def install
    bin.install "dinoculus"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/dinoculus --version")
  end
end
EOF
  git -C "$tap" commit -qam "dinoculus $version"
  git -C "$tap" push -q origin main
  rm -rf "$tap"
  ;;
esac

status=$(curl -sIL -o /dev/null -w '%{http_code}' "$installer")
echo "Released $tag; installer URL status: $status"
[ "$status" = 200 ]
