# Building Fireshare for Windows

## The installer

On Windows, install:

- [Rust](https://rustup.rs), which also asks for Visual Studio's "Desktop development with C++"
- [Node.js](https://nodejs.org) 24

Then, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

It prints where the installer is, and its SHA-256. The first build takes a while.

Once this repository is on GitHub, the **Windows** workflow does the same on every push, and keeps the installer as
a download on the run's page. Then nothing has to be installed.

## What to test first

These couldn't be tried on the Mac this was written on, so start with them:

1. **It installs and opens.** Windows warns that the publisher is unknown: choose **More info**, **Run anyway**.
2. **Join a server** with an invite link: the page's button should open the app.
3. **Voice**, with someone on another network. The top of the room says "Good connection", or "Slow route" when UDP
   port 7882 isn't reachable. If joining says "Voice is turned off in this build", the voice frame isn't kept
   apart from the app's commands as it should be: report it, and don't work around it.
4. **Share one app, with its sound.** Check that friends don't hear themselves.
5. **Share a whole screen**, on each monitor. The "You're sharing" bar should be on your screen and not in the picture.
6. **Which encoder it used.** Your own tile in the voice room says. On an NVIDIA card it should name NVIDIA, not the processor.
7. **Push to talk** while a game has focus. It can't work in a game that runs as administrator.
8. **Close, and open again from the tray.** Then turn on "Start with Windows" and sign in to Windows again.

## Working on it

The interface runs in Chrome too, with the app's real core behind it. In three terminals:

```sh
cargo run -p fireshare-core --example bridge -- /some/empty/folder /some/clip.mp4
npm --prefix ui run dev
npm --prefix ui run dev:voice
```

Open <http://127.0.0.1:5173>. The bridge answers only that page, on this computer, and forgets its sign-ins when it stops.

## Tests

```sh
cargo test --workspace
npm --prefix ui run check
```

`crates/core/tests/hostile.rs` plays a server that attacks the app. `crates/core/tests/server.rs` runs against a real
server when `FIRESHARE_TEST_SERVER`, `FIRESHARE_TEST_LOGIN` and `FIRESHARE_TEST_VIDEO` are set.

## A newer OBS

`crates/core/src/obs-33.0.3.json` lists each file the app takes from OBS's release, with its size and SHA-256.
`tools/obs_manifest.py` makes that list. Screen sharing has to be tested again after changing it, because the app
uses OBS's functions directly.

## Not done: updates

The app doesn't update itself yet. Tauri's updater needs a signing key that only the owner has, and losing it
means installed apps can never update again, so it wasn't made here. To add it:

1. Run `npx tauri signer generate`, and keep the key and its password somewhere safe and backed up.
2. Add `tauri-plugin-updater`, with the public key and the release address in `tauri.conf.json`.
3. Give the release job the private key as a secret.

Until then, people update by running a newer installer.
