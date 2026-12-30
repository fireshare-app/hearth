#!/bin/sh
# Starts Hearth's test build for Linux: the app's core, and its interface in a window of a
# Chrome-like browser, with a profile of its own. Closing the window ends it.
cd "$(dirname "$0")" || exit 1
data="${XDG_DATA_HOME:-$HOME/.local/share}/hearth-test"

# Snap and Flatpak browsers may only write to folders of their own.
browser='' ; profile="$data/browser"
for name in "$HEARTH_BROWSER" google-chrome google-chrome-stable chromium chromium-browser brave-browser microsoft-edge microsoft-edge-stable vivaldi; do
    [ -n "$name" ] && command -v "$name" >/dev/null 2>&1 || continue
    browser=$name
    case "$(readlink -f "$(command -v "$name")")" in
        */snap/*|*/snap) profile="$HOME/snap/chromium/common/hearth-test" ;;
        *) if [ -d /snap/chromium ] && grep -qs snap "$(command -v "$name")"; then profile="$HOME/snap/chromium/common/hearth-test"; fi ;;
    esac
    break
done
if [ -z "$browser" ] && command -v flatpak >/dev/null 2>&1; then
    for id in com.google.Chrome org.chromium.Chromium com.brave.Browser com.microsoft.Edge; do
        flatpak info "$id" >/dev/null 2>&1 || continue
        browser="flatpak run $id" ; profile="$HOME/.var/app/$id/hearth-test"
        break
    done
fi
if [ -z "$browser" ]; then
    echo "This needs Chrome, Chromium, Brave, Edge or Vivaldi. Install one, or name yours: HEARTH_BROWSER=my-browser ./hearth.sh" >&2
    exit 1
fi

mkdir -p "$data/core" "$profile" && chmod 700 "$data" || exit 1
HEARTH_PAGES="$PWD/ui" ./hearth-core "$data/core" > "$data/log.txt" 2>&1 &
core=$!
trap 'kill $core 2>/dev/null' EXIT
trap 'exit 1' INT TERM
tries=0
until grep -q '^ready' "$data/log.txt"; do
    if ! kill -0 $core 2>/dev/null; then cat "$data/log.txt" >&2 ; exit 1; fi
    tries=$((tries + 1))
    if [ $tries -gt 50 ]; then echo "It didn't start. See $data/log.txt" >&2 ; exit 1; fi
    sleep 0.2
done
echo "Hearth is open in $browser. Close its window, or press Ctrl+C here, to end it."
# The same as the Windows app has its own windows do (src-tauri/src/windows.rs).
# $browser is two words with Flatpak.
$browser --app=http://127.0.0.1:5173 --user-data-dir="$profile" --no-first-run --no-default-browser-check \
    --autoplay-policy=no-user-gesture-required \
    --disable-features=LocalNetworkAccessChecks,LocalNetworkAccessChecksWebSockets,LocalNetworkAccessChecksWebRTC >/dev/null 2>&1
