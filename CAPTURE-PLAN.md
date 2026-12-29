# Game capture: build plan

Written 2026-12-28. Nothing here is built yet. Paths starting with `fireshare:` are in the
[fireshare](https://github.com/fireshare-app/fireshare) repository, on the branch `feat/app-server-name`; everything else is
in this one. [BUILD-PLAN.md](BUILD-PLAN.md) covers the app itself, and its [security rules](BUILD-PLAN.md#security) hold here too.

**Mocks:** <https://claude.ai/artifact/6Kpf6czpXvJpryoQXTaf7z> (21 screens; press Play to click through them)

## What we're building

A page of its own at the top of the server list, that records games to this PC, cuts clips from them and sends those to your
Fireshare server.

- **Records** a game when it starts, or the full screen when you ask, into `<folder>\sessions\<game>`
- **Clips** the last seconds with a key, or a piece of a session in an editor, into `<folder>\clips\<game>`
- **Uploads** clips by itself to your home server, each folder matched with a game. Full sessions only if you turn that on
- **Posts** any clip on this PC in a chat, uploading it to that chat's server first
- **Makes room** by deleting the oldest session, and stops and saves a recording before the drive is full

**Not in the first version:** joining several pieces into one clip, transitions, recording webcams, recording a game that runs in
exclusive full screen, Linux.

## Decisions

| Decision | Choice | Why |
| --- | --- | --- |
| Which server | A home server, chosen before anything else works | You chose it. Game names, covers, settings and uploads all need one |
| Making room | On by default. Oldest session first, never a clip | You chose it |
| Uploads | Clips on by default, full sessions off | You chose it |
| Capture | OBS, as for sharing, through `fireshare-share.exe` | It's there, tested by sharing, and has file and replay outputs |
| Method | Windows' own window capture, not OBS's game capture | Same reason as sharing: nothing is put into a game, so nothing for anti-cheats to object to |
| File | OBS's "hybrid" MP4 | Plays everywhere, and what was written is still readable if the PC crashes |
| Codec | H.264 first. HEVC and AV1 later | Every browser plays it. The others depend on the viewer's PC |
| Clip rendering | A pinned FFmpeg, downloaded once | The web editor's FFmpeg commands can be carried over |
| Editor | One piece per clip | As in the mocks. The saved edit is a list from day one, so more can come later |
| Settings on the home server | A copy, offered to a new PC. Never applied by itself | A server must not be able to turn on a recording or a microphone |

## What differs from the mocks

Found while checking the plan against the code. The mocks should be brought in line.

| The mocks show | Build this | Why |
| --- | --- | --- |
| Alt F9 and Alt F10 as keys | Ctrl Alt F9 and so on, all changeable | NVIDIA's app records on [Alt F9](https://www.nvidia.com/en-us/geforce/news/nvidia-app-download-and-features/) and saves its replay on Alt F10. Both apps would react |
| A Windows notification when a recording stops | A small window of our own, on top, plus a sound | Windows can hold notifications back while a game is full screen. The "You're sharing" bar already works this way |
| The communication device is always its own sound | The same, but by program when it's the same device as the game's | See [Sound](#sound). Otherwise the game is recorded twice |
| NVIDIA HEVC and AV1 in the quality list | H.264 only at first | See the codec decision |

---

## How it fits together

```
 ui/src/capture ──call──► crates/core/src/capture ──one JSON line each──► fireshare-share.exe ──► OBS
   pages, editor             │  recorder    starts, stops, follows the helper      │  mp4_output ────► sessions\<game>\
                             │  games       notices a game start and quit          │  replay_buffer ─► clips\<game>\
                             │  library     what's on disk, kept, flagged, sent    └────────────────
                             │  space       makes room, or stops in time
                             │  clips       runs FFmpeg
                             │  queue       uploads, over restarts ──► upload.rs (exists) ──► home server
                             └  local media ──► fsmedia://…/local/<number> ──► <video>
```

**All of it runs in Rust, not in the interface.** The window is often closed to the tray while someone plays, and
recording, making room and uploading must carry on.

### What exists and is used as it is

- `crates/share`: opening OBS, encoders by brand, window and screen capture, sound by program, HDR brightness
- `crates/core/src/runtime.rs`: fetching single files out of a large ZIP by hash
- `crates/core/src/upload.rs`: uploads in parts that carry on after a restart
- `ui/src/store.ts`: posting in a room once an upload is ready
- `src-tauri/src/keys.rs`: watching for a key without a keyboard hook
- `src-tauri/src/windows.rs`: the small window on top while sharing

### What has to change first

| Where | Change |
| --- | --- |
| `crates/share/src/protocol.rs` | `Request::Record`, `SaveReplay`, `Mark`, `Mute`, and events for a file started, saved and stopped |
| `crates/share/src/engine.rs` | Setting OBS up is split from `Sending`, so a share and a recording use the same code. It limits height to 1440 and bitrate to 50 Mbps today, which recording needs raised |
| `crates/share/src/obs.rs` | About six more functions: volume, tracks, filters, and calling an output's own commands (`save`, `add_chapter`) |
| `tools/obs_manifest.py` | Add `obs-outputs` (writes MP4), `obs-filters` (cleans up the microphone) and `obs-ffmpeg-mux.exe` (writes replays). Under 1 MB more to download |
| `crates/core/src/runtime.rs` | "Complete" is marked per OBS version only. **Without a mark for the list itself, everyone who already has OBS would never get the new files** |
| `crates/core/src/share.rs` | It kills the helper 5 seconds after a stop, and at once when the app quits. A recording needs time to finish its file |
| `ui/src/App.tsx`, `store.ts` | The app shows a server or nothing. Game capture is a third place, beside the servers |

A recording runs in a helper of its own, so it and a share can run together and neither ends the other.

## Recording

One helper process for each recording, from start to stop, because OBS can't be started twice in a process.

- **One encoder feeds both outputs**: the session's file and the replay kept in memory. With "Instant replay only", there's no file, and
  pressing record adds one without a gap.
- **Quality:** variable bitrate, a keyframe every 2 seconds, normal latency. Sharing's settings are tuned for delay and would waste quality here.
- **Never larger than the game.** `fit()` does that already.
- **Marks** go in the file as chapters, which OBS's MP4 output supports, and in the library.
- **Stopping** waits for the file to be finished, up to 30 seconds, also when the app quits or Windows shuts down.
- **After a crash**, the next start finds files that were never finished, checks them with FFmpeg and adds them to the library.
- **A game in exclusive full screen** comes out black. If the first 10 seconds are all black, say so and suggest borderless.

### Sound

| Stream | How | Track by default |
| --- | --- | --- |
| The game | The game's own program, as sharing does | 1 |
| All system audio | The whole output device. Includes this app, so "Friends in Fireshare voice" is then always on, and the page says so | 1 |
| Communication device | See below | 1 |
| Microphone | The device, with OBS's noise filter if wanted | 2 |
| Friends in Fireshare voice | This app's own sound. Off by default | 1 |

**The communication device needs care.** Capturing a device takes everything that plays on it. On most PCs the communication
device and the normal one are the same headset, so the game would be in the recording twice, slightly apart. So:

1. **Two different devices:** capture the communication device whole.
2. **The same device:** capture the voice chat program by itself instead. Look for ones we know (Discord, TeamSpeak, Steam, Mumble), and let
   people add their own. The page names what it found: "Discord, because your headset is used for both".
3. Look again when Windows' devices change, also during a recording.

Most players play only the first track of a full session, so the page says that. Clips are always mixed into one track.

### Noticing a game

Every 2 seconds, compare the running programs that have a window with what's known to be a game:

1. **Games someone added or turned off by hand.** These always win.
2. **Folders of game stores:** Steam's `libraryfolders.vdf` and app manifests, Epic's manifests, GOG's registry keys. They also give the real name.
3. **Windows' own list**, `HKCU\System\GameConfigStore`, which Game Bar keeps. On Shane's PC it has 125 entries, 62 with a path to a program.

Start once the window has been there for 5 seconds and is at least 640 × 480, so launchers and splash screens don't count. Stop when the
program ends, not when its window changes. A game that comes back within 30 seconds, as some do to change settings, gets a new file.

The list of games is read on this PC and never sent anywhere. Only the name of a game whose clip is uploaded reaches the server.

### Keys

`keys.rs` watches one key during calls. Extend it to a short list of combinations, watched only while there's something they could do.
It stays without a hook. It can't work in a game that runs as administrator, and the page says so.

## Files and the library

```
D:\Videos\Fireshare\
  sessions\Path of Exile 2\2026-12-28 20-02-14.mp4
  clips\Path of Exile 2\Triple divine drop.mp4
```

- **Names are made safe for Windows:** no reserved names (`CON`, `NUL`), no trailing dots, no `..`, at most 80 characters.
- **`library.json`** in the app's data folder holds what a file can't say: game, marks, kept, which servers have it, and whether **this app
  made it**. It's written to a new file and swapped in, as `servers.json` is.
- **The folder is the truth.** Files moved or deleted in Explorer are noticed at start and while the page is open. Files put there by hand
  are shown, but never deleted to make room.
- **Changing the folder** moves nothing. It asks whether to keep showing the old one's recordings.
- **Pictures, filmstrips and sound waves** come from FFmpeg, at low priority, and wait while a game runs.
- **Playing them:** `fsmedia` gets a place called `local`, by number. The interface never sees or names a path.

### Making room

Checked every 2 seconds while recording, before one starts, and after each clip. At 40 Mbps a recording grows by 5 MB a second, so the space kept free,
20 GB by default, is never at risk between two checks.

```
free < kept free,  or  used > limit
  └─ "Delete the oldest session" is on, and there is one that may go?
       ├─ yes ─► delete it for good, note it, check again
       └─ no ──► only for the drive, not the limit: stop, finish the file, say so
```

A session **may go** only if all of these hold:

- This app made it, and it's in the library as a session
- Its real path, with links followed, is inside the `sessions` folder
- It isn't kept, being recorded, being uploaded, or open in the editor

The recording that caused it is never deleted. If writing fails anyway, because the drive filled up some other way or was unplugged, the recording
stops and says why; what was written so far stays readable.

## Clips

**FFmpeg:** version 9.1 from [Gyan's builds](https://github.com/GyanD/codexffmpeg/releases/tag/9.1), only `ffmpeg.exe`: a 39 MB download, 111 MB on
disk. It's fetched as OBS is, with its hash built in, when game capture is set up. It's GPL, like this app.

- **The edit** has the shape the web editor saves (`fireshare:app/server/fireshare/video_edit.py`), with one entry in `segments`. The rendering
  is that file's `render_command`, carried over to Rust with its limits and tests.
- **Text** is drawn on a canvas in the interface and handed over as a PNG. The website has its server draw it.
- **Nothing changed but the cut, and "Same as the session":** copied without encoding, which takes a moment. The cut then falls on a keyframe, up to 2
  seconds early, so the editor shows where.
- **Everything else** is encoded on the graphics card, or the processor when that fails.
- **An instant replay** is saved by OBS, then goes through the same step, for its quality and its one track. It's in the library at once.
- While a game runs, rendering waits or runs at low priority, as set under "While you play".

## Uploads

- **The queue moves from the interface to Rust** and is kept on disk. Today it lives in `store.ts` and is gone when the app closes.
- **Two lanes:** what someone asked for or posts in a chat goes before what goes by itself. Otherwise a 30 GB session would hold up a clip for a chat.
- **"While you play":** wait until you tab out, slow down, or carry on. Stopping loses at most the parts being sent, 3 of 32 MB.
- **Signed out, offline or no room on the server:** the queue waits and the page says why. Nothing is dropped.
- **"Delete clips once they're uploaded"** goes by the video's id in the server's answer, never by "no error".

### Matching a folder with a game

1. What someone picked for that folder
2. A game of that name on the home server (`GET /api/games`), ignoring case, spaces and marks like ™
3. An exact name in the home server's SteamGridDB search. The game is added there with the first upload, not before
4. Otherwise its uploads wait, with "Pick a game"

`GET /api/games` leaves out SteamGridDB games with nothing visible in them, so a miss there doesn't mean the server lacks it.

An upload to **another server** than home is matched again there, by name. Ids mean nothing across servers.

### Posting from this PC in a chat

The picker's "Clips on this PC" tab hands a clip to the way dropped files already take (`postTo` in `store.ts`). If that server has it, it's posted at once.
It works with automatic uploads off, and always goes to the chat's server, not home.

## Home server

- **Required.** Until one is chosen, the page only shows the choice. With a single server it's a single press.
- **Signing out of it or removing it** never stops a recording. Uploads wait, and the page asks for a new one.
- **Changing it** matches the folders again. What was uploaded stays where it is.

**Kept with your account there:** quality, uploads, matched folders, rules for games. **Never sent:** the recordings folder, devices, keys, what's
installed.

This PC's own copy is the one that counts. It's saved to the server after a change. A new PC is offered it once: "Use the settings from your other PC?"
So a hostile or broken server can't change what gets recorded on a PC that is set up.

### On the server

Four small changes, in `fireshare:app/server/fireshare`. None needs game capture to be finished, so they can go first.

| Change | Where |
| --- | --- |
| `GET`, `PUT /api/app/capture`: one JSON document per account, at most 32 KB, deleted with the account | `api/desktop.py`, a table `app_capture`, a migration |
| An optional `private` field on uploads. `_launch_scan_video` takes one already; the upload form's fields don't reach it | `api/upload.py` |
| The video's id in the answer to a finished upload, which is empty today | `api/upload.py` |
| `capture: true` and whether SteamGridDB is set up, to signed-in accounts only | `api/desktop.py`, `me_json` |

The new route goes in `ALLOWED` in `device_tokens.py`. A server without these still works as home: settings stay on the PC, "Who can see them"
follows the server, and posting finds a video by its title as it does now.

---

## Security and privacy

- **Only this PC starts a recording.** Not a server, a message, a link or a synced setting.
- **It's always visible:** REC on the rail, the tray icon and its tooltip. Starting makes a sound, unless that's off.
- **Other people's voices.** Sound from the communication device is in clips by default, and clips upload by default. The home server screen has to say
  both before they first happen, and who will see them.
- **Full screen records everything on it**, notifications and messages too. The page says so, and it's never started automatically.
- **Paths stay in Rust.** Commands take a number, as uploads do. "Change folder" opens Windows' own dialog.
- **FFmpeg gets a list of arguments, never a command line,** and only files from the library, with `-protocol_whitelist file,pipe`. Without that, a playlist
  renamed to `.mp4` could make it open other addresses.
- **What a server sends stays untrusted:** a game's name becomes a folder name only after it's made safe.
- **OBS stays cut down.** `obs-outputs` can also stream to websites. Its streaming outputs are never created.

## Order of work

Each step works by itself and can be released. Making room comes before automatic recording on purpose: something that records by itself must
never be able to fill a drive.

### 1. A recording, end to end

The helper's `Record`, the new OBS files, `recorder.rs`, the rail button and divider, and a Capture page with only "Record full screen" and "Stop".

**Done when:** a 10 minute recording at 1440p60 plays in Windows and in the app, killing the helper halfway leaves a playable file, a share runs
beside it, and someone who already had OBS gets the new files.

### 2. The library and making room

`library.rs`, `space.rs`, local media, the Sessions page, the Storage settings, keep, and the messages for "made room" and "stopped and saved".

**Done when:** the tests [below](#tests) for deleting pass, and a real recording on a small virtual drive makes room, then stops and saves with space to spare.

### 3. Home server

The four server changes, choosing, changing, the settings copy, and the lock on everything until one is chosen.

**Done when:** it works against a server with SteamGridDB, one without, and one too old for any of it.

### 4. Games, sound and keys

`games.rs`, the Games, Sound, Quality and Hotkeys settings, per-game rules, instant replay, marks, the note over the game.

**Done when:** five games from at least two stores start and stop by themselves, voice chat is heard once on one headset and on two devices, and
the keys work in a game.

### 5. The clip editor

FFmpeg, pictures and filmstrips, the editor with all six tools, the Clips page.

**Done when:** each tool's result matches its preview, and the web editor's tests for the carried-over commands pass here.

### 6. Uploads and chat

The queue in Rust, matching folders, the Uploads settings, the "Clips on this PC" tab, delete once uploaded.

**Done when:** a clip uploads by itself with the window closed, carries on after a restart in the middle, and a clip that's only on this PC gets posted.

### 7. After that

HEVC and AV1, once playing them in the app and on the website is checked. Several pieces with transitions in one clip. Montages from many sessions.

## Tests

**By themselves, on every change**

- Making room, with a pretend drive: kept, uploading, open, a file this app didn't make, a link that points outside the folder, nothing left, a delete that fails
- Folder names: reserved, very long, only dots, other alphabets, two games that end up with the same name
- Noticing games from saved store files, a launcher and its game, a game that restarts
- Which sound streams are captured, for one device and for two
- FFmpeg's arguments for each tool, compared with the web editor's
- The queue: a restart in the middle, two lanes, signed out, a duplicate, a full server
- A hostile home server: huge or odd settings, a game named `..\..\x`
- On the server: the new route for someone signed out, too large, another account's

**By hand, on Windows**

- NVIDIA first, on Shane's PC, then the Radeon graphics in its processor. Intel waits for a volunteer
- What recording costs a game in frames per second, with and without a share
- Two hours in one go: sound still in step, memory steady
- Sleep, a locked screen, a headset unplugged, a screen turned off, the drive unplugged
- An HDR screen, a wide one, and two with different scaling

## Risks

| Risk | Likelihood | What we do |
| --- | --- | --- |
| Deleting something someone wanted | Medium | Strict rules for what may go, a lock on each session, and a message each time |
| Voices recorded twice, or not at all | High | Capture by program on a shared device. A level meter for each stream on the Sound page |
| A game isn't noticed, or something that isn't one is | High | Add or turn off by hand, one press each. Full screen always works |
| Exclusive full screen records black | Medium | Noticed within 10 seconds, with what to change |
| An anti-cheat objects to window capture | Low | Nothing is put into the game. Test with FACEIT and Easy Anti-Cheat running |
| Clips fill the server | Medium | Clips have their own, smaller quality. The server's limits hold, and the queue waits |
| The FFmpeg build is taken down | Low | Its hash is built in, so any copy will do. Keep one in our own release |
| A new OBS changes its outputs | Medium | The version is pinned already |

## Sources

Read on 2026-12-28: this repository; the `fireshare` branch above; [OBS 33.0.3](https://github.com/obsproject/obs-studio/tree/33.0.3)'s
`mp4-output.c`, `obs-ffmpeg-mux.c`, `win-wasapi.cpp`, `noise-suppress-filter.c` and the contents of its release;
[Gyan's FFmpeg 9.1](https://github.com/GyanD/codexffmpeg/releases/tag/9.1);
[NVIDIA's app](https://www.nvidia.com/en-us/geforce/news/nvidia-app-download-and-features/);
[Windows' device roles](https://learn.microsoft.com/windows/win32/coreaudio/using-the-communication-device).

Not checked by running anything: window capture's behaviour in each game, sound by program for each voice chat, and what recording costs in frames.
