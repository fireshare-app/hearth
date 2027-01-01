# Building Hearth

## The installer for Windows

On Windows, install:

- [Rust](https://rustup.rs), which also asks for Visual Studio's "Desktop development with C++"
- [Node.js](https://nodejs.org) 24

Then, in PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

It prints where the installer is, and its SHA-256. The first build takes a while.

The **Build** workflow does the same for Windows, Linux and Mac on every push to `main` and for every pull request, and
keeps all three as downloads on the run's page. Then nothing has to be installed.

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
7. **Push to talk** while a game has focus. In a game that runs as administrator it needs the key helper, and a key nobody types with.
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

## Hearth for Linux

WebKitGTK, which Tauri uses on Linux, comes without WebRTC, so the interface opens in a window of a Chrome-like browser
instead, with the app's core behind it: `crates/core/examples/bridge.rs`, started by `linux/hearth`. Screens are shared
by the browser (`ui/src/pageShare.ts`) and not by OBS. The Tauri app doesn't have to compile on Linux.

It takes [Rust](https://rustup.rs), [Node.js](https://nodejs.org) 24 and [Zig](https://ziglang.org) 0.17, which compiles
the C in it. On Linux, or in Git Bash on Windows:

```sh
bash build-linux.sh
sh tools/try-linux.sh target/linux/Hearth_*_x64-linux.tar.gz
```

The first makes one package for all distributions, on x86-64. The second installs it in an empty home, tries it
with a stand-in for the browser, and removes it.

## Hearth for Mac

It is the Tauri app, as on Windows, in one image for Apple's own processors and Intel's. On a Mac with
[Rust](https://rustup.rs), [Node.js](https://nodejs.org) 24 and Xcode's command line tools:

```sh
bash build-mac.sh
bash tools/try-mac.sh target/universal-apple-darwin/release/bundle/dmg/Hearth_*_universal.dmg
```

The second looks at what is in the image, and whether the app starts and keeps running. What differs from Windows is in
`src-tauri/tauri.macos.conf.json`, and in the interface where it says `MAC`.

- **What isn't there:** sharing a screen, game capture, push to talk, being shown as away, notifications, and updating itself.
  The parts of OBS that the app downloads are for Windows, and the rest asks Windows itself.
- **It isn't notarized.** The image has no Apple Developer ID, so macOS stops it the first time. With one, put the certificate and
  account in the variables [Tauri reads](https://v2.tauri.app/distribute/sign/macos/), which take the place of `signingIdentity`.
- **Try first:** voice, with the microphone. It runs in WebKit there, and not in Chromium as everywhere else.

## Tests

```sh
cargo test --workspace
npm --prefix ui run check
npm --prefix ui test
```

`crates/core/tests/hostile.rs` plays a server that attacks the app. `crates/core/tests/server.rs` runs against a real
server when `FIRESHARE_TEST_SERVER`, `FIRESHARE_TEST_LOGIN` and `FIRESHARE_TEST_VIDEO` are set.

## A newer OBS

`crates/core/src/obs-33.0.3.json` lists each file the app takes from OBS's release, with its size and SHA-256.
`tools/obs_manifest.py` makes that list. Screen sharing has to be tested again after changing it, because the app
uses OBS's functions directly. The same goes for recording. `ffmpeg-9.1.json` is such a list too, of the two files taken from FFmpeg's release.

## The key helper

`crates/keys` is a program of its own that runs as administrator for those who turn it on under **Hotkeys**. Turning it on
copies it to `C:\Program Files\Hearth` and adds a task under `Hearth` in Windows' Task Scheduler, which starts it without asking
each time. Updates of the app leave it as it is. Raise `VERSION` in `crates/keys/src/lib.rs` when what it and the app say to each
other changes, or when it has to be replaced for another reason: people are then asked to update it, and Windows asks them again.

Made-up key presses don't reach a program that runs as administrator, so it takes a real keyboard to try it: put such a
program in front, like Task Manager, and press a hotkey without Ctrl or Alt.

## Releases

The app looks for a newer version when it opens, and every six hours after. It reads `latest.json` from this
repository's newest release (`crates/core/src/update.rs`), and only installs what was signed with the owner's key.
Unless someone turned off **Update automatically**, it downloads that version by itself and installs it the next time it
opens, so a release reaches most people without them being asked.

The Updates page also shows what each past version brought, from the notes of its release on GitHub, up to the table of
files. Write those as plain lines: `- ` begins a point, and a line right above the points, such as `New`, is their heading.
Changing the notes of an old release changes what the app shows.

Fireshare's website links to `releases/latest/download/Hearth-Windows-x64.exe` and `Hearth-Linux-x64.tar.gz`, which GitHub
sends on to the newest release. Those names, and `Hearth-macOS.dmg`, have to stay as they are. All of it needs **this
repository to be public**.

### Working with other versions of Fireshare

People update Hearth and their servers at different times, so the two say what they're good for (`agree` in
`crates/core/src/api.rs`, `API_VERSION` and `API_OLDEST` in Fireshare's `api/desktop.py`):

- **Something new on the server** gets a name in its `features`, and the app leaves out what isn't there. No number changes.
  Add it to `NEWER` in `ui/src/Settings.tsx` too, so administrators hear that updating Fireshare would bring it.
- **Something the app relies on that changes or goes** raises `API_VERSION`, and `API` here. Raise `API_OLDEST`, or `OLDEST`
  here, only once older ones can't be made to work: from then on people are told to update, and can't use that server until they do.

Release the server first, and give people time to update before raising either of the oldest.

Until 1.0.0, versions are betas: `0.0.1-beta`, then `0.0.1-beta.2` or `0.0.2-beta`. An app takes the highest one, and `0.0.1`
comes after every `0.0.1-beta`. **Don't tick "Set as a pre-release" on GitHub**, also not for a beta: GitHub leaves those out of
its latest release, so neither apps nor the website would find it.

For each release:

1. Raise `version` in `Cargo.toml` and `ui/package.json`, run `cargo check` so `Cargo.lock` has it too, and get both on `main`.
2. Tag that with what is new, which the app and the release show: `git tag -a v0.0.1-beta -m "What is new"`, and push the tag.
3. The **Build** workflow checks the tag, builds and tries all three versions, signs them and drafts a release.
4. Try the draft's files, and publish it as the latest release, not as a pre-release. From then on apps and the website offer it.

An app from before the key was added has to be updated by hand, once.

To try updates out, a debug build takes a list and a public key of your own from `FIRESHARE_UPDATE_LIST` (also `http://127.0.0.1`)
and `FIRESHARE_UPDATE_KEY`.
