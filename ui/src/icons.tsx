import type { ReactNode } from 'react'

const shapes: Record<string, ReactNode> = {
  search: <><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.500 4.500" /></>,
  gear: <><circle cx="12" cy="12" r="3.200" /><path d="M10.3 5.1L10.6 2.4L13.4 2.4L13.7 5.1L15.7 5.9L17.8 4.2L19.8 6.2L18.1 8.3L18.9 10.3L21.6 10.6L21.6 13.4L18.9 13.7L18.1 15.7L19.8 17.8L17.8 19.8L15.7 18.1L13.7 18.9L13.4 21.6L10.6 21.6L10.3 18.9L8.3 18.1L6.2 19.8L4.2 17.8L5.9 15.7L5.1 13.7L2.4 13.4L2.4 10.6L5.1 10.3L5.9 8.3L4.2 6.2L6.2 4.2L8.3 5.9z" /></>,
  user: <><circle cx="12" cy="8" r="4" /><path d="M4 20c1-4 4-6 8-6s7 2 8 6" /></>,
  people: <><circle cx="9" cy="8" r="3.500" /><path d="M2.500 19c.8-3.400 3.200-5 6.500-5s5.700 1.600 6.500 5M16 5a3.500 3.500 0 0 1 0 6.500M18 14.500c2 .7 3.200 2.200 3.700 4.500" /></>,
  download: <path d="M12 4v12M7 11l5 5 5-5M4 16v3a1.500 1.500 0 0 0 1.500 1.500h13A1.500 1.500 0 0 0 20 19v-3" />,
  sliders: <path d="M4 7h9M17 7h3M4 17h3M11 17h9M15 5a2 2 0 1 0 0 4 2 2 0 0 0 0-4zM9 15a2 2 0 1 0 0 4 2 2 0 0 0 0-4z" />,
  upload: <path d="M12 16V4M7 9l5-5 5 5M4 16v3a1.500 1.500 0 0 0 1.500 1.500h13A1.500 1.500 0 0 0 20 19v-3" />,
  plus: <path d="M12 5v14M5 12h14" />,
  eye: <><path d="M2.500 12C5 7.500 8.200 5.500 12 5.500s7 2 9.500 6.500c-2.500 4.500-5.700 6.500-9.500 6.500S5 16.500 2.500 12z" /><circle cx="12" cy="12" r="3" /></>,
  hangup: <path d="M3 14.500c-.6-1.600-.2-3 1-4 4.500-3.600 11.500-3.600 16 0 1.200 1 1.600 2.400 1 4l-.5 1-4.500-1.200v-2.800c-2.600-1-5.400-1-8 0v2.800L3.500 15.500z" />,
  headphones: <><path d="M4 15v-3a8 8 0 0 1 16 0v3" /><rect x="3" y="14" width="4.500" height="6.500" rx="1.800" /><rect x="16.500" y="14" width="4.500" height="6.500" rx="1.800" /></>,
  deaf: <><path d="M4 15v-3a8 8 0 0 1 11.500-7.200M18.500 7.500A8 8 0 0 1 20 12v3M3.500 3.500l17 17" /><rect x="3" y="14" width="4.500" height="6.500" rx="1.800" /></>,
  send: <path d="M4 4.500 21 12 4 19.500l2.500-7.500zM6.500 12H21" />,
  speaker: <path d="M4 9.500v5h3.500L12 19V5L7.500 9.500zM15.500 9a4 4 0 0 1 0 6M18 6.500a7.500 7.500 0 0 1 0 11" />,
  signal: <path d="M5 19v-4M10 19v-7M15 19V9M20 19V5" />,
  minimize: <path d="M6 12h12" />,
  maximize: <rect x="6.500" y="6.500" width="11" height="11" />,
  close: <path d="M6 6l12 12M18 6 6 18" />,
  play: <path d="M7 4.500v15l12-7.500z" />,
  mic: <><rect x="9" y="3" width="6" height="11" rx="3" /><path d="M5.500 11.500a6.500 6.500 0 0 0 13 0M12 18v3" /></>,
  micOff: <path d="M9 5.500A3 3 0 0 1 15 6v5M9 9v2a3 3 0 0 0 4.500 2.600M5.500 11.500a6.500 6.500 0 0 0 10 5.500M18.500 11.500c0 .8-.1 1.500-.4 2.200M12 18v3M3.500 3.500l17 17" />,
  reply: <path d="M9 7 4 12l5 5M4 12h10a6 6 0 0 1 6 6v1" />,
  hash: <path d="M9.500 4 7.500 20M16.500 4l-2 16M4 9h16.500M3.500 15H20" />,
  share: <><rect x="3" y="4" width="18" height="13" rx="2.500" /><path d="M12 13.500V8M9.500 10 12 7.500l2.500 2.500M8.500 20.500h7" /></>,
  screen: <><rect x="3" y="4" width="18" height="13" rx="2.500" /><path d="M8.500 20.500h7M12 17v3.500" /></>,
  chat: <path d="M4 5.500h16v11h-8.500L7 20v-3.500H4z" />,
  image: <><rect x="3" y="4" width="18" height="16" rx="3" /><circle cx="9" cy="10" r="1.600" /><path d="m4 18 5-4 3 2 4-4 4 4" /></>,
  video: <><rect x="3" y="5" width="18" height="14" rx="3" /><path d="m10 9 5 3-5 3z" /></>,
  lock: <><rect x="5" y="10.500" width="14" height="10" rx="2.500" /><path d="M8 10.500V8a4 4 0 0 1 8 0v2.500" /></>,
  unlocked: <><rect x="5" y="10.500" width="14" height="10" rx="2.500" /><path d="M8 10.500V8a4 4 0 0 1 7.500-2" /></>,
  info: <><circle cx="12" cy="12" r="9" /><path d="M12 11v5.500M12 7.600v.1" /></>,
  link: <path d="M10 14a4 4 0 0 0 6 .3l3-3a4 4 0 0 0-5.700-5.700L12 7M14 10a4 4 0 0 0-6-.3l-3 3a4 4 0 0 0 5.700 5.700L12 17" />,
  globe: <><circle cx="12" cy="12" r="8.500" /><path d="M3.500 12h17M12 3.500c2.400 2.500 3.500 5.300 3.500 8.500s-1.100 6-3.500 8.500c-2.400-2.500-3.500-5.300-3.500-8.500s1.100-6 3.500-8.500z" /></>,
  external: <path d="M14 4h6v6M20 4l-9 9M18 14v4.500A1.500 1.500 0 0 1 16.500 20h-11A1.500 1.500 0 0 1 4 18.500v-11A1.500 1.500 0 0 1 5.500 6H10" />,
  back: <path d="m15 6-6 6 6 6" />,
  down: <path d="m6 9 6 6 6-6" />,
  trash: <path d="M4 7h16M9 7V4.500h6V7M6.500 7l1 13h9l1-13" />,
  full: <path d="M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5" />,
  unfull: <path d="M9 4v5H4M15 4v5h5M9 20v-5H4M15 20v-5h5" />,
  popout: <><path d="M20 11V6.500A1.500 1.500 0 0 0 18.500 5h-13A1.500 1.500 0 0 0 4 6.500v10A1.500 1.500 0 0 0 5.500 18H9" /><rect x="12" y="14" width="9" height="6.500" rx="1.500" /></>,
  check: <path d="m5 12.500 4.500 4.500L19 7.500" />,
  pencil: <path d="M4 20l1-4.500L16 4.500 19.500 8 8.500 19zM13.500 7l3.500 3.500" />,
  smile: <><circle cx="12" cy="12" r="9" /><path d="M8 14c1 1.700 2.300 2.500 4 2.500s3-.8 4-2.500M9 9.500v.1M15 9.500v.1" /></>,
  pin: <path d="M9 4h6M10 4v6l-3 3.500h10L14 10V4M12 13.500V20" />,
  unpin: <path d="M9 4h6M10 4v6l-3 3.500h10L14 10V4M12 13.500V20M4 4l16 16" />,
  copy: <><rect x="8.500" y="8.500" width="11.500" height="11.500" rx="2.500" /><path d="M15.500 8.500V6A2 2 0 0 0 13.500 4H6a2 2 0 0 0-2 2v7.500a2 2 0 0 0 2 2h2.500" /></>,
  more: <path d="M6 12v.1M12 12v.1M18 12v.1" strokeWidth="2.6" />,
  library: <><rect x="4" y="4" width="7" height="7" rx="1.500" /><rect x="13" y="4" width="7" height="7" rx="1.500" /><rect x="4" y="13" width="7" height="7" rx="1.500" /><rect x="13" y="13" width="7" height="7" rx="1.500" /></>,
  warn: <path d="M12 4 2.500 20h19zM12 10v4.500M12 17v.1" />,
}

export type IconName = keyof typeof shapes

export function Icon({ name, size = 19 }: { name: string; size?: number }) {
  return (
    <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      {shapes[name]}
    </svg>
  )
}
