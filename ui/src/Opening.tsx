import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { Eyes, FLAME, Hearth } from './Hearth'
import './opening.css'

/** How long the flame takes to wake up and be seen, however quick the app is. */
const SHORTEST = 2100
const LEAVING = 650
const still = () => matchMedia('(prefers-reduced-motion: reduce)').matches

/** What the app opens with, over everything below the title bar: a flame that wakes up in its fireplace, and
 *  goes to the title bar to be the logo there. It stays until the app is `ready`. A click or a key cuts it short. */
export function Opening({ ready, onDone }: { ready: boolean; onDone: () => void }) {
  const [seen, setSeen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const flying = useRef<SVGSVGElement>(null)
  const leaving = ready && seen

  useEffect(() => {
    const enough = () => setSeen(true)
    const timer = setTimeout(enough, still() ? 900 : SHORTEST)
    window.addEventListener('pointerdown', enough)
    window.addEventListener('keydown', enough)
    return () => { clearTimeout(timer); window.removeEventListener('pointerdown', enough); window.removeEventListener('keydown', enough) }
  }, [])

  useLayoutEffect(() => {
    if (!leaving) return
    const from = root.current?.querySelector('.spot')?.getBoundingClientRect()
    const to = document.querySelector('.brand img')?.getBoundingClientRect()
    if (from && to && flying.current && !still()) {
      const [size, small] = [from.width, to.width / from.width]
      flying.current.style.width = `${size}px`
      flying.current.animate([
        { transform: `translate(${from.left}px, ${from.top}px)`, visibility: 'visible', easing: 'cubic-bezier(.4, 0, .8, .6)' },
        { transform: `translate(${(from.left + to.left) / 2 - 40}px, ${Math.min(from.top, to.top + size * .35)}px) scale(${(1 + small) / 2.6}) rotate(-8deg)`, visibility: 'visible', offset: .5, easing: 'cubic-bezier(.2, .5, .3, 1)' },
        { transform: `translate(${to.left}px, ${to.top}px) scale(${small})`, visibility: 'visible' },
      ], { duration: LEAVING, fill: 'forwards' })
    }
    // By the clock, not by the animation's end: a window that's hidden meanwhile draws none.
    const timer = setTimeout(onDone, LEAVING)
    return () => clearTimeout(timer)
  }, [leaving])

  return (
    <>
      <div ref={root} className={leaving ? 'opening leaving' : 'opening'} role="status" aria-label="Loading"><Hearth /></div>
      <svg ref={flying} className="flying" viewBox="136 164 240 240" aria-hidden="true"><path className="flame" d={FLAME} /><Eyes /></svg>
    </>
  )
}
