# Hearth

A Windows app for [Fireshare](https://github.com/fireshare-app/fireshare) servers. Browse and upload clips and images,
and, on servers that turn rooms on, chat, talk and share your screen. Everything goes through the server you
connect to, except that shared screens, and voice where its owner chooses so, can go straight from PC to PC.
There is no central account.

**Status:** built, not yet tried on Windows. See [what to test](BUILDING.md#what-to-test-first).

## What it needs

- Windows 10 version 2004 or later, 64-bit
- A Fireshare server that supports the app. Its owner sets `ENABLE_HEARTH=true` for chat and voice, and forwards
  UDP port 7882. Fireshare's `docs/Hearth.md` explains it.

## What's where

| Folder | What it is |
| --- | --- |
| `crates/core` | Everything the app does without a window: servers, sign-in, media, uploads, rooms |
| `crates/relay` | Sends a shared screen straight to the apps of those who watch |
| `crates/share` | `hearth-share.exe`, a small program that shares a screen, or records, with OBS's engine |
| `src-tauri` | The window, the tray, push to talk, and the short list of commands the interface may use |
| `ui/src` | The interface, in React |
| `ui/voice` | The voice frame: LiveKit's client and the direct connections, kept apart from the interface |
| `tools` | Makes the list of OBS files the app downloads |

[BUILDING.md](BUILDING.md) has how to build, test and release it. [BUILD-PLAN.md](BUILD-PLAN.md) has the design, and why.
[CAPTURE-PLAN.md](CAPTURE-PLAN.md) has the same for recording games.

## Licence

GPL-3.0. The first time someone shares a screen, the app downloads parts of [OBS Studio](https://obsproject.com)
(GPL-2.0 or later) from OBS's own releases. Setting up game capture adds [FFmpeg](https://ffmpeg.org) (GPL-3.0), which makes the clips. Voice uses [LiveKit](https://livekit.io)'s client (Apache-2.0), and the
interface uses the Inter typeface (OFL-1.1).
