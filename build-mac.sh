#!/bin/bash
# Builds Hearth for Mac, on a Mac. See BUILDING.md for what has to be there first.
# One app for both kinds of Mac: Apple's own processors and Intel's.
set -euo pipefail
cd "$(dirname "$0")"
for target in aarch64-apple-darwin x86_64-apple-darwin; do
    rustup target list --installed | grep -qx "$target" || rustup target add "$target"
done

npm ci --prefix ui
npm run build --prefix ui
rm -rf target/universal-apple-darwin/release/bundle
node ui/node_modules/@tauri-apps/cli/tauri.js build --target universal-apple-darwin -- --locked

image=$(ls target/universal-apple-darwin/release/bundle/dmg/Hearth_*_universal.dmg)
echo
echo "Image:   $image"
echo "SHA-256: $(shasum -a 256 "$image" | cut -d' ' -f1)"
