# Building Hearth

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
8. **Away.** Set "Show me as away" to 5 minutes and leave the PC alone. A friend should see you go away, and come
   back when you touch it. Playing with a controller, or talking in voice, should keep you online, and so
   should a second PC that is in use.
9. **Close, and open again from the tray.** Then turn on "Start with Windows" and sign in to Windows again.

## Working on it

The interface runs in Chrome too, with the app's real core behind it. In three terminals:

```sh
cargo run -p fireshare-core --example bridge -- /some/empty/folder /some/clip.mp4
npm --prefix ui run dev
npm --prefix ui run dev:voice
```

Open <http://127.0.0.1:5173>. The bridge answers only that page, on this computer, and forgets its sign-ins when it stops.

## A test build for Linux

For trying connections between a Linux PC and a Windows one. WebKitGTK, which Tauri uses on Linux, comes without WebRTC,
so there is no Linux app yet: this is the bridge above and the built interface, in a window of a Chrome-like browser.
On Linux, with Rust and a C compiler:

```sh
cargo build --release -p fireshare-core --example bridge
cd ui && npx vite build --mode bridge --outDir ../target/linux/ui/app && npx vite build --config vite.voice.ts --mode bridge --outDir ../../target/linux/ui/voice && cd ..
cp target/release/examples/bridge target/linux/hearth-core && cp tools/linux-test/hearth.sh target/linux/
./target/linux/hearth.sh
```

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
uses OBS's functions directly. The same goes for recording. `ffmpeg-9.1.json` is such a list too, of the two files taken from FFmpeg's release.

## Releases

The app looks for a newer version when it opens, and every six hours after. It reads `latest.json` from this
repository's newest release (`crates/core/src/update.rs`), so **the releases have to be public**. It only runs an installer
that was signed with the owner's key.

Once, by the owner:

1. Run `npx --prefix ui tauri signer generate -w fireshare.key`, and keep `fireshare.key` and its password somewhere safe and
   backed up. Without them, installed apps can never update again. Neither belongs in this repository.
2. Put what is in `fireshare.key.pub` in `crates/core/update.pub`. While that is empty, the app can't look for updates.
3. Add the key and its password to the repository's secrets, as `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.

For each release:

1. Raise `version` in `Cargo.toml`, and commit that.
2. Tag it with what is new: `git tag -a v0.2.0 -m "What is new"`, and push the tag.
3. The **Windows** workflow builds, signs and drafts a release. Apps are told of it when you publish the draft.

An app from before the key was added has to be updated by hand, once.

To try updates out, a debug build takes a list and a public key of your own from `FIRESHARE_UPDATE_LIST` (also `http://127.0.0.1`)
and `FIRESHARE_UPDATE_KEY`.
