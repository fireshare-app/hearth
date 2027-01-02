<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/hearth-logo/hearth-opening.svg">
    <img src="design/hearth-logo/hearth-opening-light.svg" alt="Hearth" width="420">
  </picture>
</h1>

<p align="center">
  <strong>Voice, chat, screen sharing and game clips for your group, on a server of your own.</strong><br />
  Hearth is the desktop app for <a href="https://github.com/fireshare-app/fireshare">Fireshare</a>. Hang out with your friends,
  record your games, and keep every clip in a library that belongs to you.
</p>

<p align="center">
  <a href="#installation"><img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-dd4a68"></a>
  <a href="#linux"><img alt="Linux: early build" src="https://img.shields.io/badge/Linux-early%20build-f98b1c"></a>
  <a href="LICENSE"><img alt="License: GPL-3.0" src="https://img.shields.io/badge/license-GPL--3.0-c0008c"></a>
</p>

<p align="center">
  <a href="https://demo.fireshare.net/join#demo"><img alt="Join our Demo Server" src="https://img.shields.io/badge/Join%20our%20Demo%20Server-dd4a68?style=for-the-badge"></a>
  <a href="https://discord.gg/CwwbPT32Sz"><img alt="Join us on Discord" src="https://img.shields.io/badge/Join%20us%20on%20Discord-5865F2?style=for-the-badge&logo=discord&logoColor=white"></a>
</p>

<p align="center">
  <a href="#features">Features</a>
  &nbsp;&middot;&nbsp;
  <a href="#why-hearth">Why Hearth</a>
  &nbsp;&middot;&nbsp;
  <a href="#installation">Install</a>
  &nbsp;&middot;&nbsp;
  <a href="#privacy-and-security">Privacy</a>
  &nbsp;&middot;&nbsp;
  <a href="#development">Development</a>
  &nbsp;&middot;&nbsp;
  <a href="https://github.com/fireshare-app/hearth/issues">Report a Bug</a>
</p>

<p align="center">
  <img src=".github/images/hero.webp" alt="Hearth with six friends in a voice room. One of them is sharing a racing game, and the room's chat is open beside it" width="100%">
</p>

> [!NOTE]
> Hearth is in beta. Expect rough edges, and [tell us](https://github.com/fireshare-app/hearth/issues) what goes wrong.

## About

Most gaming groups use one app to talk, another to record, and a third to host the clips. Hearth does all three, and connects to a server of your own.

That server is [Fireshare](https://github.com/fireshare-app/fireshare), a library for game clips, videos and photos. You can host it yourself, or have it hosted for you on [Fireshare Cloud](https://fireshare.net/cloud). Hearth opens the library in an app of its own and adds text rooms, voice rooms and screen sharing around it. Everyone gets a profile there, with the clips and images they add to the library, sorted by game. Record a game, cut the best thirty seconds, and post them in the chat without leaving the app.

There is no central Hearth account, and the app is free. Your friends join with an invite link, and one app can connect to several servers.

## Features

### Voice and screen sharing

- Voice rooms with push to talk that works while a game has focus
- Noise removal, echo cancelling and automatic volume, plus a volume slider for each person
- Share one app or a whole screen, up to 4K at 60 fps where the server's owner allows it
- Share an app with only its own sound, or your PC's sound without your friends' voices in it
- Hardware encoding on NVIDIA, AMD and Intel graphics, with the processor as a fallback
- Shared screens that can go [straight from PC to PC](#how-it-works), so they don't use up the server's upload
- Watch in the app, in full screen or in a window of its own

<p align="center">
  <img src=".github/images/voice.webp" alt="A voice room with six people. Two of them are talking and one is live" width="100%">
</p>

### Text rooms

- Replies, reactions, pinned messages and editing
- Bold, italic, strikethrough, quotes and code, written as in Markdown or picked for the words you select
- @ mentions, with a notification when someone mentions you
- Mute a server, or choose what it notifies you about, with a right-click on its icon
- Link previews, with videos from YouTube, Vimeo and others playing right in the chat
- Drop in a clip or image from your PC, or pick one from the library, and it plays right in the chat
- Files sent to a room stay out of the website's library, unless you choose otherwise
- Moderation with timeouts, bans and blocked words, shared with the rest of Fireshare

<p align="center">
  <img src=".github/images/chat.webp" alt="A text room with a clip in a message, reactions under it and the list of people beside it" width="100%">
</p>

### Private messages

- End-to-end encrypted messages and files that only you and the person you're writing to can read
- Files of any kind, up to 100 MB by default. Pictures and videos show in the conversation
- The server holds each message and file in encrypted form until the other person's app has it, then deletes it
- Works when you aren't online at the same time, and doesn't show either of you the other's IP address
- One inbox for all your servers, with the history kept on your own PC

### Game capture

*Windows only.*

- Starts recording when a game starts, or records the full screen when you ask
- Instant replay: press a key to save the last 15 seconds to 5 minutes
- Mark moments while you play, and find them again in the editor
- H.264, HEVC and AV1, with optional HDR recording
- Uploads clips to your server by itself, sorted by game
- Deletes the oldest recordings when space runs out, but never your clips or anything you chose to keep
- Records the game's window from outside and puts no code into the game

<p align="center">
  <img src=".github/images/capture.webp" alt="The game capture page while a game is being recorded, with buttons to stop, clip the last minute and mark a moment" width="100%">
</p>

### Clip editor

- Cut a clip from a recording, and change its speed, brightness, contrast and color
- Reframe it as 16:9, square or vertical
- Add text, and set the volume of each sound track
- The recording stays as it was: every clip is a new file

<p align="center">
  <img src=".github/images/editor.webp" alt="The clip editor, with a recording's filmstrip and waveform, and a clip cut from it" width="100%">
</p>

### Your library

- Browse, search and sort the videos and images on your server by game
- Edit titles, descriptions, games, tags and privacy
- Uploads that pick up where they stopped after a dropped connection
- A profile for each person, with their videos, images and games, a banner, a bio and an animated picture

<p align="center">
  <img src=".github/images/library.webp" alt="The Videos page: a grid of clips from several games" width="100%">
</p>

## Why Hearth

**It's yours.** Messages, clips and accounts live on your own server. There are no ads, and when you host it yourself, no company sets the rules or can close your community.

**Everything you share has a home.** In most chat apps a clip scrolls away and is hard to find again. Hearth is backed by [Fireshare](https://github.com/fireshare-app/fireshare), a full media library, so your clips are stored, sorted and easy to share again:

- **Your own profile.** Your videos and images are gathered on one page, with your games, your view counts, a picture and a banner.
- **Catalogued for you.** Clips you record are uploaded and filed under their game. Add tags and descriptions, and find any of them again by title, game or tag.
- **Post it anywhere.** Pick a clip from the library and it plays right in the chat. Outside Hearth, every file has its own link that opens in any browser.
- **You decide who sees it.** Make a clip public or private. What you add to a chat is public on the server, unless you make it private or it already was.

**Your data isn't shared with businesses.** Discord's [privacy policy](https://discord.com/privacy) allows it to pass information to vendors, advertising platforms and measurement partners, and other hosted apps have terms of their own. When you host Hearth's server yourself, there is no company in the middle to share anything. Hearth has no ads, no analytics and no telemetry, and there is nowhere for it to phone home to.

**Private means private.** Private messages are end-to-end encrypted, so even the person who runs the server can't read them. The server only passes them on, and keeps no copy once they've arrived. Discord [encrypts its calls this way](https://discord.com/blog/every-voice-and-video-call-on-discord-is-now-end-to-end-encrypted), but not its text messages.

**Sharp screen sharing, without a subscription for everyone.** On a server you host, you decide how sharp shared screens may be, up to 4K at 60 fps. The limits are your hardware and your connection. On Fireshare Cloud, the plan sets the limit.

**Hosting it is simple.** On Fireshare Cloud, Hearth is already on. On your own machine, voice is part of Fireshare's Docker container. Turning it on takes one setting and two open ports, with no other services to set up.

### How it compares

| | Hearth | Discord | TeamSpeak 6 | Element (Matrix) |
| --- | --- | --- | --- | --- |
| **Runs on your own server** | Yes | No | Yes | Yes |
| **Open source** | App and server | No | No | App and server |
| **Price** | Free to self-host, or hosted on Fireshare Cloud with a free plan and paid ones | Free, with paid upgrades | Free for up to 32 people while its server is in beta | Free to self-host |
| **Screen sharing** | Up to 4K at 60 fps, set by the owner or the Cloud plan | 720p at 30 fps, more with Nitro | Yes | Yes |
| **Records your games** | Yes, with instant replay and an editor | Clips, with Nitro | No | No |
| **Media library for your clips** | Yes | No | No | No |
| **Chat in a browser or on a phone** | Not yet | Yes | Phone | Yes |

<sub>As of December 2026. Something out of date? <a href="https://github.com/fireshare-app/hearth/issues">Tell us</a>.</sub>

### When something else fits better

Hearth is made for groups of friends. Pick another app if you need:

- **Large or public communities.** A voice room holds up to 25 people, and there is no server directory.
- **Voice and chat on a phone or in a browser.** The library works in any browser, but rooms need the app.
- **End-to-end encryption for everything.** In Hearth it's for private messages only. Whoever runs the server can read what's written in rooms, and voice that goes through the server isn't end-to-end encrypted either. Discord has it for calls, and Element for both messages and calls.

## Installation

Getting started takes three steps: get a Fireshare server, install the app, and invite your friends. If a friend already runs a server, ask them for an invite link and go straight to [step 2](#2-install-the-app).

### 1. Get a server

#### The quick way: Fireshare Cloud

<p align="center">
  <a href="https://fireshare.net/cloud">
    <img src=".github/images/fireshare-cloud-button.png" alt="Fireshare Cloud: all of Fireshare, none of the server" width="320">
  </a>
</p>

[Fireshare Cloud](https://fireshare.net/cloud) is Fireshare, hosted for you. Sign up, pick a name, and your library is live at an address of its own, with Hearth already on. There is no Docker to install, no router to set up and no updates to run, and HTTPS is taken care of. Subscriptions also pay for the development of Fireshare and Hearth.

**[See the plans](https://fireshare.net/cloud#plans)** or **[create your server](https://manage.fireshare.net/sign-up)**.

Every plan has Hearth. The plan sets the limits:

| Plan | People in a voice room | Screens shared at once | Sharpest shared screen |
| --- | --- | --- | --- |
| Free | 5 | 1 | 720p at 30 fps |
| Spark | 10 | 2 | 1080p at 30 fps |
| Blaze | 15 | 4 | 1440p at 60 fps |
| Inferno | 20 | 8 | 4K at 60 fps |

The free plan is for trying Hearth out. A free server can go to sleep, even during a call, until someone opens its address in a browser, and messages in rooms are deleted after 90 days.

#### Host it yourself

You need a computer that stays on, with [Docker](https://docs.docker.com/get-started/get-docker/) installed. Save this as `docker-compose.yml` in an empty folder, and change the username and password:

```yaml
services:
  fireshare:
    container_name: fireshare
    image: shaneisrael/fireshare:latest-lite
    restart: unless-stopped
    ports:
      - "8080:80"
      - "7882:7882/udp"   # voice and shared screens
      - "7881:7881"       # the same, for networks that block UDP
    volumes:
      - ./data:/data
      - ./processed:/processed
      - ./videos:/videos
      - ./images:/images
    environment:
      - ADMIN_USERNAME=your-admin-username
      - ADMIN_PASSWORD=your-admin-password
      - ENABLE_HEARTH=true
```

Then start it from that folder:

```sh
docker compose up -d
```

Fireshare is now running at `http://localhost:8080`, and anyone on your own network can reach it at that computer's address, such as `http://192.168.1.20:8080`.

**To let friends in from outside your network:**

1. Put Fireshare behind HTTPS with a reverse proxy, such as [Caddy](https://caddyserver.com). Hearth refuses to sign in over the internet without it. The proxy has to allow WebSockets, or rooms won't connect: in Nginx Proxy Manager, turn on **Websockets Support** for the proxy host.
2. Set `DOMAIN` to your address, such as `DOMAIN=clips.example.com`, so shared links work.
3. Forward ports `7882` (UDP) and `7881` (TCP) in your router to the computer running Fireshare.

**Already running Fireshare?** Add the two ports and `ENABLE_HEARTH=true` to your compose file, and run `docker compose up -d` again. Existing accounts also need a level under **Hearth**, such as **Member**, in **Settings → Users** on the website.

[Fireshare's Hearth guide](https://github.com/fireshare-app/fireshare/blob/main/docs/Hearth.md) covers limits, permissions, proxies and what to do when voice doesn't connect. [Fireshare's README](https://github.com/fireshare-app/fireshare#installation) covers everything else about the server.

### 2. Install the app

#### Windows

Requires 64-bit Windows 10 version 2004 or later.

1. Download the installer from the [latest release](https://github.com/fireshare-app/hearth/releases/latest).
2. Run it. It isn't code-signed yet, so Windows may warn that the publisher is unknown. Choose **More info**, then **Run anyway**.

#### Linux

An early build for 64-bit Intel and AMD PCs opens Hearth in a window of a Chromium-based browser you already have. Download the `.tar.gz` from the [latest release](https://github.com/fireshare-app/hearth/releases/latest), unpack it, and run `./install.sh` in the `hearth` folder.

It has the library, chat, voice and screen sharing. Sound with a shared screen, game capture, notifications, and push to talk outside the window aren't there yet. See the [Linux notes](linux/README.txt).

#### Mac

An early build for macOS 14 or later, on Apple's processors and Intel's.

1. Download `Hearth-macOS.dmg` from the [latest release](https://github.com/fireshare-app/hearth/releases/latest), open it, and drag Hearth to **Applications**.
2. Open it. It isn't notarized by Apple yet, so macOS stops it the first time. Open **System Settings**, **Privacy & Security**, scroll down, and choose **Open Anyway**.

It has the library, chat, voice and watching shared screens. Sharing your own screen, game capture, push to talk, notifications and updating itself aren't there yet, so download new versions here.

### 3. Connect, and invite your friends

1. Open Hearth, type your server's address, and sign in with the username and password you chose.
2. Add your first rooms with the **+** beside **Rooms** and **Voice**.
3. Make a link under **Invite people** and send it to your friends. They open it, pick a username and password, and they're in.

On your server's website you can also let people create an account without an invite, right away or after you approve it: **Settings → Access → New accounts**. They type your server's address into Hearth and choose **New account**.

## How it works

```
 Hearth, on your PC                             Fireshare, on your server
┌─────────────────────────────┐                ┌─────────────────────────────┐
│ Library, chat, voice        │ ──── HTTPS ──► │ Library, accounts, messages │
│ Screen sharing              │ ◄──── UDP ───► │ Voice server (LiveKit)      │
│ Game capture and editor     │                └─────────────────────────────┘
└──────────────┬──────────────┘
               └──────── shared screens, straight to a friend's PC
```

Library, accounts and messages always go through your server. Its owner chooses the route for the rest:

| Route | What happens | IP addresses | Default for |
| --- | --- | --- | --- |
| `server` | Everything passes through the server | Hidden from other members | Voice |
| `prefer-direct` | Straight from PC to PC where that works, and through the server where it doesn't. Only those others need its voice ports | Visible to the people you connect to | Shared screens |
| `direct` | Only from PC to PC, so no voice ports are needed | Visible to the people you connect to | |

**The `server` route protects everyone's IP address.** People only ever connect to the server, so members never see each other's address. Voice works this way by default. To protect shared screens too, set this on a server you host:

```yaml
environment:
  - HEARTH_SHARE_ROUTE=server
```

A direct connection spares the server's upload and uses the sharer's instead, but the people it connects can see each other's IP address. The app tells them so in the room and before they share.

**On Fireshare Cloud the routes are set for you.** Shared screens are always `direct`. Voice is `server` on paid plans and `direct` on the free one.

## Privacy and security

- **Nothing phones home.** There is no telemetry, no analytics and no central Hearth service that could collect your data. Your messages, clips and account are only on the servers you join and your own PC.
- **Few outside connections, and none carry your messages, clips or account.** The app gets updates and its capture components from GitHub. For direct connections it asks a STUN server, Cloudflare's unless the server's owner picks another, for your public address. As with any connection, those services see your IP address. A link that someone posts gets a preview from the site it leads to, so that site sees it too. You can turn that off under **App settings**, **Link previews**.
- **Encrypted connections.** The app requires HTTPS for every server outside your own network. Voice and shared screens are always encrypted on the way.
- **IP addresses stay private through the server.** With voice and shared screens on the [`server` route](#how-it-works), other members can't see your IP address through them. Only the server's owner can. Link previews are the exception: someone who runs a website and posts a link to it can see which addresses asked for its preview.
- **Private messages are for two people.** They are encrypted on your PC and decrypted on the other person's, and the server never has the key. Its owner can still see who writes to whom and when, and about how large a file is, but not what is in it or what it's called. The history stays on your PC, encrypted, files included, so it can't be recovered if you lose it. Nobody checks the files for you: open only what you expect from people you trust.
- **The owner can read room messages.** They are stored on the server without end-to-end encryption, so join servers run by people you trust. On Fireshare Cloud, our staff could read them too, but only in the cases in the [Privacy Policy](https://fireshare.net/privacy#staff-access).
- **Servers are treated as untrusted.** A server can't start a share, open your microphone or see your sign-in for another server.
- **Administrator rights only if you want them.** Hearth runs without. On Windows, you can turn on a small helper that hears your hotkeys in games that run as administrator. It looks only at the hotkeys you chose, refuses plain letters and numbers, and has no connection to the internet. You can turn it off in the same place, and uninstalling Hearth removes it.
- **Checked downloads.** Every OBS and FFmpeg file is checked against a hash built into the app, and updates must be signed with the project's key.

Please report vulnerabilities privately through [GitHub's vulnerability reporting](https://github.com/fireshare-app/hearth/security/advisories/new), not in public issues.

## Development

Hearth has a Rust core and a React interface, in a [Tauri](https://tauri.app) window. To build the Windows installer, install [Rust](https://rustup.rs) with Visual Studio's C++ tools, and [Node.js](https://nodejs.org) 24, then run:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

[BUILDING.md](BUILDING.md) covers the rest: the Linux package, running, testing and releasing it, and [what to test first](BUILDING.md#what-to-test-first).

| Folder | What it is |
| --- | --- |
| `crates/core` | Everything the app does without a window: servers, sign-in, media, uploads, rooms, game capture |
| `crates/relay` | Sends a shared screen straight to the apps of those who watch |
| `crates/share` | `hearth-share.exe`, a small program that shares a screen, or records, with OBS's engine |
| `crates/keys` | `hearth-keys.exe`, the optional helper that hears hotkeys in games that run as administrator |
| `src-tauri` | The window, the tray, hotkeys, and the short list of commands the interface may use |
| `ui/src` | The interface, in React |
| `ui/voice` | The voice frame: LiveKit's client and the direct connections, kept apart from the interface |
| `linux` | What goes into the Linux package |
| `tools` | Scripts for releases, and for the list of OBS files the app downloads |

Contributions are welcome. Please open an [issue](https://github.com/fireshare-app/hearth/issues) and agree on the scope before you start on a feature.

## Support

Hearth and Fireshare are free, and funded by the people who use them. You can help through [GitHub Sponsors](https://github.com/sponsors/ShaneIsrael), with a [Fireshare Cloud](https://fireshare.net/cloud) subscription, or by starring the repository so more people find it.

## License

Hearth is licensed under the [GNU General Public License v3.0](LICENSE).

It builds on other open-source work: [OBS Studio](https://obsproject.com) (GPL-2.0 or later) for sharing and recording, [FFmpeg](https://ffmpeg.org) (GPL-3.0) for making clips, [LiveKit](https://livekit.io)'s client (Apache-2.0) for voice, and the Inter typeface (OFL-1.1). OBS and FFmpeg aren't in the installer. The app downloads the parts it needs from their own releases, the first time you share a screen or set up game capture.
