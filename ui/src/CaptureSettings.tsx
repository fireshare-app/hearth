// Game capture's settings, a page for each.
import { type KeyboardEvent, type MouseEvent, type ReactNode, useEffect, useRef, useState } from 'react'
import type { Chime } from '../voice/messages'
import { call, failure, host, type KeyHelper, media } from './bridge'
import { Info, type Screen, useFacts, useScreens, when } from './CapturePages'
import { amount, type Begin, type CapPage, type CapSettings, clipMbps, type Codec, type FolderRule, type Keys, lately, openCapture, type Rate, saveCapture, sessionMbps, type Track, useCapture } from './capture'
import { GameSelect } from './GamePicker'
import { Icon } from './icons'
import { isOn } from './sounds'
import { ask, complain, note, saveSettings, useStore } from './store'
import type { Game, Server, Tag } from './types'
import { Button, colorOf, cx, IconButton, Modal, pathOf, Select, useLoad } from './ui'
import { playSound } from './voice'

const save = (change: Partial<CapSettings>) => void saveCapture(change)
const Page = ({ title, children }: { title: string; children: ReactNode }) => <div className="cap-scroll settle"><div className="cap-settings"><h1>{title}</h1>{children}</div></div>
const Row = ({ title, hint, children, className }: { title: string; hint?: ReactNode; children: ReactNode; className?: string }) => <div className={cx('cap-row w190', className)}><div className="grow"><b>{title}</b>{hint && <small>{hint}</small>}</div>{children}</div>
const Switch = ({ title, hint, on, onChange, disabled }: { title: string; hint?: ReactNode; on: boolean; onChange: (on: boolean) => void; disabled?: boolean }) => (
  <label className="cap-row"><span className="grow"><b>{title}</b>{hint && <small>{hint}</small>}</span><input type="checkbox" checked={on} disabled={disabled} onChange={(e) => onChange(e.target.checked)} /></label>
)
export const Choice = ({ name, about, on, onPick, disabled }: { name: string; about: string; on: boolean; onPick: () => void; disabled?: boolean }) => <button type="button" className="cap-choice" aria-pressed={on} disabled={disabled} onClick={onPick}><b>{name}</b><small>{about}</small></button>
const choose = <T extends string | number>(...o: [T, string][]) => o.map(([value, name]) => ({ value, name }))
/** One that is set by hand, or from before, is on the list too. */
const withNow = (list: { value: number; name: string }[], now: number, name: string) => (list.some((o) => o.value === now) ? list : [...list, { value: now, name }].sort((a, b) => b.value - a.value))

// ---- quality --------------------------------------------------------------------------------------

const CODECS: [Codec, string, string][] = [
  ['h264', 'H.264', 'Plays in every browser'],
  ['hevc', 'HEVC (H.265)', 'Sharper at the same size. Firefox and older PCs often can\'t play it'],
  ['av1', 'AV1', 'Sharpest at the same size. Can stutter on older PCs and phones'],
]
type Formats = { codecs: Codec[]; processor: boolean }
/** As wide as graphics cards make H.264. */
const WIDEST = 4096
/** The size a screen is recorded in, as the core has it (`fit_codec`). */
function sizeOf({ width, height }: Screen, most: number, codec: Codec): [number, number] {
  const by = Math.min(1, most / height, Math.sqrt(most * most * 16 / 9 / (width * height)))
  const [w, h] = [width, height].map((n) => Math.round(n * by / 2) * 2)
  return codec === 'h264' && w > WIDEST ? [WIDEST, Math.round(h * WIDEST / w / 2) * 2] : [w, h]
}
const PRESETS: [string, number, number, number][] = [['Small files', 1080, 30, 10], ['Balanced', 1080, 60, 20], ['High', 1440, 60, 40], ['Best', 2160, 60, 80]]
const CLIP_PRESETS: [string, number, number, number][] = [['Small', 720, 30, 5], ['Balanced', 1080, 60, 12], ['High', 1440, 60, 25]]

const RATES: [Rate, string, string][] = [
  ['vbr', 'VBR (variable bitrate)', 'More for busy scenes, less for quiet ones'],
  ['cbr', 'CBR (constant bitrate)', 'Always the same, so you know the size of every file'],
  ['cqp', 'CQP (constant quality)', 'Always as sharp, whatever that takes. Busy games can make very large files'],
]
const LEVELS = choose([16, '16 (nearly perfect)'], [18, '18 (very high)'], [20, '20 (high)'], [23, '23 (balanced)'], [26, '26 (smaller)'], [30, '30 (small files)'])
const levels = (now: number) => (LEVELS.some((o) => o.value === now) ? LEVELS : [...LEVELS, { value: now, name: `${now}` }].sort((a, b) => a.value - b.value))

const isSession = (s: CapSettings, [, height, fps, mbps]: typeof PRESETS[number]) => s.height === height && s.fps === fps && s.mbps === mbps
const isClip = (s: CapSettings, [, height, fps, mbps]: typeof PRESETS[number]) => s.clip_height === height && s.clip_fps === fps && s.clip_mbps === mbps

/** A slider that is saved once it's let go, and shows where it is until then. */
function Slider({ value, onDone, ...rest }: { value: number; onDone: (n: number) => void; min: number; max: number; step?: number; 'aria-label': string; unit: string }) {
  const { unit, ...input } = rest
  const [now, setNow] = useState<number | null>(null)
  const timer = useRef(0)
  const shown = now ?? value
  useEffect(() => { setNow(null) }, [value])
  return <><input type="range" {...input} value={shown} onChange={(e) => { const n = +e.target.value; setNow(n); clearTimeout(timer.current); timer.current = window.setTimeout(() => onDone(n), 250) }} /><b>{shown}{unit}</b></>
}

/** H.264 would make the recording smaller than the other formats do. */
function TooWide({ screen, height, wider, onPick, onClose }: { screen: Screen; height: number; wider: ('hevc' | 'av1')[]; onPick: (codec: Codec) => void; onClose: () => void }) {
  const size = (codec: Codec) => sizeOf(screen, height, codec).join(' × ')
  const names = { hevc: 'HEVC', av1: 'AV1' }
  return (
    <Modal title="Your screen is too wide for H.264" onClose={onClose}
      about={`H.264 videos can't be wider than ${WIDEST} pixels, so your ${screen.width} × ${screen.height} screen would be recorded at ${size('h264')}. ${wider.map((c) => names[c]).join(' and ')} can record it sharper, at ${size('hevc')}, but ${wider.length > 1 ? 'don\'t' : 'doesn\'t'} play on every PC or in every browser.`}>
      <footer><Button onClick={() => onPick('h264')}>Use H.264 anyway</Button>{wider.map((c, i) => <Button key={c} look={i ? 'plain' : 'main'} data-first={i ? undefined : ''} onClick={() => onPick(c)}>Use {names[c]}</Button>)}</footer>
    </Modal>
  )
}

export function QualityPage({ s, of }: { s: CapSettings; of: CapPage }) {
  const ready = useCapture((c) => !!c.now?.ready)
  const { data: can } = useLoad(() => (ready ? call<Formats>('capture_formats') : Promise.resolve(null)), [ready], 'capture/formats')
  const { data: disk } = useLoad(() => call<Storage>('capture_storage'), [])
  const offers = CODECS.map(([value, name]) => ({ value, name: can && !can.codecs.includes(value) && !(value === 'h264' && can.processor) ? `${name}, not on this PC` : name }))
  const missing = (c: Codec) => !!can && !can.codecs.includes(c)
  const screens = useScreens(ready)
  const wider = (['hevc', 'av1'] as const).filter((c) => !missing(c))
  const tooWide = ({ codec, height }: Pick<CapSettings, 'codec' | 'height'>) => (codec === 'h264' ? screens?.find((x) => sizeOf(x, height, 'hevc')[0] > WIDEST) : undefined)
  const [asked, setAsked] = useState<{ change: Partial<CapSettings>; height: number; screen: Screen } | null>(null)
  /** Asks first when a screen is too wide for H.264 from now on, and another format would do better. */
  const saveSession = (change: Partial<CapSettings>) => {
    const next = { ...s, ...change }
    const screen = tooWide(next)
    if (screen && !tooWide(s) && wider.length) setAsked({ change, height: next.height, screen })
    else save(change)
  }
  const pick = (k: 'codec' | 'clip_codec') => (c: Codec) => {
    // Clips can fall back to the processor. A session made there would slow the game down.
    if (k === 'codec' && missing(c) && c !== 'h264') return note('This PC\'s graphics card can\'t make that one.', true)
    saveSession({ [k]: c, ...(k === 'codec' && (c !== 'h264' ? { processor: false } : { hdr: false })) })
  }
  const usual = sessionMbps(s)
  const perMinute = usual * 60 / 8 * 1e6
  const cm = clipMbps(s)
  const ownClips = s.clip_custom || s.clip_constant || !CLIP_PRESETS.some((p) => isClip(s, p))
  const own = s.custom || s.rate !== 'vbr' || s.most > 0 || !PRESETS.some((p) => isSession(s, p))
  const keepHdr = (hdr: boolean) => {
    if (!hdr || s.codec !== 'h264') return save({ hdr })
    // H.264 can't hold it. HEVC plays in more places than AV1.
    const codec = (['hevc', 'av1'] as const).find((c) => !missing(c))
    if (!codec) return note('HDR needs HEVC or AV1, and this PC\'s graphics card can\'t make those.', true)
    save({ hdr, codec, processor: false })
    note(`The video format is ${codec === 'hevc' ? 'HEVC' : 'AV1'} now. H.264 can't hold HDR.`)
  }
  const tab = (p: CapPage, name: string) => <button type="button" aria-pressed={of === p} onClick={() => openCapture(p)}>{name}</button>
  return (
    <Page title="Quality">
      {asked && <TooWide {...asked} wider={wider} onClose={() => setAsked(null)} onPick={(codec) => { save(codec === 'h264' ? asked.change : { ...asked.change, codec, hdr: s.hdr, processor: false }); setAsked(null) }} />}
      <div role="group" aria-label="Quality of" className="cap-tabs">{tab('qsession', 'Full sessions')}{tab('qclip', 'Clips')}</div>
      {of === 'qsession' ? <>
        <div className="cap-choices five">
          {PRESETS.map((p) => <Choice key={p[0]} name={p[0]} about={`${p[1]}p, ${p[2]} fps`} on={!own && isSession(s, p)} onPick={() => saveSession({ height: p[1], fps: p[2], mbps: p[3], custom: false, rate: 'vbr', most: 0 })} />)}
          <Choice name="Custom" about="Set it yourself" on={own} onPick={() => save({ custom: true })} />
        </div>
        {own && <div className="cap-card">
          <Row title="Resolution" hint="A game that runs at less is recorded as it is"><Select label="Resolution" value={s.height} onChange={(height) => saveSession({ height })} options={withNow(choose([2160, '2160p (4K)'], [1440, '1440p'], [1080, '1080p'], [720, '720p']), s.height, `${s.height}p`)} /></Row>
          <Row title="Frame rate" hint="120 fps is for slow motion"><Select label="Frame rate" value={s.fps} onChange={(fps) => save({ fps })} options={withNow(choose([30, '30 fps'], [60, '60 fps'], [120, '120 fps']), s.fps, `${s.fps} fps`)} /></Row>
          <Row title="Rate control" className="long" hint={RATES.find((r) => r[0] === s.rate)![2]}><Select label="Rate control" value={s.rate} onChange={(rate) => save({ rate })} options={choose(...RATES.map(([v, n]) => [v, n] as [Rate, string]))} /></Row>
          {s.rate === 'cqp'
            ? <Row title="Quality" hint="Lower is sharper, and larger"><Select label="Quality level" value={s.level} onChange={(level) => save({ level })} options={levels(s.level)} /></Row>
            : <Row title="Bitrate" hint={s.rate === 'vbr' ? 'What it takes on average. More keeps fast scenes sharp' : 'More keeps fast scenes sharp'} className="slide"><Slider aria-label="Bitrate" min={5} max={120} step={5} value={s.mbps} unit=" Mbps" onDone={(mbps) => save({ mbps })} /></Row>}
          {s.rate === 'vbr' && <Row title="Highest bitrate" hint="The most the busiest scenes may take" className="slide"><Slider aria-label="Highest bitrate" min={s.mbps} max={200} step={5} value={s.most || Math.round(s.mbps * 1.5)} unit=" Mbps" onDone={(most) => save({ most })} /></Row>}
        </div>}
        <div className="cap-card">
          <Row title="Video format" hint={CODECS.find((c) => c[0] === s.codec)![2]}><Select label="Video format" value={s.codec} onChange={pick('codec')} options={offers} /></Row>
          <Row title="Made by" hint={s.codec !== 'h264' ? 'The processor is too slow for this one while you play' : s.processor ? 'Takes speed from the game. Only for a PC whose graphics card can\'t do it.' : missing('h264') ? 'This PC\'s graphics card can\'t. Choose the processor.' : 'The graphics card does the work, so the game keeps its frame rate'}>
            <Select label="Made by" value={s.processor ? 1 : 0} onChange={(v) => save({ processor: v === 1 })} options={s.codec === 'h264' ? choose([0, 'Graphics card'], [1, 'Processor']) : choose([0, 'Graphics card'])} /></Row>
          <Switch title="Record in HDR" hint="Keeps the brightness and colors of an HDR game, but can look washed out on screens without HDR. Off, HDR is turned into normal colors." on={s.hdr} onChange={keepHdr} />
        </div>
        <Info>{s.rate === 'cqp'
          ? `Often around ${amount(perMinute)} a minute, or ${amount(perMinute * 60)} an hour. How much it really is depends on the game.`
          : `About ${amount(perMinute)} a minute, or ${amount(perMinute * 60)} an hour.`}{disk?.free != null && ` ${disk.drive} has room for ${s.rate === 'cqp' ? 'about ' : ''}${Math.floor(disk.free / (perMinute * 60))} hours.`}</Info>
        <h2>Instant replay</h2>
        <div className="cap-card">
          <Switch title="Keep the last moments ready" hint={s.keys.clip ? `Press ${s.keys.clip} after something good happens, and it's saved as a clip` : 'Choose keys for it under Hotkeys, to save them as a clip'} on={s.replay_on} onChange={(replay_on) => save({ replay_on })} />
          <Row title="How much to keep" hint={`Uses about ${amount(s.replay * usual / 8 * 1e6)} of memory while you play`}><Select label="How much to keep" value={s.replay} onChange={(replay) => save({ replay })} options={withNow(choose([15, '15 seconds'], [30, '30 seconds'], [60, '1 minute'], [120, '2 minutes'], [300, '5 minutes']), s.replay, `${s.replay} seconds`)} /></Row>
        </div>
      </> : <>
        <div className="cap-choices"><Choice name="Their own quality" about="Smaller files that upload faster" on={!s.clip_same} onPick={() => save({ clip_same: false })} /><Choice name="Same as the session" about="The sharpest, and the quickest to save if you only cut it" on={s.clip_same} onPick={() => save({ clip_same: true })} /></div>
        {!s.clip_same && <>
          <div className="cap-choices four">
            {CLIP_PRESETS.map((p) => <Choice key={p[0]} name={p[0]} about={`${p[1]}p, ${p[2]} fps`} on={!ownClips && isClip(s, p)} onPick={() => save({ clip_height: p[1], clip_fps: p[2], clip_mbps: p[3], clip_custom: false, clip_constant: false, clip_processor: false, clip_speed: 'medium', clip_sound: 192 })} />)}
            <Choice name="Custom" about="Set it yourself" on={ownClips} onPick={() => save({ clip_custom: true })} />
          </div>
          {ownClips && <div className="cap-card">
            <Row title="Resolution" hint="Never made bigger than the session was"><Select label="Resolution of clips" value={s.clip_height} onChange={(clip_height) => save({ clip_height })} options={withNow(choose([2160, '2160p (4K)'], [1440, '1440p'], [1080, '1080p'], [720, '720p'], [480, '480p']), s.clip_height, `${s.clip_height}p`)} /></Row>
            <Row title="Frame rate" hint="30 fps makes smaller files, 60 fps looks smoother"><Select label="Frame rate of clips" value={s.clip_fps} onChange={(clip_fps) => save({ clip_fps })} options={withNow(choose([30, '30 fps'], [60, '60 fps'], [120, '120 fps']), s.clip_fps, `${s.clip_fps} fps`)} /></Row>
            <Row title="Rate control" className="long" hint={s.clip_constant ? 'Every clip as sharp, whatever size that takes' : 'You know the size of a clip by its length'}><Select label="Rate control of clips" value={s.clip_constant ? 1 : 0} onChange={(v) => save({ clip_constant: v === 1 })} options={choose([1, 'CRF (constant quality)'], [0, 'VBR (variable bitrate)'])} /></Row>
            {s.clip_constant
              ? <Row title="Quality" hint="Lower is sharper, and larger"><Select label="Quality level of clips" value={s.clip_level} onChange={(clip_level) => save({ clip_level })} options={levels(s.clip_level)} /></Row>
              : <Row title="Bitrate" hint="Decides the file size more than anything else" className="slide"><Slider aria-label="Bitrate of clips" min={2} max={80} step={1} value={s.clip_mbps} unit=" Mbps" onDone={(clip_mbps) => save({ clip_mbps })} /></Row>}
            <Row title="Made by" hint={s.clip_processor ? 'Slower, with a little more quality in the same size' : 'The quickest. The processor takes over where it can\'t'}><Select label="Clips made by" value={s.clip_processor ? 1 : 0} onChange={(v) => save({ clip_processor: v === 1 })} options={choose([0, 'Graphics card'], [1, 'Processor'])} /></Row>
            <Row title="Preset" hint="Slower gets more out of the same size, and takes longer to save"><Select label="Preset of clips" value={s.clip_speed} onChange={(clip_speed) => save({ clip_speed })} options={choose<CapSettings['clip_speed']>(['fast', 'Fast'], ['medium', 'Medium'], ['slow', 'Slow'])} /></Row>
            <Row title="Sound quality"><Select label="Sound quality of clips" value={s.clip_sound} onChange={(clip_sound) => save({ clip_sound })} options={withNow(choose([320, '320 kbps (highest)'], [256, '256 kbps (very high)'], [192, '192 kbps (high)'], [128, '128 kbps (normal)']), s.clip_sound, `${s.clip_sound} kbps`)} /></Row>
          </div>}
          <div className="cap-card">
            <Row title="Video format" hint={CODECS.find((c) => c[0] === s.clip_codec)![2]}><Select label="Video format of clips" value={s.clip_codec} onChange={pick('clip_codec')} options={choose(...CODECS.map(([v, n]) => [v, n] as [Codec, string]))} /></Row>
            <Switch title="Also for instant replays" hint="Off, they're saved as they were recorded, without a wait" on={s.clip_replays} onChange={(clip_replays) => save({ clip_replays })} />
          </div>
        </>}
        <Info>A 30 second clip is {(s.clip_same ? s.rate === 'cqp' : s.clip_constant) ? 'often around' : 'about'} {amount(30 * cm / 8 * 1e6)}.{cm < usual && ` At the session's quality it would be ${amount(30 * usual / 8 * 1e6)}.`}{s.clip_same && s.codec !== 'h264' && ` Clips are ${s.codec === 'hevc' ? 'HEVC' : 'AV1'} too, which not every browser plays.`}{s.hdr && (s.clip_same ? ' One you only cut stays HDR.' : ' Clips of HDR sessions get normal colors, so they look right everywhere.')} You can pick another quality for a single clip when you save it.</Info>
      </>}
    </Page>
  )
}

// ---- games ----------------------------------------------------------------------------------------

type Known = { name: string; played: number | null; rule: Begin | null; added: boolean }
const plain = (name: string) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')

/** A game's icon from the server, or its first letters where there is none or it doesn't load. */
export function Short({ server, name, icon }: { server: string; name: string; icon?: string | null }) {
  const [bad, setBad] = useState<string | null>(null)
  const good = icon && bad !== icon
  return (
    <span aria-hidden="true" className="cap-short" style={{ background: good ? undefined : colorOf(name) }}>
      {good ? <img src={media(server, pathOf(icon))} alt="" loading="lazy" onError={() => setBad(icon)} /> : name.split(/\s+/).map((w) => w[0]).join('').slice(0, 2).toUpperCase()}
    </span>
  )
}

export function GamesPage({ s, home }: { s: CapSettings; home: Server }) {
  const [all, setAll] = useState(false)
  const { data: found, reload } = useLoad(() => call<Known[]>('capture_games'), [s.rules, s.added.length])
  const { data: theirs } = useLoad(() => (home.signed_in ? ask<Game[]>(home.id, '/api/games') : Promise.resolve([])), [home.id], `${home.id}/games`)
  const add = async () => { try { if (await host.addGame()) { note('It\'s on the list. Recording follows the rule you give it.'); const now = await call<CapSettings>('capture_settings'); await saveCapture({ added: now.added }); reload() } } catch (e) { complain(e) } }
  const rule = (name: string, to: Begin | 'same') => { const { [name]: _, ...rest } = s.rules; save({ rules: to === 'same' ? rest : { ...rest, [name]: to } }) }
  const start = (v: Begin, name: string, about: string) => <Choice name={name} about={about} on={s.start === v} onPick={() => save({ start: v })} />
  const shown = found && (all ? found : found.slice(0, 12))
  return (
    <Page title="Games">
      <h2>When a game starts</h2>
      <div className="cap-choices">{start('all', 'Record the full session', 'From start to end, with instant replay as well')}{start('replay', 'Instant replay only', 'Nothing is saved until you press the key')}{start('none', 'Do nothing', 'You start it yourself')}</div>
      {s.start !== 'none' && <Info>If you stop it yourself, it starts again when you leave the game and come back to it.</Info>}
      <div className="cap-title"><h2>Games found on this PC</h2><small>Names and covers from {home.name}</small><button type="button" className="small-button" onClick={() => void add()}>Add a game</button></div>
      {found && !found.length ? <Info>None yet. Games from Steam, Epic, GOG and Xbox are found by themselves, and you can add any other.</Info> : (
        <div className="cap-card">
          {shown?.map((g) => {
            const cover = theirs?.find((t) => plain(t.name) === plain(g.name))?.icon_url
            return (
              <div key={g.name} className="cap-row w210">
                <Short server={home.id} name={g.name} icon={cover} />
                <div className="grow"><b>{g.name}</b><small>{g.played ? `Last played ${when(g.played, false).replace(/^(Today|Yesterday)$/, (d) => d.toLowerCase())}` : g.added ? 'Added by you' : 'Installed'}</small></div>
                <Select label={`What to do in ${g.name}`} value={g.rule ?? 'same'} onChange={(v) => rule(g.name, v)} options={choose<Begin | 'same'>(['same', 'As set above'], ['all', 'Record the session'], ['replay', 'Instant replay only'], ['none', 'Never record'])} />
                {g.added && <IconButton icon="close" size={16} label={`Take ${g.name} off the list`} onClick={() => save({ added: s.added.filter((x) => x.name !== g.name) })} />}
              </div>
            )
          })}
        </div>
      )}
      {found && found.length > 12 && !all && <div><button type="button" className="link-button" onClick={() => setAll(true)}>Show all {found.length}</button></div>}
      <h2 className="gap">Exclusive full screen</h2>
      <div className="cap-card"><Switch title="Record the screen while a game has it to itself" hint="Switches by itself, and only while the game is in front. Chat overlays on top of the game are recorded too." on={s.exclusive} onChange={(exclusive) => save({ exclusive })} /></div>
      <Info>Windowed, borderless and full screen all work. Nothing is added to the game, because some anti-cheats block programs that do that.</Info>
    </Page>
  )
}

// ---- uploads --------------------------------------------------------------------------------------

const NO_RULE: FolderRule = { game: null, clips: null, sessions: null, to: null, remote: null, tags: [] }
const counted = (n: number, what: string) => `${n} ${what}${n === 1 ? '' : 's'}`

export function UploadsPage({ s, home }: { s: CapSettings; home: Server }) {
  const servers = useStore((x) => x.servers)
  const items = useCapture((c) => c.items)
  const [more, setMore] = useState<string | null>(null)
  const { data: games } = useLoad(() => (home.signed_in ? ask<Game[]>(home.id, '/api/games') : Promise.resolve([])), [home.id], `${home.id}/games`)
  const { covers } = useFacts(home)
  const others = servers.filter((x) => x.id !== home.id)
  const folders = [...new Set(items.map((i) => i.folder))].sort((a, b) => Number(a === 'Desktop') - Number(b === 'Desktop'))
  const names = (games ?? []).map((g) => g.name)
  const put = (folder: string, change: Partial<FolderRule>) => save({ folders: { ...s.folders, [folder]: { ...NO_RULE, ...s.folders[folder], ...change } } })
  return (
    <Page title="Uploads">
      <div className="cap-card">
        <Row title="Upload to" hint="You can pick another for a single game below, or as you save a clip" className="w210"><Select label="Upload to" value={s.upload_to ?? home.id} onChange={(id) => save({ upload_to: id === home.id ? null : id })} options={[{ value: home.id, name: `Home, ${home.name}` }, ...others.map((x) => ({ value: x.id, name: x.name }))]} /></Row>
        <Switch title="Upload clips automatically" hint="As soon as one is saved" on={s.up_clips} onChange={(up_clips) => save({ up_clips })} />
        <Switch title="Upload full sessions automatically" hint={`Big files: at your quality, an hour is about ${amount(sessionMbps(s) * 3600 / 8 * 1e6)}`} on={s.up_sessions} onChange={(up_sessions) => save({ up_sessions })} />
        <Switch title="Auto-sort into game folders" hint="Each game gets its own folder on the server. A Fireshare folder you name below comes first." on={s.game_folders} onChange={(game_folders) => save({ game_folders })} />
        <Row title="Who can see them" hint="You can pick another for each clip, and change it later" className="w210"><Select label="Who can see them" value={s.private ? 1 : 0} onChange={(v) => save({ private: v === 1 })} options={choose([0, 'Public'], [1, 'Private'])} /></Row>
        <Row title="While you play" hint="So uploads don't slow your game's connection" className="w210"><Select label="Uploads while you play" value={s.playing} onChange={(playing) => save({ playing })} options={choose<CapSettings['playing']>(['wait', 'Wait until you tab out'], ['slow', 'Slow down'], ['carry_on', 'Carry on'])} /></Row>
      </div>
      <div className="gap"><h2>Folders and games</h2><p style={{ margin: '3px 0 0', fontSize: 13 }} className="dim">Each folder in sessions and clips is matched with the game of that name on {home.name}, your home server. Pick the game yourself where it goes by another name.</p></div>
      {!folders.length && <Info>There are no folders yet. They're made as you record.</Info>}
      {folders.length > 0 && <div className="cap-card">
        {folders.map((folder) => {
          const rule = { ...NO_RULE, ...s.folders[folder] }
          const here = items.filter((i) => i.folder === folder)
          const clips = here.filter((i) => i.kind === 'clip').length, sessions = here.length - clips
          const holds = [clips && counted(clips, 'clip'), sessions && counted(sessions, 'session')].filter(Boolean).join(', ')
          const matched = names.find((n) => plain(n) === plain(here[0]?.game ?? folder)) ?? null
          const stuck = here.some((i) => i.send?.code === 'game')
          const wants = folder !== 'Desktop' && rule.game === null && !matched
          const about = stuck && rule.game === null ? `${holds}. No game has this name, so its uploads wait.` : wants && games ? `${holds}. ${covers === false ? `Not on ${home.name}, so uploads go without a game.` : `Not on ${home.name} yet. It's looked up with the first upload.`}` : holds
          const value = rule.game === null ? (folder === 'Desktop' ? '' : matched ?? '?') : rule.game
          const open = more === folder
          // It goes by its name, as it may be another server's that has it.
          const game = value && value !== '?' ? games?.find((g) => g.name === value) ?? { steamgriddb_id: 0, name: value } : null
          return (
            <div key={folder} className="under">
              <div className={cx('cap-row cap-folder w210', stuck && rule.game === null && 'warm')}><span className={stuck && rule.game === null ? 'warm' : 'dim'}><Icon name="folder" size={20} /></span><div className="grow"><b>{folder}</b><small>{about}</small></div>
                <GameSelect server={home.id} label={`Game for the folder ${folder}`} games={games} value={game} none="No game" empty={value === '?' ? (stuck ? 'Pick a game' : here[0]?.game ?? folder) : undefined} onChange={(g) => put(folder, { game: g?.name ?? '' })} />
                <IconButton icon="sliders" label={`More for the folder ${folder}`} title="More for this folder" aria-expanded={open} onClick={() => setMore(open ? null : folder)} /></div>
              {open && <MoreOf rule={rule} sorted={s.game_folders && value !== ''} home={home} servers={servers} onChange={(change) => put(folder, change)} />}
            </div>
          )
        })}
      </div>}
    </Page>
  )
}

const asSet = (v: boolean | null) => (v === null ? 'set' : v ? 'yes' : 'no')
function MoreOf({ rule, sorted, home, servers, onChange }: { rule: FolderRule; sorted: boolean; home: Server; servers: Server[]; onChange: (c: Partial<FolderRule>) => void }) {
  const [adding, setAdding] = useState(false)
  const [remote, setRemote] = useState(rule.remote ?? '')
  const at = rule.to && servers.some((x) => x.id === rule.to) ? rule.to : home.id
  const { data: tags } = useLoad(() => ask<Tag[]>(at, '/api/tags').catch(() => []), [at])
  const three = (label: string, k: 'clips' | 'sessions') => <label className="cap-field">{label}<Select value={asSet(rule[k])} onChange={(v) => onChange({ [k]: v === 'set' ? null : v === 'yes' })} options={choose(['set', 'As set above'], ['yes', 'Always upload'], ['no', 'Never upload'])} /></label>
  const left = (tags ?? []).filter((t) => !rule.tags.includes(t.name))
  return (
    <div className="cap-more">
      {three('Clips', 'clips')}{three('Full sessions', 'sessions')}
      <label className="cap-field">Upload to<Select value={rule.to ?? ''} onChange={(v) => onChange({ to: v || null })} options={[{ value: '', name: 'As set above' }, ...servers.map((x) => ({ value: x.id, name: x.name }))]} /></label>
      <label className="cap-field">Fireshare folder<input type="text" className="mono" maxLength={200} placeholder={sorted ? 'Named after the game' : 'The server\'s own'} value={remote} onChange={(e) => setRemote(e.target.value)} onBlur={() => { if (remote.trim() !== (rule.remote ?? '')) onChange({ remote: remote.trim() || null }) }} /></label>
      <div className="cap-field">Tags<div className="cap-tags">
        {rule.tags.map((t) => <span key={t}>{t}<button type="button" aria-label={`Take off ${t}`} onClick={() => onChange({ tags: rule.tags.filter((x) => x !== t) })}><Icon name="close" size={12} /></button></span>)}
        {adding ? <Select label="Tag to add" value="" onChange={(t) => { setAdding(false); if (t) onChange({ tags: [...rule.tags, t] }) }} options={[{ value: '', name: left.length ? 'Which tag?' : 'No other tags there' }, ...left.map((t) => ({ value: t.name, name: t.name }))]} /> : <button type="button" className="add" onClick={() => setAdding(true)}>Add a tag</button>}
      </div></div>
    </div>
  )
}

// ---- storage --------------------------------------------------------------------------------------

type Storage = { folder: string; drive: string; free: number | null; total: number | null; sessions: number; clips: number }

export function StoragePage({ s }: { s: CapSettings }) {
  const items = useCapture((c) => c.items)
  const { data: d, reload } = useLoad(() => call<Storage>('capture_storage'), [items])
  const change = async () => { try { if (await host.pickRecordingsFolder()) { reload(); note('New recordings go there. What\'s in the old folder stays in it.') } } catch (e) { complain(e) } }
  const used = d ? d.sessions + d.clips : 0
  const most = s.limit * 1e9
  const whole = Math.max(s.limit ? most : used + (d?.free ?? 0), 1)
  const tree = (['session', 'clip'] as const).flatMap((kind) => {
    const of = items.filter((i) => i.kind === kind)
    const folders = [...new Set(of.map((i) => i.folder))]
    return [
      { depth: 0, name: kind === 'session' ? 'sessions' : 'clips', about: d ? amount(kind === 'session' ? d.sessions : d.clips) : '', file: false },
      ...folders.slice(0, 2).flatMap((folder, n) => [{ depth: 1, name: folder, about: '', file: false }, ...(n === 0 ? of.filter((i) => i.folder === folder).slice(0, 1).map((i) => ({ depth: 2, name: i.file, about: amount(i.size), file: true })) : [])]),
    ]
  })
  return (
    <Page title="Storage">
      <h2>Recordings folder</h2>
      <div className="cap-card">
        <div className="cap-row"><span className="dim"><Icon name="folder" size={20} /></span><div className="grow"><b className="selectable">{d?.folder ?? '…'}</b><small>{d?.free != null ? `${amount(d.free)} free on this drive` : d ? 'This drive isn\'t here' : ''}</small></div><button type="button" className="plain-button" onClick={() => void host.openRecordings('', '').catch(complain)}>Open</button><button type="button" className="plain-button" onClick={() => void change()}>Change folder</button></div>
        <ul aria-label="What the folder holds" className="cap-tree under">{tree.map((n, i) => <li key={i} className={cx(n.file && 'file')} style={{ paddingLeft: n.depth * 24 }}><Icon name={n.file ? 'video' : 'folder'} size={16} /><span>{n.name}</span><small>{n.about}</small></li>)}</ul>
      </div>
      <Info>Every game gets a folder of its own name in both. Recordings of the full screen go in one called Desktop.</Info>
      <h2>Space</h2>
      <div className="cap-card">
        <div className="cap-row cap-used">
          <div><b>{amount(used)} used{s.limit > 0 && ` of ${amount(most)}`}</b><small>{s.limit > 0 ? `${amount(Math.max(0, most - used))} left` : d?.free != null ? `${amount(d.free)} free` : ''}</small></div>
          <div role="img" className="bar" aria-label={d ? `Sessions ${amount(d.sessions)}, clips ${amount(d.clips)}` : ''}>{!!d?.sessions && <span style={{ width: `${Math.min(100, (d.sessions / whole) * 100)}%`, background: '#2f8bf0' }} />}{!!d?.clips && <span style={{ width: `${Math.min(100, (d.clips / whole) * 100)}%`, background: '#ffb545' }} />}</div>
          <div className="key"><span><i style={{ background: '#2f8bf0' }} />Sessions, {amount(d?.sessions ?? 0)}</span><span><i style={{ background: '#ffb545' }} />Clips, {amount(d?.clips ?? 0)}</span></div>
        </div>
        <Switch title="Delete the oldest session to make room" hint="When space runs out, also while recording. Never clips, or sessions you keep." on={s.make_room} onChange={(make_room) => save({ make_room })} />
        <Row title="Keep free on the drive" hint={s.make_room ? 'If no session can be deleted, the recording stops and is saved before this is used' : 'The recording stops and is saved before this is used'}><Select label="Keep free on the drive" value={s.reserve} onChange={(reserve) => save({ reserve })} options={withNow(choose([10, '10 GB'], [20, '20 GB'], [50, '50 GB'], [100, '100 GB']), s.reserve, `${s.reserve} GB`)} /></Row>
        <div className="under" style={{ opacity: s.make_room ? 1 : .5 }}><Row title="Use at most" hint={s.make_room ? 'For sessions and clips together' : 'Works only while old sessions may be deleted'}><Select label="Use at most" disabled={!s.make_room} value={s.limit} onChange={(limit) => save({ limit })} options={[...withNow(choose([50, '50 GB'], [150, '150 GB'], [300, '300 GB']), s.limit || 50, `${s.limit} GB`).sort((a, b) => a.value - b.value), { value: 0, name: 'No limit' }]} /></Row></div>
        <Switch title="Delete clips once they're uploaded" hint="To the recycle bin, after the server has confirmed it" on={s.delete_sent} onChange={(delete_sent) => save({ delete_sent })} />
      </div>
      <Info>Sessions deleted to make room are gone for good, because the recycle bin would still take up the space. One that is being uploaded is left until that's done.</Info>
    </Page>
  )
}

// ---- sound ----------------------------------------------------------------------------------------

/** What each track of a session holds, the first being the one most players play. */
export function tracksOf(s: CapSettings): string[] {
  const voice = s.voice_sound && !(s.all_audio && s.game_sound)
  const rest = ([[s.comm_sound, s.comm_track, 'communication device'], [s.mic_sound, s.mic_track, 'your microphone'], [voice, s.voice_track, 'friends in Hearth voice']] as [boolean, Track, string][]).filter((x) => x[0])
  const first = [...(s.game_sound ? [s.all_audio ? 'all system audio' : 'the game'] : []), ...rest.filter((x) => x[1] === 'mix').map((x) => x[2])]
  const all = [...(first.length ? [first.length > 1 ? `${first.slice(0, -1).join(', ')} and ${first[first.length - 1]}` : first[0]] : []), ...rest.filter((x) => x[1] === 'own').map((x) => x[2])]
  return (all.length ? all : ['no sound']).map((n) => n[0].toUpperCase() + n.slice(1))
}

type Devices = { speakers: { id: string; name: string }[]; microphones: { id: string; name: string }[]; one_for_both: boolean }
const CUES: [Chime, string, string][] = [
  ['record_on', 'Recording starts', 'Also when it starts by itself. You hear it once it\'s really recording.'],
  ['record_off', 'Recording stops', 'Once the file is saved'],
  ['clipped', 'Clip saved, or moment marked', 'After you press its keys'],
  ['record_failed', 'Something went wrong', 'It couldn\'t start, or had to stop to keep the drive from filling up'],
]

export function SoundPage({ s }: { s: CapSettings }) {
  const ready = useCapture((c) => !!c.now?.ready)
  const sounds = useStore((x) => x.settings)
  const { data: found } = useLoad(() => (ready ? call<Devices>('capture_devices') : Promise.resolve(null)), [ready])
  const loud = (title: string, hint: string, on: 'game_sound' | 'comm_sound' | 'mic_sound' | 'voice_sound', k: 'game_loud' | 'comm_loud' | 'mic_loud' | 'voice_loud', label: string) => (
    <div className="cap-row loud"><label className="cap-loud"><input type="checkbox" checked={s[on]} onChange={(e) => save({ [on]: e.target.checked })} /><span><b>{title}</b><small>{hint}</small></span></label><Slider aria-label={label} min={0} max={100} value={s[k]} unit="%" onDone={(n) => save({ [k]: n })} /></div>
  )
  const track = (k: 'comm_track' | 'mic_track' | 'voice_track', label: string) => <label className="cap-field">Track<Select label={label} value={s[k]} onChange={(v) => save({ [k]: v })} options={choose<Track>(['mix', 'Mixed with the game'], ['own', 'On its own'])} /></label>
  const speakers = [{ value: '', name: 'Windows\' communication device' }, ...(found?.speakers ?? []).map((d) => ({ value: d.id, name: d.name })), ...(s.comm_device && !found?.speakers.some((d) => d.id === s.comm_device) ? [{ value: s.comm_device, name: found ? 'A device that isn\'t here' : 'The one you chose' }] : [])]
  const mics = [{ value: 'voice', name: 'The same as in voice rooms' }, { value: '', name: 'Windows\' default' }, ...(found?.microphones ?? []).map((d) => ({ value: d.name, name: d.name }))]
  const mic = s.mic_as_voice ? 'voice' : mics.some((m) => m.value === s.mic_device) ? s.mic_device! : ''
  return (
    <Page title="Sound">
      <h2>Game sound</h2>
      <div className="cap-choices two"><Choice name="Only the game" about="Your other apps stay private" on={!s.all_audio} onPick={() => save({ all_audio: false })} /><Choice name="All system audio" about="A fallback for games that record without sound" on={s.all_audio} onPick={() => save({ all_audio: true })} /></div>
      <h2>What goes in the recording</h2>
      <div className="cap-card">
        {loud(s.all_audio ? 'All system audio' : 'The game', s.all_audio ? 'Music, browsers and notifications too' : 'Found by itself when a game starts', 'game_sound', 'game_loud', 'How loud the game is')}
        <div className="under">{loud('Communication device', 'Voice chat you send there, from Discord or another app', 'comm_sound', 'comm_loud', 'How loud the communication device is')}
          {s.comm_sound && <div className="cap-more sound"><label className="cap-field">Device<Select label="Communication device" value={s.comm_device ?? ''} onChange={(v) => save({ comm_device: v || null })} options={speakers} /></label>{track('comm_track', 'Track for the communication device')}</div>}</div>
        <div className="under">{loud('Your microphone', 'Also while you\'re muted in a voice room', 'mic_sound', 'mic_loud', 'How loud your microphone is')}
          {s.mic_sound && <div className="cap-more sound"><label className="cap-field">Device<Select label="Microphone" value={mic} onChange={(v) => save(v === 'voice' ? { mic_as_voice: true } : { mic_as_voice: false, mic_device: v || null })} options={mics} /></label>{track('mic_track', 'Track for your microphone')}</div>}</div>
        <div className="under">{loud('Friends in Hearth voice', 'Let them know first. They can\'t see that you record.', 'voice_sound', 'voice_loud', 'How loud your friends are')}
          {s.voice_sound && <div className="cap-more sound">{track('voice_track', 'Track for friends in Hearth voice')}</div>}</div>
      </div>
      {found?.one_for_both && s.comm_sound && !s.comm_device && !s.all_audio && <Info>Windows uses one device for everything here, so only chat programs are taken from it. Give your chat a device of its own to be sure of it.</Info>}
      <div className="cap-card cap-tracks"><b>Tracks in the file</b>
        {tracksOf(s).map((n, i) => <div key={n} className="cap-track"><i>{i + 1}</i><span>{n}</span></div>)}
        <small>Most players only play the first one of a full session. Clips always get everything in one track.</small></div>
      <div className="cap-card"><Switch title="Remove background noise" hint="From your microphone. Silences fans, and turns keyboards and clicks down." on={s.clean} onChange={(clean) => save({ clean })} /></div>
      <h2 className="gap">Sounds you hear</h2>
      <div className="cap-card">
        {CUES.map(([chime, name, about]) => (
          <div key={chime} className="cap-row"><IconButton icon="playing" size={16} label={`Play: ${name}`} title="Play it" className="play-button" onClick={() => playSound(chime)} />
            <label className="cap-loud"><span className="grow"><b>{name}</b><small>{about}</small></span><input type="checkbox" checked={isOn(chime, sounds)} onChange={(e) => void saveSettings({ sounds: { ...sounds.sounds, [chime]: e.target.checked } })} /></label></div>
        ))}
      </div>
      <Info>{!s.all_audio && !s.voice_sound ? 'These stay out of the recording. Use a sound file of your own in the app\'s settings, under Sounds.' : `With ${s.all_audio ? 'all system audio' : 'friends in Hearth voice'} in it, only the start sound stays out of the recording.`}</Info>
    </Page>
  )
}

// ---- hotkeys --------------------------------------------------------------------------------------

const DEFAULTS: Keys = { rec: 'Ctrl Alt F9', screen: 'Ctrl Alt F8', clip: 'Ctrl Alt F10', mark: 'Ctrl Alt F11', mic: '' }
const DOES: Record<keyof Keys, string> = { rec: 'record the game', screen: 'record the full screen', clip: 'clip the last moments', mark: 'mark a moment', mic: 'mute the microphone' }
const ALONE = /^(F\d+|Pause|ScrollLock|Insert|Home|End|PageUp|PageDown|Mouse [45])$/
/** Over a program that runs as administrator, Windows tells other apps only of keys with Ctrl or Alt, and of no mouse button. */
const unheard = (keys: string) => !!keys && (keys.includes('Mouse') || !/^(Ctrl|Alt) /.test(keys))

/** The helper that hears every key, for who wants it. */
function useKeyHelper() {
  const [state, setState] = useState<KeyHelper>('none')
  const [busy, setBusy] = useState<'on' | 'off' | null>(null)
  useEffect(() => {
    const look = () => void host.keyHelper().then(setState, () => {})
    look()
    const timer = setInterval(look, 1000)
    return () => clearInterval(timer)
  }, [])
  const act = async (what: 'on' | 'off' | 'again') => {
    if (what !== 'again') setBusy(what)
    await host.keyHelper(what).then(setState, complain)
    setBusy(null)
  }
  return { state, busy, act }
}

const EVERY_GAME = 'Make hotkeys work in every game'
const HELPER: Record<Exclude<KeyHelper, 'none'>, string> = {
  off: 'Windows blocks hotkeys in some games. Turn this on if yours don\'t work in one. Windows may ask for your permission, because this needs administrator rights.',
  starting: 'Starting…',
  on: 'On. Your hotkeys also work in games where Windows would normally block them.',
  old: 'This needs a quick update to work with your version of Hearth. Until then, your hotkeys may not work in some games.',
  failed: 'This couldn\'t start, so your hotkeys may not work in some games. Hearth tries again every minute.',
}
/** The same keys as `may_talk` in crates/keys: the helper won't look at one that types. */
const typed = (key: number) => !((key >= 0x70 && key <= 0x87) || (key >= 0x10 && key <= 0x14) || (key >= 0xA0 && key <= 0xA5) || [0x04, 0x05, 0x06, 0x21, 0x22, 0x23, 0x24, 0x2D, 0x91].includes(key))

export function KeysPage({ s }: { s: CapSettings }) {
  const [asking, setAsking] = useState<keyof Keys | null>(null)
  const [error, setError] = useState('')
  const talk = useStore((x) => (x.settings.push_to_talk ? x.settings.push_to_talk_name : undefined))
  const talkKey = useStore((x) => (x.settings.push_to_talk ? x.settings.push_to_talk_key : undefined))
  const list: [keyof Keys, string, string][] = [
    ['rec', 'Record the game', 'Starts it, and stops it'], ['screen', 'Record the full screen', 'Starts it, and stops it'],
    ['clip', `Clip the last ${lately(s.replay)}`, 'Needs instant replay'], ['mark', 'Mark this moment', 'Puts a flag in the session, to find it when you make a clip'],
    ['mic', 'Mute the microphone', 'In the recording only'],
  ]
  const helper = useKeyHelper()
  const weak = helper.state === 'on' || helper.state === 'starting' ? [] : list.filter(([id]) => unheard(s.keys[id]))
  // While one waits for its keys, the ones there are don't do what they do.
  useEffect(() => { void call('capture_keys_off', { on: asking !== null }).catch(() => {}); return () => { if (asking) void call('capture_keys_off', { on: false }).catch(() => {}) } }, [asking])
  const done = () => { setAsking(null); setError('') }
  const take = (id: keyof Keys, name: string, e: { ctrlKey: boolean; altKey: boolean; shiftKey: boolean }) => {
    const combo = [e.ctrlKey && 'Ctrl', e.altKey && 'Alt', e.shiftKey && 'Shift', name].filter(Boolean).join(' ')
    if (!ALONE.test(name) && !e.ctrlKey && !e.altKey) return setError(`${name} needs Ctrl or Alt with it, or it would go off while you type.`)
    const other = (Object.keys(s.keys) as (keyof Keys)[]).find((k) => k !== id && s.keys[k] === combo)
    if (other) return setError(`${combo} is already used to ${DOES[other]}. Press other keys.`)
    if (talk && talk.replace(' ', '') === combo.replace(' ', '')) return setError(`${combo} is already used for push to talk. Press other keys.`)
    done()
    call<CapSettings>('capture_save', { keys: { ...s.keys, [id]: combo } }).then((now) => {
      if (now.keys[id] !== combo) setError(`${combo} can't be used. Press other keys.`)
      void saveCapture({ keys: now.keys })
    }, (x) => setError(failure(x).text))
  }
  const press = (id: keyof Keys) => (e: KeyboardEvent) => {
    if (asking !== id) return
    e.preventDefault()
    e.stopPropagation()
    if (['Control', 'Alt', 'Shift', 'Meta', 'AltGraph'].includes(e.key)) return
    if (e.key === 'Escape') return done()
    if (e.key === 'Backspace') { done(); return save({ keys: { ...s.keys, [id]: '' } }) }
    take(id, e.code.replace(/^(Key|Digit)/, '').replace('Numpad', 'Num ').replace('Arrow', ''), e)
  }
  const mouse = (id: keyof Keys) => (e: MouseEvent) => { if (asking === id && (e.button === 3 || e.button === 4)) { e.preventDefault(); take(id, `Mouse ${e.button + 1}`, e) } }
  return (
    <Page title="Hotkeys">
      <p className="lead">These work in any game, also while Hearth is closed to its icon beside the clock. Click one to change it.</p>
      <div className="cap-card">
        {list.map(([id, name, about]) => {
          const on = asking === id
          return (
            <Row key={id} title={name} hint={about}><button type="button" className={cx('plain-button key-button', on && 'asking', !on && !s.keys[id] && 'none')} aria-label={`${name}: ${on ? 'press the new keys' : `${s.keys[id] || 'No key'}. Change it`}`}
              onClick={() => { setError(''); setAsking(on ? null : id) }} onKeyDown={press(id)} onMouseDown={mouse(id)} onBlur={() => setAsking((a) => (a === id ? null : a))}>{on ? 'Press keys…' : s.keys[id] || 'Choose keys'}</button></Row>
          )
        })}
      </div>
      <div style={{ display: 'flex', alignItems: 'center', gap: 14 }}><div style={{ flex: 1 }}><Info warm={!!error}>{error || (asking ? 'Press the new keys. Escape leaves it as it was, Backspace removes it.' : 'Pick keys nothing else uses. NVIDIA\'s app has Alt F9 and Alt F10.')}</Info></div><button type="button" className="small-button" onClick={() => { done(); save({ keys: DEFAULTS }) }}>Reset all</button></div>
      {weak.length > 0 && !asking && <Info warm>{weak.map(([id, name]) => `"${name}" (${s.keys[id]})`).join(' and ')} may not work in some games, because Windows blocks {weak.length > 1 ? 'them' : 'it'} there. To fix that, {helper.state === 'off' ? `turn on "${EVERY_GAME}" below, or ` : ''}choose keys with Ctrl or Alt.</Info>}
      {helper.state !== 'none' && <>
        <h2>Hotkeys not working in a game?</h2>
        <div className="cap-card"><Row title={EVERY_GAME} hint={<>{HELPER[helper.state]}<span className="cap-safe"><b>Why it's safe:</b> it only checks for the hotkeys you chose. Nothing else you type is read, saved or sent anywhere, and it stops when you quit Hearth.</span></>}>
          {helper.state === 'old' && <button type="button" className="small-button" disabled={!!helper.busy} onClick={() => void helper.act('on')}>Update</button>}
          {helper.state === 'failed' && <button type="button" className="small-button" disabled={!!helper.busy} onClick={() => void helper.act('again')}>Try again</button>}
          <button type="button" className="small-button" disabled={!!helper.busy} onClick={() => void helper.act(helper.state === 'off' ? 'on' : 'off')}>{helper.busy === 'on' ? 'Turning on…' : helper.busy === 'off' ? 'Turning off…' : helper.state === 'off' ? 'Turn on' : 'Turn off'}</button>
        </Row></div>
        {helper.state === 'on' && !!talkKey && typed(talkKey) && <Info warm>Your push to talk key ({talk}) still won't work in those games, because it's one you type with. Choose another in App settings under Voice, like F8 or a side button on your mouse.</Info>}
      </>}
      <h2>When you press one</h2>
      <div className="cap-card"><Switch title="Show a note over the game" hint="For two seconds, in the corner, and not in the recording. Games in exclusive full screen only get the sound, which you set under Sound." on={s.note} onChange={(on) => save({ note: on })} /></div>
    </Page>
  )
}
