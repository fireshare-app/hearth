#!/bin/sh
# Puts Hearth in your own folder and in the menu, for your account only. No root needed.
#   ./install.sh            installs it, or a newer version over it
#   ./install.sh --remove   takes it away again
set -e
share="${XDG_DATA_HOME:-$HOME/.local/share}"
app="$share/hearth/app"
command="$HOME/.local/bin/hearth"
entry="$share/applications/net.fireshare.hearth.desktop"
icon="$share/icons/hicolor/128x128/apps/net.fireshare.hearth.png"

if [ "$1" = --remove ]; then
    rm -rf "$app"
    rm -f "$command" "$entry" "$icon"
    echo "Hearth is gone. Your sign-in and settings are still in $share/hearth: delete that folder too if you won't be back."
    exit
fi

cd "$(dirname "$0")"
if [ ! -f hearth-core ]; then
    echo "Run this from the folder Hearth was unpacked to." >&2
    exit 1
fi
rm -rf "$app.new"
mkdir -p "$app.new" "$(dirname "$command")" "$(dirname "$entry")" "$(dirname "$icon")"
cp -R ./* "$app.new/"
# Only what was installed is replaced by an update.
touch "$app.new/installed"
rm -rf "$app"
mv "$app.new" "$app"
ln -sf "$app/hearth" "$command"
cp "$app/hearth.png" "$icon"
cat > "$entry" <<END
[Desktop Entry]
Type=Application
Name=Hearth
Comment=Clips, chat and voice on your Fireshare server
Exec="$app/hearth"
Icon=net.fireshare.hearth
Categories=Network;InstantMessaging;
StartupWMClass=Hearth
END
update-desktop-database "$share/applications" 2>/dev/null || true
echo "Hearth is installed. Open it from your menu, or run: $command"
