#!/bin/sh
# Builds the browser from the source on this PC, then packs it into the setup window.
set -eu
cd "$(dirname "$0")/.."
cargo build --release
cargo build --release --manifest-path torrent/Cargo.toml --target-dir torrent/target
# Beside the browser, so that "cargo run" finds it too.
cp torrent/target/release/viewzero-torrent target/release/
VZ_APP="$PWD/target/release/viewzero" VZ_TORRENT="$PWD/target/release/viewzero-torrent" cargo build --release --manifest-path setup-linux/Cargo.toml
mkdir -p dist
cp setup-linux/target/release/viewzero-setup-linux dist/ViewZero-Setup
echo "Ready: $PWD/dist/ViewZero-Setup"
