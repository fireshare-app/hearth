Hearth, test build for Linux
============================

For trying shared screens and voice between a Linux PC and a Windows one. It isn't the finished
app: it is the app's own core, with its interface in a window of a browser.

You need
  - 64-bit Linux on an Intel or AMD processor
  - Chrome, Chromium, Brave, Edge or Vivaldi
  - a Fireshare server that runs the feat/direct-connections branch

Start it
  tar xzf hearth-linux-test.tar.gz
  cd hearth-linux-test
  ./selftest.sh      optional: checks in 10 seconds that direct connections work on this PC
  ./hearth.sh

If it doesn't find your browser: HEARTH_BROWSER=/path/to/it ./hearth.sh

What works
  Signing in, chat, clips, voice, and watching shared screens, directly and through the server.

What doesn't
  - Sharing this PC's screen. Share from Windows, and watch here.
  - Recording, push to talk outside the window, the tray, notifications, and updates.
  - Staying signed in: it forgets the server each time it ends.
  - Two of them at once on one PC.

What it did is in ~/.local/share/hearth-test/log.txt. To remove it, delete this folder and that
one. With a Snap or Flatpak browser there is also ~/snap/chromium/common/hearth-test or
~/.var/app/<the browser>/hearth-test.
