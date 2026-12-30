import type { CSSProperties } from 'react'
import './hearth.css'

export const FLAME = 'M251 169C288 192 297 224 295 245C295 252 300 253 304 248C309 242 312 235 314 228C316 222 321 222 325 227C342 248 351 277 351 308C351 361 309 400 256 400C203 400 161 361 161 310C161 252 236 236 241 173C242 167 246 166 251 169Z'
const MOUTH = 'M270 520V410A130 130 0 0 1 530 410V520Z'

/** x, width and y of each brick. Every other row starts and ends with a short one. */
const BRICKS = Array.from({ length: 9 }, (_, row) => (row % 2 ? [[190, 40], ...[0, 1, 2, 3].map((c) => [235 + 83.75 * c, 78.75]), [570, 40]] : [0, 1, 2, 3, 4, 5].map((c) => [190 + 71 * c, 65]))
  .map(([x, width], c) => ({ x, width, y: 214 + 34 * row, opacity: [1, .86, .94, .8][(row * 3 + c * 5) % 4] }))).flat()

/** x, how far it drifts, its size, and when and how long it flies. */
const SPARKS = [[335, -24, 4.5, 1, 3.1], [462, 24, 4, 1.5, 2.7], [350, -14, 3.5, 2.1, 3.4], [450, 34, 3, 2.7, 3], [325, 10, 3.5, 3.1, 2.8], [474, -10, 3.5, 3.4, 3.3]]

/** "Hearth" in Fredoka (OFL-1.1), at a weight of 650, as outlines. */
const NAME = 'M282.1 660.9Q277.5 660.9 275.5 659.6Q273.5 658.2 273.1 656Q272.7 653.7 272.7 651.4V591.4Q272.7 589.1 273.1 586.9Q273.5 584.8 275.5 583.4Q277.5 582 282.2 582Q286.9 582 288.8 583.4Q290.7 584.8 291.2 586.9Q291.6 589.1 291.6 591.5V651.5Q291.6 653.9 291.1 656Q290.7 658.2 288.7 659.6Q286.8 660.9 282.1 660.9ZM234.9 660.9Q230.3 660.9 228.3 659.6Q226.3 658.2 225.9 656Q225.5 653.7 225.5 651.4V591.4Q225.5 589.1 225.9 586.9Q226.4 584.8 228.3 583.4Q230.3 582 235 582Q239.7 582 241.6 583.4Q243.5 584.8 244 586.9Q244.4 589.1 244.4 591.5V651.5Q244.4 653.9 244 656Q243.5 658.2 241.6 659.6Q239.6 660.9 234.9 660.9ZM242.1 629.5V613.2H274.5L274.5 629.5ZM328.2 662.2Q320 662.2 314.2 659.5Q308.4 656.8 304.8 652.4Q301.2 648.1 299.4 642.9Q297.7 637.7 297.7 632.7Q297.7 624 301.6 617.3Q305.5 610.6 312.4 606.8Q319.3 603 328.2 603Q335 603 339.9 605.2Q344.8 607.4 347.9 610.8Q351 614.2 352.5 618.1Q354 622 354 625.4Q354 631.7 350.9 635Q347.8 638.2 343 638.2H317.5Q317.9 640.5 319.5 642.2Q321.2 643.8 323.7 644.8Q326.2 645.7 328.9 645.7Q331.5 645.7 333.5 645.4Q335.5 645.1 337 644.7Q338.4 644.2 339.6 643.7Q340.8 643.2 341.8 642.9Q342.7 642.6 343.6 642.5Q345.5 642.5 347.1 643.7Q348.6 644.9 349.9 647.3Q350.6 648.7 350.9 649.9Q351.3 651.2 351.3 652.2Q351.3 655.3 348.5 657.5Q345.8 659.7 340.6 660.9Q335.5 662.2 328.2 662.2ZM317.5 628.2H332.8Q334.5 628.2 335.3 627.5Q336.1 626.9 336.1 625.3Q336.1 623.6 335 622.3Q334 621 332.2 620.4Q330.4 619.7 328 619.7Q325 619.7 322.6 620.9Q320.2 622.1 318.9 624Q317.6 626 317.5 628.2ZM406.1 660.8Q401.5 660.8 399.3 659.3Q397 657.7 397.1 655.5L398.5 654.6Q397.9 655.5 396.1 657Q394.3 658.5 391.4 659.7Q388.5 660.8 384.3 660.8Q379.2 660.8 374.5 658.6Q369.8 656.3 366.1 652.2Q362.5 648.2 360.4 643.1Q358.2 638 358.2 632.3Q358.2 626.8 360.4 621.8Q362.5 616.7 366.2 612.7Q369.9 608.8 374.5 606.5Q379.2 604.2 384.3 604.2Q388.3 604.2 391.1 605.4Q393.9 606.5 395.7 608Q397.5 609.5 398.3 610.7L397.2 609.9Q397.1 607.1 399.3 605.6Q401.6 604.1 406.2 604.1Q410.8 604.1 412.7 605.5Q414.6 606.9 415.1 609.1Q415.5 611.2 415.5 613.6V651.5Q415.5 653.8 415.1 656Q414.6 658.2 412.7 659.5Q410.8 660.8 406.1 660.8ZM386.9 642.2Q389.5 642.2 391.6 640.9Q393.7 639.6 394.9 637.3Q396.2 635.1 396.2 632.5Q396.2 629.7 394.9 627.5Q393.6 625.3 391.5 624Q389.4 622.7 386.7 622.7Q384 622.7 381.7 624Q379.5 625.4 378.2 627.6Q376.9 629.8 376.9 632.6Q376.9 635.2 378.3 637.4Q379.6 639.6 381.9 640.9Q384.2 642.2 386.9 642.2ZM432.7 661Q428.1 661 426.1 659.7Q424.2 658.3 423.8 656.1Q423.4 653.8 423.4 651.5V613.4Q423.4 611 423.8 608.8Q424.3 606.7 426.2 605.4Q428.2 604.1 432.8 604.1Q437.3 604.1 439.2 605.3Q441.1 606.5 441.6 608.1Q442 609.6 442 610.5H440.4Q440.6 610.3 441.5 609.2Q442.4 608.1 444.2 606.8Q445.9 605.5 448.3 604.5Q450.7 603.5 453.8 603.5Q454.9 603.5 456.5 603.7Q458 603.9 459.7 604.4Q461.4 604.8 462.8 605.7Q464.3 606.6 465.2 607.9Q466.1 609.3 466.1 611.3Q466.1 616.4 463.8 620Q461.5 623.6 457.9 623.6Q455.9 623.6 455 623.3Q454.2 623 453.7 622.7Q453.3 622.3 452.7 622Q452.1 621.7 450.5 621.7Q448.8 621.7 447.3 622.2Q445.8 622.6 444.7 623.5Q443.5 624.4 442.9 625.6Q442.2 626.8 442.2 628.3V651.7Q442.2 654.1 441.8 656.2Q441.3 658.4 439.4 659.7Q437.4 661 432.7 661ZM501.3 661Q495.4 661 491.1 659.7Q486.9 658.4 484.1 655.7Q481.3 653 479.9 648.9Q478.6 644.7 478.6 639.1V594.2Q478.6 591.8 479 589.8Q479.4 587.7 481.4 586.5Q483.4 585.2 488 585.2Q492.5 585.2 494.4 586.6Q496.4 587.9 496.8 590.1Q497.3 592.3 497.3 594.6V638.2Q497.3 639.7 497.5 640.7Q497.7 641.7 498.2 642.3Q498.6 642.8 499.4 643Q500.2 643.3 501.4 643.3Q504.1 643.3 506.2 643.7Q508.4 644.1 509.5 645.9Q510.7 647.6 510.7 651.8Q510.7 656.4 509.3 658.3Q507.9 660.3 505.7 660.7Q503.5 661 501.3 661ZM475.6 604.9 488.4 604.9 504.1 604.4Q506.4 604.4 508.5 604.8Q510.6 605.2 512 607.2Q513.4 609.2 513.4 613.9Q513.4 618.2 512 620.1Q510.6 622.1 508.5 622.6Q506.4 623.2 504 623.2L489.4 622.8L475.2 622.9Q471.6 622.7 470.2 620.6Q468.9 618.5 468.9 613.8Q468.9 609.3 470.6 607.1Q472.2 604.9 475.6 604.9ZM527.8 661Q523.2 661 521.3 659.7Q519.3 658.3 518.9 656.1Q518.5 653.9 518.5 651.6V587.7Q518.5 585.2 519 583.1Q519.4 581 521.4 579.7Q523.3 578.3 527.9 578.3Q532.5 578.3 534.5 579.7Q536.4 581.1 536.8 583.2Q537.2 585.3 537.2 587.8V609.6Q539.1 607.7 542.1 605.9Q545.2 604.2 549.3 604.2Q556.5 604.2 562.2 607.8Q567.8 611.5 571.2 617.8Q574.5 624.1 574.5 632.2V651.7Q574.5 654.1 574.1 656.2Q573.7 658.3 571.7 659.7Q569.8 661 565.1 661Q560.6 661 558.6 659.7Q556.6 658.4 556.1 656.2Q555.7 654 555.7 651.5V632.1Q555.7 629.2 554.7 627.2Q553.7 625.1 551.7 624Q549.8 622.8 547 622.8Q543.4 622.8 540.6 625Q537.7 627.2 537.2 630.3V651.7Q537.2 654.1 536.8 656.2Q536.4 658.4 534.5 659.7Q532.5 661 527.8 661Z'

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
    <path className="name" d={NAME} />
  </svg>
)
