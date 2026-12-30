# Hearth: build plan for v1

Written 2026-12-28, and updated the same day once version 1 was written. Paths starting with `fireshare:` are in the
[fireshare](https://github.com/fireshare-app/fireshare) repository; everything else is in this one.

**Mocks:** <https://claude.ai/artifact/EPJfN1UHgTeuzJf5gjpa3S> (15 screens; press Play to click through them)

## Where it stands

**Written, and working on a Mac:** the server's part, the app's core, its interface, voice, and sharing through OBS.
**Not tried yet:** anything on Windows. [BUILDING.md](BUILDING.md#what-to-test-first) lists what to try first.

The server's part is on the branch `feat/desktop-app` of the Fireshare repository, not merged.

### What turned out differently

| The plan said | What was built | Why |
| --- | --- | --- |
| Voice in Rust | LiveKit's JavaScript client in a frame of its own | It brings echo cancelling, device changes and a volume for each person, which the Rust client doesn't |
| Control OBS with `libobs-rs` | Our own thin layer over the 50 or so OBS functions we use | Fewer moving parts, and no wait for its WHIP support |
| Fetch OBS from our own release | Fetch 56 files (22 MB) out of OBS's own release, each checked by hash | Nothing for us to host, and no copy of ours to trust |
| OBS's code for getting into games | Left out entirely | Nothing for anti-cheat programs to object to |
| Fireshare's interface as a submodule | An interface of the app's own, to the same design | Sharing it needed changes all through the web client |
| Webhooks and signed calls between services | The rooms service looks at LiveKit and the database once a second | No way in to forge a notice on, and none to miss |
| Contributor preset gains rooms | Presets unchanged | Existing accounts shouldn't gain anything by an update |
| The app lowers a share's bitrate on a poor connection | Not done | It needs a real connection to tune against |
| Signed updates from the first build | Built, and off until there is a key | The key has to be the owner's. See [BUILDING.md](BUILDING.md#releases) |
| Nothing | Voice rooms have a chat | The mocks showed one |

### Found on the way, and fixed

- **nginx's sign-in cache** would have treated two devices as one, because its key left out the token.
- **Tauri on Windows gives every frame the way to its commands**, and counts frames at the app's own addresses as the app. The
  voice frame's address is one Tauri takes for a stranger's. The frame also checks this at each start, and turns voice off if it fails.
- **Newer Chromium keeps embedded pages off home networks**, which would have stopped voice on any server at home. The app turns
  that off for itself: it never opens a website.
- **OBS looks for updates when it starts.** Ours can't.

## What we're building

A Windows app that connects to one or more Fireshare servers. People browse and upload clips in it, and
the server gains text rooms, voice rooms and screen sharing. Everything goes through the owner's own server.
There is no central Fireshare account and no Fireshare-run relay.

**In v1**

- Connect by invite link or server address, with several servers side by side
- Browse videos, images and profiles; edit titles, descriptions, games, tags and privacy
- Upload videos and images, resuming after a dropped connection
- Text rooms, with clips and images posted from the library
- Voice rooms, with push to talk
- Screen and app sharing, with sound (see [Screen sharing](#screen-sharing))

**Not in v1:** Linux, rooms in the browser, voice on Fireshare Cloud, direct messages, private rooms, message
search, reactions, webcams, end-to-end encryption, the video editor (the app opens it in the browser).

**Size it's designed for:** friend groups. Up to 50 people online and 10 in a voice room.

## Decisions

| Decision | Choice | Why |
| --- | --- | --- |
| Name | Hearth, since 2026-12-29. It was Fireshare until then | You chose it. This repository is `fireshare-desktop`, and the settings, sign-ins and `fireshare://` links keep the first name, so nobody loses them |
| Interface | Tauri 2: Rust core, React interface in WebView2 | You chose it. Reuses the web client's theme, cards and player |
| New people | An invite creates an account on the spot | You chose it. Needs the limits in [Invites](#invites-and-instant-accounts) |
| Who can invite | Admins, plus anyone an admin gives `invite_people` | You chose it. No preset includes it |
| Fireshare Cloud | Self-hosted first, Cloud voice later | You chose it. Cloud's ingress has no UDP today |
| Where rooms live | Desktop app only | You chose it. The API stays usable by a future web client |
| Screen sharing | Required in v1 | You chose it |
| Capture and encoding | OBS, built into the app as [Segra](https://github.com/Segergren/Segra) does | Your idea. It already does the hardest part, on every graphics card. See [Screen sharing](#screen-sharing) |
| Code signing | None for now | You chose it. See [what that means](#release-security) for updates |
| Voice server | LiveKit, bundled in the container | See below |
| Chat service | A new Python process beside the live service | Same database, models and moderation rules; keeps working with live streaming off |
| Off or on by default | Off. `ENABLE_HEARTH=true` starts it | Voice needs a port published in the same compose file, so it's one edit |
| Licence of the app | GPL-3.0 | It reuses Fireshare's GPL client code, which has outside contributors |

**Why LiveKit.** Voice for more than a few people needs a media server that receives each person's audio once and
forwards it. LiveKit is a single Go binary (about a 21 MB download, Apache-2.0) with a Rust client, and it handles rooms,
speaker detection, reconnecting and bandwidth. It runs beside Flask as MediaMTX already does.

MediaMTX can also carry WebRTC, which would avoid a second binary. But every person would need a separate
connection to every other person, and we'd write rooms, reconnecting and removal ourselves. Writing our own
server in Rust is further still from shipping.

## How it fits together

```
 Windows app                                      Fireshare container
┌───────────────────────────────┐               ┌──────────────────────────────────────────┐
│ Interface (WebView2, React)   │               │ nginx :80                                │
│   no tokens, no direct network│               │  ├ /api/, /_content/ ─► Flask (exists)   │
│          ▲ checked commands   │   HTTPS/WSS   │  ├ /_hearth/ ─► its service :5006 (new)  │
│ Rust core                     │ ────────────► │  └ /_voice/ ─► LiveKit :7880 (new)       │
│  ├ sign-in, tokens, API proxy │               │                                          │
│  ├ uploads                    │  UDP 7882     │ LiveKit media                            │
│  ├ room events                │ ◄───────────► │  UDP :7882, TCP :7881 fallback           │
│  └ OBS helper to share        │  (encrypted)  │ SQLite: rooms, messages, invites, tokens │
└───────────────────────────────┘               └──────────────────────────────────────────┘
```

### In the app

- **`crates/core`**: servers, sign-in, the API client, the upload queue, the rooms connection
- **`crates/share`**: a small separate program that runs OBS to capture, encode and send a share
- **`src-tauri`**: the window, tray, deep links, push to talk, and the short list of commands the interface may call
- **`ui`**: the interface, in React, and the voice frame, which is a page of its own

**Media goes through Rust.** A `<video>` tag can't send a sign-in header, so the app registers its own address
scheme. The interface asks for `fsmedia://<server>/_content/video/...`, and Rust fetches it with the token, passing
range requests through so seeking works.

**Voice runs in a frame, apart from the interface.** It holds only a pass into one room, valid for 2 minutes, and can't reach the
app's commands or tokens. Push to talk is in Rust, so it works while a game has focus.

### On the server

- **Rooms service**: `fireshare rooms-service`, one asyncio process modelled on `fireshare:app/server/fireshare/live_service.py`.
  It holds the live connections, saves messages, and sees who is online and in voice by asking LiveKit once a second.
- **LiveKit**: started by `entrypoint.sh`, its version pinned and checksum verified in both Dockerfiles, as MediaMTX is.
- **Flask**: sign-in, invites, room settings, message history and voice tokens.

New tables:

| Table | Holds |
| --- | --- |
| `app_session` | One signed-in device: user, name, sha256 of its token, created, last used, last address, expires |
| `server_invite` | sha256 of the code, who made it, permissions, uses, limit, expiry, revoked |
| `room` | Text or voice, name, topic, order, people limit |
| `room_message` | Room, author, text, reply to, attached video or image id, edited, deleted |
| `room_read` | The last message each person has read in each room |

New permissions, added to `permissions.py` and granted per account like the rest: `use_rooms`, `share_screen`,
`invite_people`, `manage_rooms`. Moderating reuses `moderate_live_chat`, and existing timeouts, bans and blocked words
apply in rooms too. Presets are unchanged, and existing accounts gain nothing until an admin grants it.

## Connecting to a friend's server

This has to be the easiest part. For someone new:

1. A friend sends `https://clips.example.com/join#<code>`.
2. The page offers **Get the app** and **Open in Fireshare**.
3. **Open** starts the app at a confirmation screen that names the server.
4. They pick a username and password, and they're in.

If the app wasn't installed yet, they press Open again after installing, or paste the link into the first screen.
Someone with an account can type just the server's address and sign in.

The app finds out what a server offers from `GET /api/app/info`: name, icon, app API version, and whether text and voice
are on. A server without rooms still works for the library. One too old to have the endpoint gets a plain "update your
server" message.

### Setting up voice

The owner adds this to their compose file and restarts:

```yaml
    ports:
      - "7882:7882/udp"   # voice and screen sharing
      - "7881:7881"       # fallback when UDP is blocked
    environment:
      - ENABLE_HEARTH=true
```

Then they forward both ports on the router. The Rooms settings page has a **connection check** that says exactly what's
wrong and what to paste, because this is where most setups will fail. A server can't test its own reachability, so the
check runs from an admin's app and states which network it tested from. A test from home proves little about outside.

**Limits to document plainly:**

- Voice and screen sharing aren't expected to work through a tunnel such as Cloudflare Tunnel. This is a docs note only; we
  don't build around it.
- In a Docker bridge network LiveKit can't see the machine's address. It looks up the public one, and `HEARTH_PUBLIC_IP`
  overrides it. People on the same LAN need `ROOMS_LAN_IP` or a router that supports hairpin NAT.

### Upload bandwidth

The server sends one copy to each person, so this is usually the real limit at home:

| Situation | Server upload |
| --- | --- |
| 5 people in voice, all talking | about 1 Mbps |
| 10 people in voice, all talking | about 4.5 Mbps |
| 1080p60 share at 8 Mbps, 3 watching | about 24 Mbps |

These are estimates at 50 kbps per voice, not measurements. The share dialog shows the cost before anyone starts, owners
set a maximum quality, and a person who hasn't pressed **Watch** receives no video.

## Screen sharing

**OBS does the capturing, encoding and sending.** Its engine, `libobs`, can run inside another app without OBS's own window.
Segra records games this way on Windows. We'd do the same, but send the video to a room instead of a file.

```
Game window ─► OBS engine ─► graphics card encodes ─► WHIP ─► LiveKit ─► friends in the room
  and its sound   (helper program)                   (encrypted)  (their server)
```

This works because both ends already speak WHIP, a standard way to send live video over WebRTC. OBS can stream to it, and
LiveKit's server accepts it at `/whip/v1` with no extra service. Tried on a Mac: OBS 33.0.3 to LiveKit 1.14.1 to a viewer, 720p at 30 and 60 frames a second.

| Part | What OBS gives us |
| --- | --- |
| Picture | One window, or a whole screen with everything on it, on the monitor you choose |
| Sound | One app's own sound |
| Encoding | NVIDIA, AMD and Intel hardware, and processor encoding when there's none |
| Sending | H.264 and Opus over encrypted WebRTC, resending lost packets |

The older plan had us write all four, and relied on a LiveKit feature still marked as a developer preview. Neither is needed now.

### How it fits the app

- **Controlled from Rust directly**, through the OBS functions we need and no others.
- **In its own small program, `hearth-share.exe`.** If OBS or a graphics driver crashes, voice and chat carry on. It also keeps OBS's
  WebRTC code apart from LiveKit's.
- **Licence:** OBS is GPL version 2 or later, which fits an app under GPL-3.0.
- **Size:** 22 MB, fetched the first time someone shares. The files come straight out of OBS's own release, and each is checked against a
  hash built into the app. An OBS the person already installed isn't used or touched. OBS needs Microsoft's Visual C++ runtime, and the
  app says so when it's missing.
- **Watching** is unchanged: LiveKit's JavaScript client in an isolated frame, joining as a hidden, watch-only participant.

### Going directly

A shared screen can go straight from PC to PC, so the server carries none of it. The server's `HEARTH_SHARE_ROUTE` and
`HEARTH_VOICE_ROUTE` choose between `server`, `prefer-direct` and `direct`.

```
OBS ─► WHIP on 127.0.0.1 ─► relay in the app ─► each person watching (UDP, encrypted)
                                    └─ only while someone needs it ─► WHIP ─► LiveKit
```

- **OBS can't do it alone.** It sends to one address, and never says where it can be reached. `crates/relay` takes its one stream on
  loopback, behind a token made for that share, and passes the packets on without encoding again. WebRTC there is
  [str0m](https://github.com/algesten/str0m)'s.
- **The rooms service introduces the apps.** `signal` messages carry one offer and one answer, only between two people in the same
  voice room and only to the devices they are in it with. STUN finds the public addresses. There is no TURN and no UPnP.
- **Whoever can't connect within 8 seconds watches through the server**, unless only `direct` is allowed. The service tells the sharing
  app (`share_need`) when someone watches there, and it sends LiveKit a copy until 15 seconds after the last one left.
- **At most 4 people get it directly with `prefer-direct`**, as each takes the sharer's upload. With `direct` there is no such limit.
- **The bitrate follows the loss** most of those watching have, down to 800 kbps, and comes back slowly.
- **Voice** is a connection between every two people (`ui/voice/direct.ts`). With only `direct`, LiveKit isn't started, and the
  service keeps who is in a room by what each app says over its connection.
- **The server can't cut a direct connection.** On a kick or a timeout it tells everyone's apps, which close theirs. An app someone
  changed could stay connected to others who did the same, but not to anyone with the real one.

### Choices and limits

- **Window capture is the default, not OBS's game capture.** Game capture is faster but injects code into the game. OBS users report
  anti-cheats such as FACEIT and Easy Anti-Cheat blocking it. Window capture uses Windows' own method. It needs games in windowed or
  borderless mode. The code for game capture isn't even downloaded.
- **Sharing a whole screen shows everything on it**, notifications too. The picker says so, and the app's own "You're sharing" bar is
  kept out of the picture.
- **A share from a screen in HDR** is sent in normal colours. Turning all of an HDR picture into those makes white grey, so it's only
  done while there is something in it that is HDR, as in a recording. A window stays that way once it has shown some, and a screen goes
  back 20 seconds after another program came in front of the one that did. A game in HDR is too bright until its first highlight.
- **Sharing a whole screen could echo.** OBS can capture one app's sound or everything, but not "everything except Hearth", so friends
  would hear themselves. Instead, the app adds each program that's making sound, one by one, and leaves itself out.
- **OBS doesn't adjust to a poor connection over WHIP.** The relay does it when the screen goes directly. Through the server
  only, pick a lower quality.
- **OBS doesn't answer requests for a fresh picture**, so someone joining waits for the next keyframe. We send one every second.
- **Slow viewers:** OBS can send two sizes at once over WHIP, and LiveKit picks one for each viewer. That's extra encoding and upload, so
  it comes after v1.
- **If UDP is blocked**, voice falls back to TCP, but LiveKit skips that fallback for WHIP. OBS may manage it alone, which is still to try.

### If it doesn't work

1. **Keep OBS, change how the video is sent:** through MediaMTX and the existing player, 1 to 3 seconds behind. A self-hosted server's
   port 1935 is **unencrypted** RTMP, so this would need an encrypted way in first.
2. **Drop OBS:** Windows Graphics Capture with a small FFmpeg build for encoding, sent through LiveKit's Rust SDK. This is the older plan,
   and 720p30 processor encoding is the part of it LiveKit fully supports.

---

# Security

Every new endpoint and connection follows these rules. A change that can't meet them doesn't ship.

## What we're defending against

| Who | What they might try |
| --- | --- |
| Someone on the internet | Guess passwords or invites, flood sign-ups, reach LiveKit or internal ports, abuse the open UDP port |
| Someone on the same network | Read or change traffic |
| An invited member | Raise their own permissions, read private clips, spam, take someone else's name, stay after being removed |
| **A hostile server** | Attack the people who connect to it, or steal their sign-in for other servers |
| A website or message | Open the app with a crafted link, or run code through a chat message |
| Someone with a stolen laptop or database copy | Reuse saved tokens |

A hostile server is new for Fireshare. The website only ever talks to itself; the app talks to servers run by strangers,
so **it treats everything a server sends as untrusted**.

**What we don't protect against:** the server's owner. They can read messages and could listen to voice, because media is
decrypted on their server. The docs must say so. Malware already running as the user is also out of scope.

## Rules for every endpoint

1. **Closed unless opened.** A device token works only on routes in an explicit list. A test fails when any route is in
   neither the allowed nor the refused list, so a new route can't be exposed by accident.
2. **The server decides.** Permissions are read from the account on every request, never from the token or the app.
3. **Check the object, not just the permission.** Room, message, clip and invite ids are checked against this person each time.
4. **Every write has a limit**: size, rate and total count.
5. **Same answer for "wrong" and "doesn't exist"** on sign-in and invites.
6. **Secrets are stored as sha256 only** and never logged. They travel in headers or bodies, never in a URL.
7. **Error messages** carry no paths, stack traces or internal addresses.

## Connections

| Connection | Encrypted | Who is let in | Limits |
| --- | --- | --- | --- |
| App → API | HTTPS | Device token in `Authorization` | Per account and address |
| App → `/_hearth/` | WSS | Device token in the upgrade header, checked before accepting | 5 per account, 16 KB a message, dropped if idle |
| App → `/_voice/rtc` | WSS | LiveKit token for one room, valid 2 minutes | One voice room per account |
| OBS helper → `/_voice/whip/v1` | HTTPS | A separate send-only token for one room, valid 2 minutes | One share per account |
| App ↔ media, UDP 7882 and TCP 7881 | DTLS-SRTP, always on in WebRTC | Only after the signalling above | Server-wide bandwidth cap |
| Flask and rooms service → LiveKit, `127.0.0.1:7880` | Not needed on loopback | LiveKit API key | nginx passes `/rtc` and `/whip/v1` only, never the admin API |
| App → OBS's release on GitHub | HTTPS | Each file's hash is built into the app | Only the listed files, at their listed sizes |
| App → its own releases on GitHub | HTTPS | Update signature checked against a key built into the app | Newer versions only |

**Plain HTTP.** Media encryption keys are agreed over the signalling connection, so without HTTPS voice can be intercepted
too. The app requires HTTPS with a valid certificate for any public address. For private network addresses only, it allows
HTTP after a clear warning, remembered per server. There is no "ignore certificate errors" button. If a server was ever
reached over HTTPS, the app never falls back to HTTP.

## Endpoints

"Member" means a valid device token on an enabled account.

| Endpoint | Who | Limits and checks |
| --- | --- | --- |
| `GET /api/app/info` | Anyone | Name, icon, API version and feature flags only. No counts, names or exact server version |
| `POST /api/app/login` | Anyone | `login_ip_required` and the shared throttle. Two-factor is asked for only after a correct password. A separate short-lived, single-use value links the two steps |
| `POST /api/app/logout` | Member | Ends this device's token and live connections |
| `GET`, `DELETE /api/app/sessions` | Member | Own devices only |
| `POST /api/app/invite/look` | Anyone with a code | Code in the body. Returns server name, inviter and expiry. Throttled per address |
| `POST /api/app/invite/accept` | Anyone with a code | See [Invites](#invites-and-instant-accounts) |
| `GET`, `POST`, `DELETE /api/app/invites` | `invite_people` | Others' invites need an admin. At most 20 active per person |
| `GET /api/rooms` | `use_rooms` | |
| `POST`, `PUT`, `DELETE /api/rooms` | `manage_rooms` | At most 100 rooms; names cleaned like profile text |
| `GET /api/rooms/<id>/messages` | `use_rooms` | 50 a page |
| Send a message (WebSocket) | `use_rooms`, not timed out or banned | 2,000 characters, 5 in 5 seconds, blocked words |
| Edit a message | Its author | Same as sending |
| Delete a message | Its author, or a moderator | Text is erased, not hidden |
| `POST /api/rooms/<id>/voice` | `use_rooms` | Returns a voice token for that room and account |
| `POST /api/rooms/<id>/share` | `use_rooms` and `share_screen`, and already in that room's voice | Returns the send-only share token. Refused if this account is already sharing |
| Mute or remove from voice | Moderator | Same ranking as live chat: nobody acts on someone above them |
| Existing library, profile and upload routes | As today | Added to the allowed list one by one, each reviewed |

**Never allowed with a device token**, whoever owns it: server settings, user management, resetting the database, file
manager, upload tokens, stream keys, and turning two-factor off. These stay on the website. A stolen device token
from an admin then can't take over the server.

## Invites and instant accounts

An invite is a credential that creates accounts, so it gets the strictest handling.

- 128 random bits, stored as a hash. Default: 5 uses, 7 days. Maximum: 100 uses, 30 days.
- **The code sits after the `#`.** Browsers don't send that part to servers, which keeps it out of access logs and
  link-preview bots. This matters here because `entrypoint.sh` can inject an analytics script into the web client.
- The join page is its own small template with no analytics, `no-store`, `no-referrer`, and no framing.
- An invite **can't grant admin, `manage_*`, `edit_any`, `delete_any` or `invite_people`**. Nor can it grant a permission
  its maker lacks. That's checked when it's made and again when it's used.
- Using one is a single database transaction, so two people can't share the last use.
- It stops working when its maker is disabled or loses `invite_people`.
- At most 5 new accounts an hour per address, plus the existing username, password and storage rules.
- Each account records which invite it came from. An admin can revoke an invite and disable everyone who used it.

The older `/setup-password?token=` links put their token in the query string. Worth moving to `#` as well.

## Device tokens

- 256 random bits, prefixed `fsd_` so leaked ones are easy to scan for. Handled as `UploadToken` is today.
- They expire after 60 days without use, and after a year regardless.
- Kept in Windows Credential Manager. The interface never sees them, and they never reach a log or crash report.
- **Changing a password, turning on two-factor or disabling an account ends every device token**, and closes live
  connections and voice within about a second: the rooms service checks every open connection once a second.
- Because the token is a header the app adds, not a cookie, other websites can't use it (no CSRF).
- The rooms connection refuses any request carrying an `Origin` header in v1, so no web page can open one.

## Voice and screen sharing

- Tokens name one account and one room. The voice token allows a microphone and nothing else. LiveKit won't create a room nobody
  asked Flask for.
- **A share joins as a second participant**, named for the account by Flask, and can't listen or watch. LiveKit labels everything sent over
  WHIP as a camera and microphone, so its token has to allow those. The app shows it only as that person's share.
- **Muting, removing or banning someone acts on both participants.** So does losing `share_screen` or leaving voice. LiveKit doesn't
  link the two, so the rooms service must, and a test covers it.
- LiveKit's key is generated at first start and kept in `/data`, readable only by the app user, like `SECRET_KEY`.
- LiveKit's relay (TURN) stays off, so the server can't be used as an open relay.
- **It shows the server's public IP address to people in a voice room**, even behind Cloudflare. The settings page says so
  before it's turned on. Media that goes through the server doesn't give members each other's addresses.
  What goes directly does, and the room and the share picker say so. See [Going directly](#going-directly).
- LiveKit and its clients use Google's STUN servers by default. We set our own list or a fixed address, so members'
  addresses aren't sent to a third party without the owner choosing it.
- Sharing starts only from the picker. OBS turns off Windows' own capture border, so the app shows its own small "You're sharing"
  bar, on top of other windows, until the share ends or the bar is hidden. Hiding it lasts for that share.
  Nothing on the server can start a share or open a microphone.
- **OBS is cut down.** Only the capture, encoder and WHIP plugins ship: no browser source, scripting or remote control. It never opens
  data from a server except the WHIP reply, and never reads the person's own OBS settings.
- **nginx must rewrite LiveKit's reply.** It gives the share's address as `/whip/v1/…`, without our `/_voice` prefix. Left alone, OBS's request
  to end the share would go to the wrong place. The rooms service also removes the share itself, because that request uses
  the 2-minute token and will usually have expired.
- **The share token goes to the helper through a pipe**, never the command line, where other programs could read it. The token
  must be kept out of OBS's log too.
- **If the MediaMTX fallback is used**, the app must send over an encrypted connection, never plain RTMP. The server would make its
  own certificate, and the app would learn its fingerprint over HTTPS. Each share gets its own random path. Flask allows only that person to send and only
  members in that room to watch, re-checked as people leave. It's never recorded and never listed on the Live page.
- **The quality limit is applied by the app**, so a modified client could exceed it. The server's backstops are LiveKit's
  bandwidth cap and removing the person.

## Inside the app

- **Interface locked down:** only files shipped with the app, a strict content security policy, no remote scripts, and no
  general file, shell or network access. Each Rust command checks its own input.
- **Servers can't reach each other.** Requests go only to the address the person approved for that server. A token is
  dropped on any redirect to another host. That's needed in practice, because clips in S3 storage redirect to the bucket.
- **The media scheme returns only video, audio and safe image types.** HTML, SVG and scripts from a server are refused,
  whatever the server calls them.
- **Messages are plain text** with links detected by the app. No HTML, and no automatic previews of outside pages,
  which would leak addresses. Links open in the browser, `http` and `https` only.
- **Clips in chat are checked for each viewer** through the existing `access.may_watch`. Posting a private clip doesn't show it
  to someone who couldn't already open it.
- **`fireshare://` links only ever open a confirmation screen.** They never sign in, join, upload or change anything by
  themselves. The screen shows the real host name, with lookalike characters spelled out.
- **The watching frame** has its own origin, can't call Rust, and holds only a 2-minute token.
- **Push to talk** listens for the chosen key only and records nothing.

## Needed first: the sign-in throttle fix

**Another agent is fixing this**, so it isn't work in this plan. But the new sign-in and invite routes rely on it, so they don't
ship until it's in. What I found by reading `fireshare:app/server/fireshare/login_throttle.py`, not by attacking it:

- It counts failures in one process's memory, but `gunicorn.conf.py` starts **2 workers**, each counting separately. The limits
  are roughly double what they say.
- Workers restart after about 2,000 requests, which **clears the count**, and anyone can send requests.

What this plan needs from the fix: counts shared by all processes, that survive a worker restart, and that the invite routes can
use too.

## Release security

- **Updates will be signed.** Tauri's tool signs each update with our own free key, and the app refuses anything else. This is
  separate from Windows code signing and isn't optional. Keep the key offline with a backup, because losing it means
  installed apps can never update again.
- **No Windows code signature for now.** Two effects to plan for:
  - **The SmartScreen warning comes back with each release.** Microsoft says unsigned files
    [build reputation anew with every update](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation).
    Downloads of 1.0 don't make 1.1 trusted.
  - **Smart App Control can block the app outright.** Where it's on in Windows 11, unsigned files without a good
    reputation don't run, and there's no "Run anyway".
- So the download page shows the warning people will see, gives the installer's SHA-256, and links only to our own release page.
  Fewer, larger releases also help.
- **If this hurts adoption**, SignPath Foundation signs qualifying open-source projects for free. It
  [signs Segra](https://signpath.org/projects/segra.tv/), a similar GPL app built on OBS, so Hearth has a fair chance. Azure Artifact Signing costs about
  $10 a month, for individuals in the US and Canada. Adding either later changes only the release job.
- Releases are built by GitHub Actions from a tag, with pinned actions and locked dependencies. `npm audit` runs on every
  change; `cargo audit` and `cargo deny` are still to add.
- LiveKit, WebView2 and libwebrtc handle hostile network data, and OBS ships with the app. Subscribe to their security notices and release promptly.

## Tests that must pass before release

- Every route appears in the allowed or refused list for device tokens
- For each new endpoint: signed out, wrong permission, someone else's object, too large, too fast
- Removing someone ends their API access, room connection and voice, timed
- Two people racing for an invite's last use: exactly one gets in
- A deliberately hostile test server: scripts in names and messages, wrong file types, redirects, huge replies
- Port scan of the container: only 80, 1935, 7881 and 7882 answer
- A review by someone who didn't write it, before the public release

---

# What's left

1. **Try it on Windows**, following [BUILDING.md](BUILDING.md#what-to-test-first). Shane's PC has an NVIDIA card. The Radeon graphics in its
   processor can give AMD a first test. Intel waits for a volunteer.
2. **Voice between two homes**, through a real router, and with UDP blocked.
3. **Measure sharing for 30 minutes with three people watching:** delay, dropped frames, and what it costs the game. Then add the
   lowering of the bitrate.
4. **Merge the server's part** once the sign-in throttle fix is in, and build its Docker images, which hasn't been done.
5. **Updates**, with a key of the owner's.
6. **The outside security review** above, then a closed beta with 3 to 5 real servers.

### After v1

1. **Voice on Fireshare Cloud.** UDP carries no host name, so Traefik can't route one port to many customers as it does for
   RTMPS. It needs a shared LiveKit pool with its own public addresses, a key per customer, per-plan limits, and a price that
   covers bandwidth. New data handling also needs the Privacy Policy checked first.
2. **Linux.** OBS supports capture there. WebKitGTK is the bigger question, for video playback and watching.
3. **Rooms in the browser**, then private rooms, search and reactions.
4. **Clip that**: save the last 90 seconds of a friend's share to the library. It fits Fireshare better than anything on this list.
5. **Record your own games**, as Segra does, with a "save the last 30 seconds" key that uploads to Fireshare. OBS has this built in, so
   most of the work will already be done. It has a plan of its own: [CAPTURE-PLAN.md](CAPTURE-PLAN.md).
6. **Go live from the app** to the existing Live page, by sending the share to MediaMTX.

## Risks

| Risk | Likelihood | What we do |
| --- | --- | --- |
| People can't get voice working at home | High | Connection check, TCP fallback, tested guides |
| Hardware encoding fails on some PCs | Medium | OBS falls back to the processor at 720p30; settings name the encoder in use |
| OBS and LiveKit don't work well together on Windows | Low | They do on a Mac; MediaMTX as the way out |
| A new OBS changes the functions we call | Medium | The version is pinned, and only changed on purpose |
| Unsigned installer puts people off or is blocked | High | Clear download page, few releases, signing can be added later |
| Sharing overwhelms a home upload | High | Cost shown first, owner limit, no video until Watch |
| Old servers with new apps | Certain | API version and feature flags; test against the last two server releases |
| Chat brings moderation duties to owners | Medium | Existing timeouts, bans and blocked words from day one |

## Still needed

Before the public release, find someone with Intel graphics and someone with a Radeon card to test
sharing. The closed beta is a good place to look.

## Sources

Read on 2026-12-28 from the current source or official docs:
[LiveKit server](https://github.com/livekit/livekit) 1.14.1 and its [ports](https://docs.livekit.io/transport/self-hosting/ports-firewall/),
[LiveKit Rust SDK](https://github.com/livekit/rust-sdks) 0.15.0,
[OBS Studio](https://github.com/obsproject/obs-studio) 33.0.3 and its [WHIP output](https://github.com/obsproject/obs-studio/tree/master/plugins/obs-webrtc),
[Segra](https://github.com/Segergren/Segra),
[Tauri deep links](https://v2.tauri.app/plugin/deep-linking/),
[Windows process loopback](https://learn.microsoft.com/en-us/windows/win32/api/audioclientactivationparams/ns-audioclientactivationparams-audioclient_activation_params),
[Windows signing options](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/code-signing-options),
[SmartScreen reputation](https://learn.microsoft.com/windows/apps/package-and-deploy/smartscreen-reputation),
[Smart App Control](https://textslashplain.com/2026/04/28/smart-app-control/),
[WebView2 screen capture](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.screencapturestarting).

Nothing has been run on Windows yet.
