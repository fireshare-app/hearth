// Pictures someone chooses for themselves or a server, made as small as they are kept, so that
// only that is sent.
export const PICTURES = 'image/png,image/apng,image/jpeg,image/webp,image/gif,image/avif'

/** The most a server takes of a picture that moves. */
const MOST_MOVING = 5 * 1024 * 1024

/** A picture that moves as it is, as a data: URL, for the server to make small. Null when it stands still. */
export async function moving(file: File): Promise<string | null> {
  const type = file.type === 'image/apng' ? 'image/png' : file.type
  if (!['image/png', 'image/gif', 'image/webp', 'image/avif'].includes(type)) return null
  try {
    const decoder = new ImageDecoder({ data: await file.arrayBuffer(), type })
    await decoder.tracks.ready
    const moves = decoder.tracks.selectedTrack?.animated
    decoder.close()
    if (!moves) return null
  } catch { return null } // Then `fitted` says what is wrong with it.
  if (file.size > MOST_MOVING) throw { code: 'file', text: 'An animated picture can be up to 5 MB. Choose a smaller one.' }
  return new Promise((done, failed) => {
    const reader = new FileReader()
    reader.onload = () => done(reader.result as string)
    reader.onerror = () => failed({ code: 'file', text: 'That file can\'t be read.' })
    reader.readAsDataURL(file)
  })
}

/** The middle of a picture in the shape of `width` to `height`, and no larger, as a data: URL. */
export async function fitted(file: File, width: number, height: number, kind: 'image/png' | 'image/webp' = 'image/webp'): Promise<string> {
  const from = await createImageBitmap(file).catch(() => { throw { code: 'file', text: 'That file isn\'t a picture Hearth can read.' } })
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
