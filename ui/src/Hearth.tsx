import type { CSSProperties } from 'react'
import './hearth.css'

export const FLAME = 'M251 169C288 192 297 224 295 245C295 252 300 253 304 248C309 242 312 235 314 228C316 222 321 222 325 227C342 248 351 277 351 308C351 361 309 400 256 400C203 400 161 361 161 310C161 252 236 236 241 173C242 167 246 166 251 169Z'
const MOUTH = 'M270 520V410A130 130 0 0 1 530 410V520Z'

/** x, width and y of each brick. Every other row starts and ends with a short one. */
const BRICKS = Array.from({ length: 9 }, (_, row) => (row % 2 ? [[190, 40], ...[0, 1, 2, 3].map((c) => [235 + 83.75 * c, 78.75]), [570, 40]] : [0, 1, 2, 3, 4, 5].map((c) => [190 + 71 * c, 65]))
  .map(([x, width], c) => ({ x, width, y: 214 + 34 * row, opacity: [1, .86, .94, .8][(row * 3 + c * 5) % 4] }))).flat()

/** x, how far it drifts, its size, and when and how long it flies. */
const SPARKS = [[335, -24, 4.5, 1, 3.1], [462, 24, 4, 1.5, 2.7], [350, -14, 3.5, 2.1, 3.4], [450, 34, 3, 2.7, 3], [325, 10, 3.5, 3.1, 2.8], [474, -10, 3.5, 3.4, 3.3]]

/** "Hearth", drawn as thick lines with round ends: where each letter goes, and its line. */
const LETTERS: [x: number, line: string, width?: number][] = [
  [0, 'M0 0V-63M45 0V-63M0 -32.5H45'],
  [90.5, 'M22 -22.5A22 22 0 1 0 8.8 -1.8'], [90.5, 'M-22 -22.5H22', 11],
  [157, 'M22 -22A22 22 0 1 0 -22 -22A22 22 0 1 0 22 -22M22 -42.5V0'],
  [203.5, 'M0 0V-44M0 -22C0 -36.3 8.8 -44 20.9 -44'],
  [258.1, 'M0 -59V-16.5Q0 0 16.5 0M-13.2 -44H16.5'],
  [298.1, 'M0 0V-63M0 -22A20.7 22 0 0 1 41.4 -22V0'],
]

const Warm = ({ id, from, to }: { id: string; from: number; to: number }) => (
  <linearGradient id={id} gradientUnits="userSpaceOnUse" x1="0" y1={from} x2="0" y2={to}><stop offset="0" stopColor="#c0008c" /><stop offset=".55" stopColor="#dd4a68" /><stop offset="1" stopColor="#f98b1c" /></linearGradient>
)
export const Eyes = () => <><ellipse cx="220" cy="322" rx="17" ry="22" /><ellipse cx="292" cy="322" rx="17" ry="22" /></>

const Stone = ({ look }: { look: 'dim' | 'lit' }) => (
  <g className={look}>
    <g clipPath="url(#hearth-wall)">{BRICKS.map((b) => <rect key={`${b.x} ${b.y}`} {...b} height="29" rx="4" />)}</g>
    <path className="arch" d="M254 520V410A146 146 0 0 1 546 410V520" strokeDasharray="30.98 5" />
    <rect x="150" y="168" width="500" height="30" rx="9" /><rect x="174" y="201" width="452" height="10" rx="5" /><rect x="136" y="520" width="528" height="28" rx="9" />
  </g>
)

/** The flame in its fireplace, alive for as long as it is there, and the name under it. */
export const Hearth = () => (
  <svg className="hearth" viewBox="0 55 800 680" aria-hidden="true">
    <defs>
      <Warm id="hearth-warm" from={100} to={548} /><Warm id="hearth-fire" from={167} to={400} />
      <radialGradient id="hearth-glow"><stop offset="0" stopColor="#ff9a3c" stopOpacity=".42" /><stop offset=".45" stopColor="#dd4a68" stopOpacity=".16" /><stop offset="1" stopColor="#c0008c" stopOpacity="0" /></radialGradient>
      <radialGradient id="hearth-deep" cx=".5" cy=".82" r=".75"><stop offset="0" stopColor="#ffab45" stopOpacity=".6" /><stop offset="1" stopColor="#7a1452" stopOpacity=".12" /></radialGradient>
      <radialGradient id="hearth-halo"><stop offset="0" stopColor="#ffb545" stopOpacity=".75" /><stop offset=".5" stopColor="#ff8a3c" stopOpacity=".3" /><stop offset="1" stopColor="#dd4a68" stopOpacity="0" /></radialGradient>
      <radialGradient id="hearth-fall" gradientUnits="userSpaceOnUse" cx="400" cy="470" r="400"><stop offset=".3" stopColor="#fff" stopOpacity=".78" /><stop offset=".62" stopColor="#fff" stopOpacity=".5" /><stop offset="1" stopColor="#fff" stopOpacity=".42" /></radialGradient>
      <mask id="hearth-near" maskUnits="userSpaceOnUse" x="0" y="0" width="800" height="680"><path fill="url(#hearth-fall)" d="M0 0H800V680H0Z" /></mask>
      <clipPath id="hearth-wall"><path clipRule="evenodd" d="M190 214H610V520H190ZM235 520V410A165 165 0 0 1 565 410V520Z" /></clipPath>
      <clipPath id="hearth-mouth"><path d={MOUTH} /></clipPath>
    </defs>
    <g className="rise">
      <g className="light"><ellipse className="flicker" cx="400" cy="400" rx="400" ry="330" fill="url(#hearth-glow)" /></g>
      <Stone look="dim" /><path className="night" d={MOUTH} />
      <g className="light"><g className="flicker"><g mask="url(#hearth-near)"><Stone look="lit" /></g><path d={MOUTH} fill="url(#hearth-deep)" /></g></g>
      <g clipPath="url(#hearth-mouth)">
        <g className="light"><ellipse className="flicker" cx="400" cy="425" rx="165" ry="150" fill="url(#hearth-halo)" /></g>
        <rect x="292" y="496" width="216" height="24" rx="12" fill="#54203f" /><circle cx="304" cy="508" r="7" fill="#a8505a" />
        <g transform="rotate(-7 400 488)"><rect x="312" y="478" width="176" height="22" rx="11" fill="#6d2a47" /><circle cx="477" cy="489" r="6.5" fill="#c2645c" /></g>
        <g className="embers"><rect x="340" y="503" width="46" height="5" rx="2.5" /><rect x="398" y="508" width="62" height="5" rx="2.5" /><rect x="372" y="488" width="34" height="5" rx="2.5" transform="rotate(-7 389 490)" /></g>
        {SPARKS.map(([x, drift, r, wait, long]) => <circle key={x} className="spark" cx={x} cy="478" r={r} style={{ '--drift': `${drift}px`, animationDelay: `${wait}s`, animationDuration: `${long}s` } as CSSProperties} />)}
        <g transform="translate(400 500) scale(.86) translate(-256 -400)">
          <rect className="spot" x="136" y="164" width="240" height="240" />
          <g className="wake"><path className="flame" d={FLAME} /><g className="look"><g className="open"><g className="blink"><Eyes /></g></g></g></g>
        </g>
      </g>
    </g>
    <g className="name"><g transform="translate(400 651) scale(.95) translate(-169.7 0)">{LETTERS.map(([x, d, width]) => <path key={d} transform={`translate(${x} 0)`} d={d} strokeWidth={width} />)}</g></g>
  </svg>
)
