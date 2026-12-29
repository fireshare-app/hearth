// A clip or picture in a window of its own. What it shows is in its address: it can ask the
// app for nothing.
import './popout.css'

type Shown = { title: string; video: boolean; ways: string[]; at: number }
const place = document.getElementById('shown')!
const { title, video, ways, at } = JSON.parse(decodeURIComponent(location.hash.slice(1))) as Shown
document.title = title

const failed = () => { place.textContent = 'This can\'t be shown. Open it in the app again.' }
if (video) {
  const v = document.createElement('video')
  let way = 0
  Object.assign(v, { controls: true, autoplay: true, disablePictureInPicture: true })
  v.setAttribute('controlsList', 'nodownload noremoteplayback')
  // A copy this PC can play, where it can't play the original.
  v.addEventListener('error', () => { if (++way < ways.length) v.src = ways[way]; else failed() })
  v.addEventListener('loadedmetadata', () => { if (at > 0 && at < v.duration - 1) v.currentTime = at }, { once: true })
  v.src = ways[0]
  place.append(v)
} else {
  const i = new Image()
  let way = 0
  i.addEventListener('error', () => { if (++way < ways.length) i.src = ways[way]; else failed() })
  Object.assign(i, { alt: title, draggable: false, src: ways[0] })
  i.addEventListener('dblclick', () => void (document.fullscreenElement ? document.exitFullscreen() : place.requestFullscreen()))
  place.append(i)
}
