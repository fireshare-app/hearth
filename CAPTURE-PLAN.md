# Game capture: build plan

Written 2026-12-28 and built since. [Where the build stands](#where-the-build-stands-2026-12-29) says what was tried and what wasn't. Paths starting with `fireshare:` are in the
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

**Not in the first version:** joining several pieces into one clip, transitions, recording webcams, Linux.

## Decisions

| Decision | Choice | Why |
| --- | --- | --- |
| Which server | A home server, chosen before anything else works | You chose it. Game names, covers, settings and uploads all need one |
| Making room | On by default. Oldest session first, never a clip | You chose it |
| Uploads | Clips on by default, full sessions off | You chose it |
| Capture | OBS, as for sharing, through `hearth-share.exe` | It's there, tested by sharing, and has file and replay outputs |
| Method | The game's window, and the screen it's on while it's in exclusive full screen. Not OBS's game capture | Same reason as sharing: nothing is put into a game, so nothing for anti-cheats to object to |
| File | OBS's "hybrid" MP4 | Plays everywhere, and what was written is still readable if the PC crashes |
| Video format | H.264, HEVC or AV1, set apart for sessions and clips. H.264 is the default | You chose it. H.264 plays in every browser, the others make smaller files |
| Hotkeys | Every one can be changed or removed | You chose it |
| Clip rendering | A pinned FFmpeg, downloaded once | The web editor's FFmpeg commands can be carried over |
| Editor | One piece per clip | As in the mocks. The saved edit is a list from day one, so more can come later |
| Settings on the home server | A copy, offered to a new PC. Never applied by itself | A server must not be able to turn on a recording or a microphone |

## What differs from the mocks

Found while checking the plan against the code.

| The mocks show | Build this | Why |
| --- | --- | --- |
| A Windows notification when a recording stops | A small window of our own, on top, plus a sound. Only the sound in exclusive full screen | Windows can hold notifications back while a game is full screen. The "You're sharing" bar already works this way |
| The communication device is always its own sound | The same, but by program when it's the same device as the game's | See [Sound](#sound). Otherwise the game is recorded twice |

---

## How it fits together

```
 ui/src/capture ──call──► crates/core/src/capture ──one JSON line each──► hearth-share.exe ──► OBS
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
  Under Custom it can also be a constant bitrate or a constant quality, with the highest bitrate set by hand
- **HDR:** off at first. On, a game on a screen in HDR is recorded in 10 bits with HEVC or AV1. Off, it's turned into normal colours. A window
  that isn't HDR is captured in normal colours, which is exact. One that is would be cut off at 80 nits that way, so the recorder looks at a
  small picture with all the brightness, all the time for 20 seconds and then a moment every 10, and changes to the bright capture, softened by OBS,
  once something is brighter than Windows' own white. The library remembers which games that was
- **Never larger than the game.** `fit()` does that already.
- **Marks** go in the file as chapters, which OBS's MP4 output supports, and in the library.
- **Stopping** waits for the file to be finished, up to 30 seconds, also when the app quits or Windows shuts down.
- **After a crash**, the next start finds files that were never finished, checks them with FFmpeg and adds them to the library.

### Keeping it light

Playing comes first. **The limit:** recording at 1440p60 may cost a game at most 3% of its average frame rate and 5% of its slowest moments (the 1% lows), with
the graphics card fully busy. **Not met yet:** with a stand-in game the average fell by 4.3 to 8.5%, most often about 4.5%. A real game hasn't been measured.

What a recording does for each frame, on the graphics card except for writing:

| Step | Cost |
| --- | --- |
| Copy the picture | 15 MB at 1440p, so under 1 GB a second at 60 fps. Cards move hundreds |
| Scale it and change its colours | One small drawing |
| Encode it | A part of the card made for it, beside the one that draws games |
| Write the file | 5 MB a second at 40 Mbps |

- **Screen or window:** OBS's screen capture copies once for each recorded frame. Its window capture copies each time Windows has a new picture, so a game at 240
  fps can cost it more copies than the screen would. Neither brings the picture to the processor.
- **Only one at a time.** OBS stops either one while it's hidden. For the screen its code says why: left on, it "can sometimes generate system lag when a
  game is in fullscreen mode". So the screen is only used when the window can't be.
- **The encoder's extras stay off:** looking ahead and tuning for the eye use the part of the card that games need.
- **The processor's H.264 is never picked by itself.** It takes speed from the game. Someone without an encoder in their card is told that first.
- **No live picture while playing.** The Capture page shows one only while it can be seen, once a second.
- **OBS's drawing goes before the game's** on the card, as OBS does itself. Without it, a card that's fully busy leaves frames out of the recording.
- **On the card the game runs on.** With two, moving pictures between them costs far more than copying.
- **Pictures, clips and uploads wait** until the game is closed or out of front, unless someone says otherwise.
- **When it can't keep up,** OBS counts the frames it missed. The app then says so and offers a lower quality. It doesn't change it by itself.

Graphics built into a processor share its memory, so there it costs more. Suggest 1080p there.

### Exclusive full screen

Nobody has to switch to borderless. Many games that say "full screen" are borderless underneath already, because of Windows'
[full screen optimizations](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/), so their window can be recorded as it is.
For those that really take over the screen, record the screen instead:

1. **Both sources are in the scene from the start:** the game's window, and the screen it's on. Only one shows, and the hidden one costs nothing.
2. **Switch to the screen** when Windows says a game has it to itself (`SHQueryUserNotificationState`) and the game is in front, or when the window has
   been all black for 2 seconds while it fills its screen. A smaller window that is black is just dark. Same file, no gap in the sound.
3. **Only while the game is in front.** On Alt+Tab the picture goes black, so nothing on the desktop is recorded. The sound carries on.
4. **Remember it for that game,** so the next session starts right.

The screen is read with Windows' desktop duplication, which [Microsoft says](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api)
works for full screen DirectX games. It's OBS's `monitor_capture` with its method on automatic; the app always asks for the other one today. Nothing is put
into the game.

What it costs, and the Games page says so:

- Anything drawn over the game is recorded too, such as a chat overlay
- When a game takes or gives back the screen, the picture can be missing for up to 3 seconds. That's how often OBS tries again
- On an HDR screen it's recorded in normal colours, as a window is, unless HDR is turned on
- The recording keeps the size it started with. If the game changes the screen's resolution, the picture is fitted into it

**If a game still comes out black,** the page says so within 10 seconds. The one thing left is OBS's game capture, which loads a file into the game. It
isn't in this plan: some anti-cheats object to it, and OBS's own list has games that block it, such as Destiny 2 and Roblox. If tests turn up games
that need it, add it later as a choice per game, off by default, with a warning.

### Video format

| | Plays | Encoders, in the order tried |
| --- | --- | --- |
| **H.264**, the default | Everywhere | `obs_nvenc_h264_tex`, `h264_texture_amf`, `obs_qsv11_v2`, then the processor |
| **HEVC** | In Chrome, Edge and Safari, if the viewer's graphics card can. Not in most Firefox builds | `obs_nvenc_hevc_tex`, `h265_texture_amf`, `obs_qsv11_hevc` |
| **AV1** | In Chrome, Edge and Firefox, but it can stutter without a recent graphics card. In Safari only on recent Apple chips | `obs_nvenc_av1_tex`, `av1_texture_amf`, `obs_qsv11_av1` |

- **Only what this PC can do is offered.** The helper tries each encoder once and says which ones start. The rest are shown greyed out, with why.
- **The processor only does H.264.** The others are too slow to make while playing.
- **A format that stops working,** after a new graphics card or with settings from another PC, falls back to H.264 and says so. A recording is never
  refused over it.
- **Playing it in the app** depends on the same things. If this PC records a format it can't play, the editor plays a small H.264 copy, made once, and
  the clip is still cut from the original.
- **On the server,** the website already picks a version each viewer can play (`usePlayableSources.js`), and so does the app. It needs an H.264 copy for that,
  which exists only if the server converts videos. The settings say so next to the choice.

### Sound

| Stream | How | Track by default |
| --- | --- | --- |
| The game | The game's own program, as sharing does | 1 |
| All system audio | The whole output device. Includes this app, so "Friends in Hearth voice" is then always on, and the page says so | 1 |
| Communication device | See below | 1 |
| Microphone | The device, with OBS's noise filter if wanted | 2 |
| Friends in Hearth voice | This app's own sound. Off by default | 1 |

**The communication device needs care.** Capturing a device takes everything that plays on it. On most PCs the communication
device and the normal one are the same headset, so the game would be in the recording twice, slightly apart. So:

1. **Two different devices:** capture the communication device whole.
2. **The same device:** capture the voice chat program by itself instead. Look for ones we know (Discord, TeamSpeak, Steam, Mumble), and let
   people add their own. The page names what it found: "Discord, because your headset is used for both".
3. Look again when Windows' devices change, also during a recording.

Most players play only the first track of a full session, so the page says that. Clips are always mixed into one track.

### Sounds you hear

| Sound | When |
| --- | --- |
| **Recording starts** | Every time, also when it starts by itself. When OBS says the file is being written, not when the key is pressed, so hearing it means it's recording |
| **Recording stops** | Once the file is finished |
| **Clip saved, or moment marked** | After its keys |
| **Something went wrong** | It couldn't start, or had to stop to keep the drive from filling up. In a full screen game this is the only sign |

They're four more entries in `ui/src/sounds.ts`, in a group called "Game capture". So each can be turned off or replaced with someone's own file, as the
app's other sounds can. All are on by default. The capture's Sound page has the same switches.

**Keeping them out of the recording:** recording only the game does that by itself. All system audio, and friends in Hearth voice, take in this app's
sounds too. There, those streams start silent and come up when the start sound has ended. The other three can't be kept out that way, and the page says so.

### Noticing a game

Every 2 seconds, compare the running programs that have a window with what's known to be a game:

1. **Games someone added or turned off by hand.** These always win.
2. **Folders of game stores:** Steam's `libraryfolders.vdf` and app manifests, Epic's manifests, GOG's registry keys. They also give the real name.
3. **Windows' own list**, `HKCU\System\GameConfigStore`, which Game Bar keeps. On Shane's PC it has 125 entries, 62 with a path to a program.

Start once the window has been there for 5 seconds and is at least 640 × 480, so launchers and splash screens don't count. Stop when the
program ends, not when its window changes. A game that comes back within 30 seconds, as some do to change settings, gets a new file.

The list of games is read on this PC and never sent anywhere. Only the name of a game whose clip is uploaded reaches the server.

### Keys

| Key | Does |
| --- | --- |
| Ctrl Alt F9 | Starts and stops recording the game |
| Ctrl Alt F8 | Starts and stops recording the full screen |
| Ctrl Alt F10 | Clips the last 30 seconds |
| Ctrl Alt F11 | Marks this moment |
| None | Mutes the microphone in the recording |

These are only defaults. Without Ctrl they would clash with NVIDIA's app, which records on
[Alt F9](https://www.nvidia.com/en-us/geforce/news/nvidia-app-download-and-features/) and saves its replay on Alt F10.

- **Changing one:** press it on the Hotkeys page, then the new keys. Escape leaves it as it was, Backspace removes it.
- **What's allowed:** any key with Ctrl, Alt or Shift, or by itself an F key, a side button of the mouse, or a key like Pause. A letter or number needs
  Ctrl or Alt, or it would go off while typing.
- **Already used here,** by another of these or by push to talk: it says by what, and nothing changes. Other programs' keys can't be seen, so for those the page
  only names NVIDIA's.
- **Everywhere the app shows a key,** it shows the one that's set.

`keys.rs` watches one key during calls. Extend it to a short list of combinations, watched only while there's something they could do.
It stays without a hook, and works in exclusive full screen.

Windows hides pressed keys from the app while a program that runs as administrator is in front, and a game started by a Steam that does
is one too. Only then the combinations are registered as Windows' own hotkeys (`RegisterHotKey`), with and without Shift. They are given
back when another window comes to the front, because no other program gets them meanwhile. It has its limits there: a mouse button can't be
registered, nor keys that another program has, and push to talk doesn't work, because these hotkeys don't tell when a key is let go.

## Files and the library

```
D:\Videos\Hearth\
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
- **Renaming** renames the file, a session's too. One with a name of its own goes by that, any other by its game.
- **In the editor** the sound and the pictures share one track, and the sound is read for exactly the stretch shown. Flags have a line through both,
  and a click goes to the very moment. A clip that doesn't have it in it comes along.
- **The window one plays in** (`ui/src/Watch.tsx`) has the video at the left, with the flags on its bar, and its title, facts and actions at the right.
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
- Together with the others that may go, it frees enough. Otherwise nothing is deleted, because the recording couldn't go on anyway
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
- **"Delete clips once they're uploaded"** goes by the server saying that it has that file, never by "no error".

### Matching a folder with a game

1. What someone picked for that folder
2. A game of that name on the home server (`GET /api/games`), ignoring case, spaces and marks like ™
3. An exact name in the home server's SteamGridDB search. The game is added there with the first upload, not before
4. Otherwise its uploads wait, with "Pick a game". On a server without SteamGridDB they don't wait, and go without a game

`GET /api/games` leaves out SteamGridDB games with nothing visible in them, so a miss there doesn't mean the server lacks it.

An upload to **another server** than home is matched again there, by name. Ids mean nothing across servers.

### Posting from this PC in a chat

The picker's "Clips on this PC" tab hands a clip to the way dropped files already take (`postTo` in `store.ts`). If that server has it, it's posted at once.
It works with automatic uploads off, and always goes to the chat's server, not home.

## Home server

- **The app opens with it,** or with the first server on the list when none is chosen. Never with game capture.
- **Required.** Until one is chosen, the page only shows the choice. With a single server it's a single press.
- **Signing out of it or removing it** never stops a recording. The page asks for a new one. What was to go to a server that is gone no longer waits for it.
- **Changing it** matches the folders again. What was uploaded stays where it is.

**Kept with your account there:** quality, uploads, matched folders, rules for games. **Never sent:** the recordings folder, devices, keys, what's
installed.

This PC's own copy is the one that counts. It's saved to the server after a change, or at the next start if the app was closed before that. A PC where nothing
was set yet takes what's there, once. Any other is only offered it, on the Home server page. What the PC and the server last had in common is kept beside the
settings (`capture-kept.json`), so going back to the first settings isn't mistaken for a new PC. So a hostile or broken server can't change what gets recorded on a PC that is set up.

### On the server

Four small changes, in `fireshare:app/server/fireshare`. None needs game capture to be finished, so they can go first.

| Change | Where |
| --- | --- |
| `GET`, `PUT /api/app/capture`: one JSON document per account, at most 32 KB, deleted with the account | `api/desktop.py`, a table `app_capture`, a migration |
| An optional `private` field on uploads, `true` or `false`. Making one public takes the right to edit one's own videos | `api/upload.py` |
| The video's id in the answer to a finished upload, which is empty today | `api/upload.py` |
| `capture: true` and whether SteamGridDB is set up, to signed-in accounts only | `api/desktop.py`, `me_json` |

The new route goes in `ALLOWED` in `device_tokens.py`. A server without these still works as home: settings stay on the PC, "Who can see them"
follows the server, and posting finds a video by its title as it does now.

---

## Security and privacy

- **Only this PC starts a recording.** Not a server, a message, a link or a synced setting.
- **It's always visible:** REC on the rail, the tray icon and its tooltip. Starting makes a sound, also when it starts by itself, unless that's turned off.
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

The helper's `Record`, the new OBS files, `recorder.rs`, the rail button and divider, a Capture page with only "Record full screen" and "Stop", and the
sounds for starting, stopping and going wrong. Before the page: measure what recording costs, for a window and for a screen.

**Done when:** a 10 minute recording at 1440p60 plays in Windows and in the app, killing the helper halfway leaves a playable file, a share runs
beside it, someone who already had OBS gets the new files, and it stays within [the limit](#keeping-it-light) both ways.

### 2. The library and making room

`library.rs`, `space.rs`, local media, the Sessions page, the Storage settings, keep, and the messages for "made room" and "stopped and saved".

**Done when:** the tests [below](#tests) for deleting pass, and a real recording on a small virtual drive makes room, then stops and saves with space to spare.

### 3. Home server

The four server changes, choosing, changing, the settings copy, and the lock on everything until one is chosen.

**Done when:** it works against a server with SteamGridDB, one without, and one too old for any of it.

### 4. Games, sound and keys

`games.rs`, exclusive full screen, the Games, Sound, Quality and Hotkeys settings with all three formats, per-game rules, instant
replay, marks, the note over the game.

**Done when:** five games from at least two stores start and stop by themselves, one of them in exclusive full screen; Alt+Tab from that one shows nothing of
the desktop; voice chat is heard once on one headset and on two devices; each format records and plays; and changed keys work in a game.

### 5. The clip editor

FFmpeg, pictures and filmstrips, the editor with all six tools, the Clips page.

**Done when:** each tool's result matches its preview, and the web editor's tests for the carried-over commands pass here.

### 6. Uploads and chat

The queue in Rust, matching folders, the Uploads settings, the "Clips on this PC" tab, delete once uploaded.

**Done when:** a clip uploads by itself with the window closed, carries on after a restart in the middle, and a clip that's only on this PC gets posted.

### 7. After that

Several pieces with transitions in one clip. Montages from many sessions. HDR clips: those are made in normal colours, unless a session is only cut at its own quality.

## Tests

**By themselves, on every change**

- Which server the app opens with
- Whose settings count: a new PC, one with its own, one that went back to the first settings
- Making room, with a pretend drive: not enough to free, kept, uploading, open, a file this app didn't make, a link that points outside the folder, nothing left, a delete that fails
- Folder names: reserved, very long, only dots, other alphabets, two games that end up with the same name
- Noticing games from saved store files, a launcher and its game, a game that restarts
- The start sound comes only after the file is being written, and never when starting fails
- Which sound streams are captured, for one device and for two
- FFmpeg's arguments for each tool and each format, compared with the web editor's
- Which formats are offered, for each brand of graphics card, and falling back to H.264
- Keys: what's allowed, already used, removed, and settings with nonsense in them
- When to show the window and when the screen: in front, tabbed out, black, a second screen
- The queue: a restart in the middle, two lanes, signed out, a duplicate, a full server
- A hostile home server: huge or odd settings, a game named `..\..\x`
- On the server: the new route for someone signed out, too large, another account's

**By hand, on Windows**

- NVIDIA first, on Shane's PC, then the Radeon graphics in its processor. Intel waits for a volunteer
- What recording costs a game, with [PresentMon](https://github.com/GameTechDev/PresentMon): average, 1% lows, delay, and whether Windows still shows the game directly. Not
  recording, by window, by screen, and beside a share; at 60 and 240 fps; on the NVIDIA card and on the Radeon graphics
- Two hours in one go: sound still in step, memory steady
- Exclusive full screen: DirectX 9, 11 and 12, with full screen optimizations off, another resolution than the desktop, and Alt+Tab
- Sleep, a locked screen, a headset unplugged, a screen turned off, the drive unplugged
- An HDR screen, a wide one, and two with different scaling

## Risks

| Risk | Likelihood | What we do |
| --- | --- | --- |
| Deleting something someone wanted | Medium | Strict rules for what may go, a lock on each session, and a message each time |
| Voices recorded twice, or not at all | High | Capture by program on a shared device. A level meter for each stream on the Sound page |
| A game isn't noticed, or something that isn't one is | High | Add or turn off by hand, one press each. Full screen always works |
| A game in exclusive full screen still records black | Low | It switches to the screen by itself, and says so if that's black too |
| Something over the game is recorded with it | Medium | Only in exclusive full screen, and the Games page says so |
| Recording slows games down | Medium | A limit, measured in step 1. If the screen costs too much, OBS's game capture becomes the choice per game |
| A viewer can't play HEVC or AV1 | High, if chosen | H.264 is the default, and the choice says what it means |
| An anti-cheat objects to window capture | Low | Nothing is put into the game. Test with FACEIT and Easy Anti-Cheat running |
| Clips fill the server | Medium | Clips have their own, smaller quality. The server's limits hold, and the queue waits |
| The FFmpeg build is taken down | Low | Its hash is built in, so any copy will do. Keep one in our own release |
| A new OBS changes its outputs | Medium | The version is pinned already |

## Sources

Read on 2026-12-28: this repository; the `fireshare` branch above; [OBS 33.0.3](https://github.com/obsproject/obs-studio/tree/33.0.3)'s
`mp4-output.c`, `obs-ffmpeg-mux.c`, `win-wasapi.cpp`, `noise-suppress-filter.c` and the contents of its release;
[Gyan's FFmpeg 9.1](https://github.com/GyanD/codexffmpeg/releases/tag/9.1);
[NVIDIA's app](https://www.nvidia.com/en-us/geforce/news/nvidia-app-download-and-features/);
[Windows' device roles](https://learn.microsoft.com/windows/win32/coreaudio/using-the-communication-device);
[desktop duplication](https://learn.microsoft.com/en-us/windows/win32/direct3ddxgi/desktop-dup-api);
[full screen optimizations](https://devblogs.microsoft.com/directx/demystifying-full-screen-optimizations/); OBS's `duplicator-monitor-capture.c`, `d3d11-duplicator.cpp`,
`winrt-capture.cpp`, `nvenc.c` and `compatibility.json`;
[NVIDIA on its encoder](https://docs.nvidia.com/video-technologies/video-codec-sdk/12.2/nvenc-application-note/index.html).

Not checked by running anything: window and screen capture in each game, how Windows reports exclusive full screen, which formats the app's
own player can play, sound by program for each voice chat, and what recording costs in frames.

## Where the build stands (2026-12-29)

Everything in steps 1 to 6 is written: the recorder (`crates/share/src/record.rs`), the core (`crates/core/src/capture`), the pages
(`ui/src/CapturePages.tsx`, `CaptureSettings.tsx`, `ClipEditor.tsx`), the hotkeys, tray, note and notification (`src-tauri/src/keys.rs`, `note.rs`,
`windows.rs`), and the server's part (branch `feat/app-capture` of fireshare).

**Tried, on Windows 11 with an NVIDIA card and a stand-in game**

- The pages beside the mocks, at 1280 × 900
- Recording at launch, by key, the full screen, and instant replay only. In a window and in exclusive full screen, where the note stays away
- The hotkeys, and the note: it never took the keyboard from the game
- Quitting while it records: the file is finished
- A drive that runs full in the middle: it stops, saves, and says so
- A clip from the editor and one from the replay key, uploaded to a test server, and clips posted in a chat
- Windows' own hotkeys, with made-up key presses: once for each press, also while held, and with Shift
- Each rate control, with H.264, HEVC, AV1 and the processor
- HDR on an HDR screen, with a window of known brightnesses: 50 to 1000 nits came back within 1%. Turned into normal colours while recording and
  in clips, paper (203 nits) comes out at 75% and 85%, and highlights stay apart
- Unpacking the real OBS and FFmpeg releases, from copies on the PC
- All tests, clippy and `build.ps1`

**Not tried yet**

- The hotkeys in a game that runs as administrator. Made-up key presses don't reach one, so it takes a real keyboard
- A real game, and one with anti-cheat. What recording costs there decides whether the limit above can be met
- A microphone, the communication device and friends' voices in a recording
- Sharing a screen beside a recording
- HEVC and AV1 in the app's own player
- AMD and Intel cards, more than one screen
- A real HDR game, and one that has the screen to itself in HDR
- Hours in one go, sleep, a drive or headset unplugged
- Windows' notification for a full drive. It needs the installed app's shortcut, so it can't be seen in a development build
- The red dot on the tray icon, by eye
- The two downloads from GitHub, through the app
- The installed app: only the installer was built
