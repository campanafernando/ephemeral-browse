#!/bin/sh
# Builds the rowser binary for every platform the install script picks from, into rust/dist/<target>/rowser[.exe]
# (the layout `bun scripts/npm-package.ts platforms --binaries rust/dist` packs), prints each file's size and SHA-256,
# and writes rust/dist/SHA256SUMS (paths relative to rust/dist; verify with `cd rust/dist && sha256sum -c SHA256SUMS`).
#   BROWSE_VERSION=0.1.0 script/release.sh [target...]     e.g. linux-x64 darwin-arm64; no target: all
# Run `bun install --frozen-lockfile && bun run build:ui` first: the relay embeds rust/crates/browse-relay/ui-dist
# (and falls back to the committed ui-fallback shell when it is absent).
# Linux targets build with cargo-zigbuild (the gnu ones against glibc 2.17, as the release does), macOS ones too unless
# this is a Mac, and Windows with cargo-xwin unless this is Windows. Install them with
# `cargo install cargo-zigbuild cargo-xwin` and add the rustup targets. The release workflow builds the same way.
# Reproducible inputs: SOURCE_DATE_EPOCH defaults to the git commit time (override via env); BROWSE_VERSION and
# BROWSE_BUILD_ID default to the Rust workspace version; compiler paths are remapped out of the binary. The Linux
# build-id flag is unverified locally because zig/cargo-zigbuild are not installed; see docs/rowser/RELEASE-PREP.md.
set -eu
cd "$(dirname "$0")/.."

all="linux-x64 linux-arm64 linux-x64-musl linux-arm64-musl darwin-arm64 darwin-x64 windows-x64"
[ $# -gt 0 ] && all="$*"

triple() {
    case "$1" in
        linux-x64) echo x86_64-unknown-linux-gnu ;;
        linux-arm64) echo aarch64-unknown-linux-gnu ;;
        linux-x64-musl) echo x86_64-unknown-linux-musl ;;
        linux-arm64-musl) echo aarch64-unknown-linux-musl ;;
        darwin-arm64) echo aarch64-apple-darwin ;;
        darwin-x64) echo x86_64-apple-darwin ;;
        windows-x64) echo x86_64-pc-windows-msvc ;;
        *) echo "unknown target $1" >&2; exit 1 ;;
    esac
}

# Deterministic build inputs (docs/rowser/RELEASE-PREP.md).
if [ -z "${SOURCE_DATE_EPOCH:-}" ]; then
    SOURCE_DATE_EPOCH=$(git log -1 --format=%ct 2>/dev/null || true)
fi
: "${SOURCE_DATE_EPOCH:=0}"
export SOURCE_DATE_EPOCH

workspace_version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
version=${BROWSE_VERSION:-$workspace_version}
: "${BROWSE_BUILD_ID:=$version}"
BROWSE_VERSION=$version
export BROWSE_VERSION BROWSE_BUILD_ID

cargo_home=${CARGO_HOME:-${HOME:-}/.cargo}
remap_flags="--remap-path-prefix=$(pwd)=/build/rowser --remap-path-prefix=$cargo_home=/cargo"
rustflags="${RUSTFLAGS:-} $remap_flags"

host=$(rustc -vV | sed -n 's/^host: //p')
mkdir -p dist
sums=""
for name in $all; do
    target=$(triple "$name")
    build_target=$target
    flags=$rustflags
    case "$target" in
        *-linux-gnu) build="cargo zigbuild" build_target="$target.2.17"; flags="$flags -C link-arg=-Wl,--build-id=sha1" ;;
        *-linux-musl) build="cargo zigbuild"; flags="$flags -C link-arg=-Wl,--build-id=sha1" ;;
        *-pc-windows-msvc)
            if [ "$target" = "$host" ]; then build="cargo build"; else build="cargo xwin build"; fi
            flags="$flags -C target-feature=+crt-static" ;;
        *) if [ "$target" = "$host" ] || [ "$(uname -s)" = Darwin ]; then build="cargo build"; else build="cargo zigbuild"; fi ;;
    esac
    RUSTFLAGS="$flags" $build --release --locked -p rowser --target "$build_target"
    exe=rowser; [ "$name" = windows-x64 ] && exe=rowser.exe
    mkdir -p "dist/$name"
    cp "target/$target/release/$exe" "dist/$name/$exe"
    file="dist/$name/$exe"
    size=$(wc -c <"$file" | tr -d ' ')
    sum=$( (sha256sum "$file" 2>/dev/null || shasum -a 256 "$file") | cut -d' ' -f1)
    echo "$name $size $sum"
    sums="$sums$sum  $name/$exe
"
done
printf '%s' "$sums" | LC_ALL=C sort >"dist/SHA256SUMS"
