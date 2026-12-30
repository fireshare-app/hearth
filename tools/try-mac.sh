#!/bin/bash
# Looks at an image that build-mac.sh made, and whether the app in it starts and keeps running.
# usage: tools/try-mac.sh target/universal-apple-darwin/release/bundle/dmg/Hearth_*_universal.dmg
set -euo pipefail
wrong() { echo "$1" >&2; exit 1; }
[ $# -eq 1 ] || wrong 'Give it one image.'
place=$(mktemp -d)
pid=
over() {
    [ -z "$pid" ] || kill "$pid" 2>/dev/null || true
    hdiutil detach "$place/image" -quiet 2>/dev/null || true
    rm -rf "$place/Hearth.app"
}
trap over EXIT
mkdir "$place/image"
hdiutil attach "$1" -mountpoint "$place/image" -nobrowse -readonly -quiet
cp -R "$place/image/Hearth.app" "$place/"
app=$place/Hearth.app
about() { /usr/libexec/PlistBuddy -c "Print :$1" "$app/Contents/Info.plist"; }
program=$app/Contents/MacOS/$(about CFBundleExecutable)

codesign --verify --deep --strict "$app" || wrong 'Its signature is not whole: macOS would call it damaged.'
[[ $(codesign -d --entitlements - "$app" 2>/dev/null) == *com.apple.security.device.audio-input* ]] || wrong 'It may not use the microphone.'
[ -n "$(about NSMicrophoneUsageDescription)" ] || wrong 'It does not say why it wants the microphone.'
[[ $(about CFBundleURLTypes) == *fireshare* ]] || wrong 'It does not open invites.'
for kind in arm64 x86_64; do
    [[ " $(lipo -archs "$program") " == *" $kind "* ]] || wrong "It is not for $kind."
done

"$program" --quiet > "$place/said" 2>&1 &
pid=$!
sleep 15
kill -0 "$pid" 2>/dev/null || { cat "$place/said"; wrong 'It ended by itself.'; }
echo 'It is whole, and it starts.'
