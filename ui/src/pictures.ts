// Pictures someone chooses for themselves or a server, made as small as they are kept, so that
// only that is sent.
export const PICTURES = 'image/png,image/jpeg,image/webp,image/gif,image/avif'

/** The middle of a picture in the shape of `width` to `height`, and no larger, as a data: URL. */
export async function fitted(file: File, width: number, height: number, kind: 'image/png' | 'image/webp' = 'image/webp'): Promise<string> {
  const from = await createImageBitmap(file).catch(() => { throw { code: 'file', text: 'That file isn\'t a picture Fireshare can read.' } })
  const part = Math.min(from.width / width, from.height / height)
  const [w, h] = [width * part, height * part]
  const scale = Math.min(1, 1 / part)
  const canvas = Object.assign(document.createElement('canvas'), { width: Math.max(1, Math.round(w * scale)), height: Math.max(1, Math.round(h * scale)) })
  const draw = canvas.getContext('2d')!
  draw.imageSmoothingQuality = 'high'
  draw.drawImage(from, (from.width - w) / 2, (from.height - h) / 2, w, h, 0, 0, canvas.width, canvas.height)
  from.close()
  return canvas.toDataURL(kind, 0.92)
}
/** What the server takes of one. */
export const dataOf = (url: string) => url.slice(url.indexOf(',') + 1)
