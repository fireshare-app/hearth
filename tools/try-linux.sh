#!/bin/sh
# Installs a package of Hearth for Linux in an empty home, opens it with a stand-in for the
# browser, and removes it again.
#   sh tools/try-linux.sh target/linux/Hearth_0.0.1-beta_x64-linux.tar.gz
set -e
package=$(readlink -f "$1")
HOME=$(mktemp -d)
export HOME
unset XDG_DATA_HOME
trap 'rm -rf "$HOME"' EXIT
share="$HOME/.local/share"
fail() {
    echo "WRONG: $1" >&2
    cat "$share/hearth/log.txt" >&2 2>/dev/null || true
    exit 1
}

cd "$HOME"
tar xzf "$package"
./hearth/install.sh
rm -rf hearth
[ -f "$share/applications/net.fireshare.hearth.desktop" ] || fail 'it is not in the menu'

cat > "$HOME/browser" <<'END'
#!/bin/sh
for a in "$@"; do case "$a" in --app=*) url=${a#--app=} ;; esac; done
at=http://127.0.0.1:5175/call/servers
ask() { curl -s -o "$HOME/body" -w '%{http_code}' -X POST -d '{}' -H 'Content-Type: application/json' -H 'Origin: http://127.0.0.1:5173' "$@" $at; }
{
    echo "page $(curl -s -o "$HOME/index" -w '%{http_code}' -L -c "$HOME/jar" "$url") $(grep -c '<div id="root"' "$HOME/index")"
    echo "let in $(ask -b "$HOME/jar") $(cat "$HOME/body")"
    echo "stranger $(ask)"
    curl -s -o /dev/null -c "$HOME/jar2" "$url"
    echo "same key again $(ask -b "$HOME/jar2")"
    echo "voice $(curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:5174/index.html)"
} > "$HOME/seen"
END
chmod +x "$HOME/browser"
export HEARTH_BROWSER="$HOME/browser"
hearth="$HOME/.local/bin/hearth"
# Git Bash on Windows, where these scripts can be tried too, copies instead of linking.
[ -L "$hearth" ] || hearth="$share/hearth/app/hearth"
"$hearth" || fail 'it did not open'
cat "$HOME/seen"
for line in 'page 200 1' 'let in 200 []' 'stranger 403' 'same key again 403' 'voice 200'; do
    grep -qxF "$line" "$HOME/seen" || fail "expected: $line"
done
[ ! -f "$share/hearth/running" ] || fail 'it says it still runs'

# A core that ends because a newer version is in its place: that one is started.
cat > "$share/hearth/app/hearth-core" <<'END'
#!/bin/sh
echo started >> "$HOME/starts"
[ "$(wc -l < "$HOME/starts")" -gt 1 ] || { echo 'ready one'; sleep 1; exit 75; }
echo 'ready two'
exec sleep 30
END
chmod +x "$share/hearth/app/hearth-core"
printf '#!/bin/sh\ncase "$1" in *two) echo new > "$HOME/new" ;; *) exec sleep 30 ;; esac\n' > "$HOME/browser"
"$hearth" || fail 'it did not start anew'
[ "$(cat "$HOME/new")" = new ] || fail 'the newer version was not opened'

"$share/hearth/app/install.sh" --remove
[ ! -e "$share/hearth/app" ] && [ ! -e "$share/applications/net.fireshare.hearth.desktop" ] || fail 'it was not removed'
echo 'Good: it installs, opens, lets one window in, restarts and is removed.'
