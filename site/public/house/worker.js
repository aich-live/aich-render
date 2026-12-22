// Render the house away from the page's main thread.
// Keep the sample IDs here so a click needs one small message.
import { load, render } from '../kernel/index.js'

let parts, front, columns

async function start() {
  const [pack] = await Promise.all([fetch('./scene.pack'), load()])
  if (!pack.ok) throw Error('Scene unavailable')
  const stream = pack.body.pipeThrough(new DecompressionStream('gzip'))
  parts = new Uint8Array(await new Response(stream).arrayBuffer())
}
const ready = start()

onmessage = async ({ data }) => {
  try {
    await ready
    if (data.pick) {
      postMessage({ id: front[data.pick[1] * columns + data.pick[0]] })
      return
    }
    const before = performance.now()
    const image = render(parts, data.view)
    const ms = performance.now() - before
    front = image.front
    columns = image.width * image.scale
    const { rgba, width, height, scale } = image
    postMessage({ rgba, width, height, scale, ms }, [rgba.buffer])
  } catch (error) {
    postMessage({ error: String(error) })
  }
}
