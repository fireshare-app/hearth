#!/bin/bash
# Builds Hearth for Linux. See BUILDING.md for what has to be there first.
# One program that needs nothing of the system it runs on, so it works on any distribution. The C
# in it is compiled by Zig, which has that system's own library with it. It builds on Linux, and
# on Windows in Git Bash.
set -euo pipefail
cd "$(dirname "$0")"
target=x86_64-unknown-linux-musl
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
out=target/linux
name="Hearth_${version}_x64-linux.tar.gz"

command -v zig >/dev/null || { echo "Zig isn't here. See BUILDING.md." >&2; exit 1; }
rustup target list --installed | grep -qx "$target" || rustup target add "$target"

npm ci --prefix ui
rm -rf "$out"
mkdir -p "$out/hearth/ui"
(
    cd ui
    npx tsc --noEmit
    npx vite build --mode bridge --outDir "../$out/hearth/ui/app"
    npx vite build --config vite.voice.ts --mode bridge --outDir "../../$out/hearth/ui/voice"
)

flags='-target x86_64-linux-musl -fno-sanitize=all'
export CC_x86_64_unknown_linux_musl='zig cc' CXX_x86_64_unknown_linux_musl='zig c++' AR_x86_64_unknown_linux_musl='zig ar'
export CFLAGS_x86_64_unknown_linux_musl="$flags" CXXFLAGS_x86_64_unknown_linux_musl="$flags"
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
cargo build --locked --release -p fireshare-core --example bridge --target "$target"

cp "target/$target/release/examples/bridge" "$out/hearth/hearth-core"
cp linux/hearth linux/install.sh linux/README.txt LICENSE THIRD-PARTY.txt "$out/hearth/"
cp src-tauri/icons/128x128.png "$out/hearth/hearth.png"
# Who may run what is said here, as Windows doesn't keep that.
(
    cd "$out"
    run='hearth/hearth hearth/hearth-core hearth/install.sh'
    who='--owner=0 --group=0 --numeric-owner --sort=name'
    tar -cf hearth.tar $who --mode=644 $(find hearth -type f ! -name hearth ! -name hearth-core ! -name install.sh)
    tar -rf hearth.tar $who --mode=755 $run
    gzip -n < hearth.tar > "$name"
    rm hearth.tar
    echo
    echo "Package: $out/$name"
    echo "SHA-256: $(sha256sum "$name" | cut -d' ' -f1)"
)
