#!/bin/sh
# Builds Lyra.exe on Linux, the same way every time: same tools, same file.
#   needs: rustup target add x86_64-pc-windows-gnu, and mingw-w64
set -e
cd "$(dirname "$0")/../.."
src=$(ls -d "${CARGO_HOME:-$HOME/.cargo}"/registry/src/* | head -1)
sys=$(rustc --print sysroot)
export RUSTFLAGS="--remap-path-prefix=$src=/crates --remap-path-prefix=$sys=/rust --remap-path-prefix=$PWD=/lyra -C link-arg=-Wl,--no-insert-timestamp"
CARGO_TARGET_DIR=target/cross cargo build --release --locked --target x86_64-pc-windows-gnu -p lyra-app --bin Lyra --example fake_player
sha256sum target/cross/x86_64-pc-windows-gnu/release/Lyra.exe
