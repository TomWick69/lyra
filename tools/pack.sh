#!/bin/sh
# Builds Lyra and packs it for others: out/Lyra v1.2.3.zip, with Lyra v1.2.3.exe in it.
set -e
cd "$(dirname "$0")/.."
sh tools/check/cross.sh
name="Lyra v$(cargo pkgid -p lyra-app | sed 's/.*[#@]//')"
mkdir -p out
cp target/cross/x86_64-pc-windows-gnu/release/Lyra.exe "out/$name.exe"
cd out
rm -f "$name.zip"
zip -q -X "$name.zip" "$name.exe"
echo "out/$name.zip"
