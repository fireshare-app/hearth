Hearth for Linux
================

The app for Fireshare servers. On Linux its interface opens in a window of a browser you have.

You need
  - 64-bit Linux on an Intel or AMD processor
  - Chrome, Chromium, Brave, Edge or Vivaldi
  - a Fireshare server with Hearth turned on

Install it, for your account only
  tar xzf Hearth-Linux-x64.tar.gz
  cd hearth
  ./install.sh

Then open Hearth from your menu, or run ~/.local/bin/hearth. It downloads newer versions by itself,
and installs them the next time you open it. You can turn that off under App settings, Updates.
To try it without installing, run ./hearth here instead.

If it doesn't find your browser: HEARTH_BROWSER=/path/to/it ~/.local/bin/hearth

What isn't there yet, compared with Windows
  - Sound with the screen you share. Others hear your microphone, and see the picture.
  - Recording games, push to talk outside the window, the tray, and notifications.
  - Opening invite links from a website. Paste them in Hearth instead.

If sharing asks nothing and says that nothing was picked: on Wayland it needs PipeWire and your
desktop's part of xdg-desktop-portal (xdg-desktop-portal-gnome, -kde, -wlr or -hyprland).

Your sign-in is in ~/.local/share/hearth/core/signed-in.json, which only your account can read.
Signing out in the app removes it. What Hearth did is in ~/.local/share/hearth/log.txt.

To remove it: ~/.local/share/hearth/app/install.sh --remove
