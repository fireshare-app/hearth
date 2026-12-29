// A picture, by the best of the ways to it that works.
import { type ImgHTMLAttributes, useState } from 'react'
import type { Image } from './types'

export const isGif = (i: Image) => i.extension?.toLowerCase() === '.gif'

/** The server's copies are still, so a GIF is shown itself. So is one too large for a copy. */
export const picturesOf = (i: Image) => [
  ...(isGif(i) ? [`/api/image/original?id=${i.image_id}`] : []),
  `/_content/derived/${i.image_id}/image.webp`,
  `/api/image?id=${i.image_id}`,
]

export function Picture({ ways, alt, ...rest }: { ways: string[] } & Omit<ImgHTMLAttributes<HTMLImageElement>, 'src'>) {
  const [way, setWay] = useState(0)
  return <img {...rest} alt={alt} src={ways[Math.min(way, ways.length - 1)]} onError={() => setWay((w) => Math.min(w + 1, ways.length - 1))} />
}
