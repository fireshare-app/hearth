// Buttons over a picture that are there while the mouse moves, and gone when it rests.
import { type PointerEvent, useCallback, useEffect, useRef, useState } from 'react'

const REST = 2500

/** `on` goes on the element. Nothing hides while the mouse is on a `.stay`, or one has the focus. */
export function useAwake() {
  const [awake, setAwake] = useState(true)
  const timer = useRef(0)
  const wake = useCallback((stay = false) => {
    setAwake(true)
    clearTimeout(timer.current)
    if (!stay) timer.current = window.setTimeout(() => setAwake(false), REST)
  }, [])
  useEffect(() => { wake(); return () => clearTimeout(timer.current) }, [])
  return {
    awake, wake,
    on: {
      // Chromium also says so when the page changes under a mouse that rests.
      onPointerMove: (e: PointerEvent) => { if (e.movementX || e.movementY) wake(!!(e.target as Element).closest('.stay')) },
      onPointerDown: (e: PointerEvent) => wake(!!(e.target as Element).closest('.stay')),
      onKeyDown: () => wake(),
    },
  }
}

/** Whether an element has the whole screen, and the way in and out of that. */
export function useFull(ref: { current: HTMLElement | null }) {
  const [full, setFull] = useState(false)
  useEffect(() => {
    const now = () => setFull(!!ref.current && document.fullscreenElement === ref.current)
    document.addEventListener('fullscreenchange', now)
    return () => document.removeEventListener('fullscreenchange', now)
  }, [])
  const toggle = () => void (document.fullscreenElement ? document.exitFullscreen() : ref.current?.requestFullscreen())?.catch(() => {})
  return { full, toggle }
}
