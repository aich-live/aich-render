<script setup>
// Explore one packed house in three views. A drag renders one sample per pixel,
// and a pause renders four. Clicks read the entity in front from the last image.
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'

const views = [['exterior', 'Exterior'], ['interior', 'Interior'], ['section', 'Section']]
const canvas = ref(null)
const mode = ref('exterior')
const angle = ref(0)
const height = ref(1.4)
const room = ref(0)
const rooms = ref([])
const status = ref('Loading the house (1.3 MB)…')
const picked = ref('Click any part of the image')
let scene, worker, busy, waiting, settle, scale = 2

const size = computed(() => mode.value === 'interior' ? [480, 360] : [640, 480])

function rotate({ position, target, ...camera }, degrees) {
  const turn = degrees * Math.PI / 180, c = Math.cos(turn), s = Math.sin(turn)
  const x = position[0] - target[0], z = position[2] - target[2]
  return { ...camera, target, position: [target[0] + c * x + s * z, position[1], target[2] - s * x + c * z] }
}

function view(samples) {
  const [width, rows] = size.value
  const source = mode.value === 'exterior' ? rotate(scene.exterior, angle.value) :
    mode.value === 'section' ? scene.section : scene.rooms[room.value].camera
  return {
    camera: { ...source, width: width * samples, height: rows * samples },
    lightCamera: scene.light, frame: { width, height: rows }, raster: 'banded',
    ...(mode.value === 'section' ? { cutY: height.value } : {})
  }
}

function send(samples) {
  if (!scene) return
  if (busy) { waiting = samples; return }
  busy = true
  worker.postMessage({ view: view(samples) })
}

function change() {
  clearTimeout(settle)
  send(1)
  settle = setTimeout(() => send(2), 250)
}

function receive({ data }) {
  if (data.error) { status.value = 'This browser could not render the house.'; return }
  if (data.id !== undefined) {
    picked.value = data.id ? scene.labels[data.id - 1].join(' · ID ') : 'Background'
    return
  }
  busy = false
  scale = data.scale
  canvas.value.width = data.width
  canvas.value.height = data.height
  const pixels = new ImageData(new Uint8ClampedArray(data.rgba.buffer), data.width, data.height)
  canvas.value.getContext('2d').putImageData(pixels, 0, 0)
  status.value = `${data.width} × ${data.height}, ${scale * scale} sample${scale > 1 ? 's' : ''} per pixel, ` +
    `${Math.round(data.ms)} ms in this browser`
  if (waiting) { const next = waiting; waiting = undefined; send(next) }
}

function pick(event) {
  if (!scene || busy) return
  const box = canvas.value.getBoundingClientRect()
  const x = Math.floor((event.clientX - box.left) * canvas.value.width / box.width)
  const y = Math.floor((event.clientY - box.top) * canvas.value.height / box.height)
  worker.postMessage({ pick: [x * scale, y * scale] })
}

onMounted(async () => {
  try {
    const url = '/house/worker.js'
    worker = new Worker(url, { type: 'module' })
    worker.onmessage = receive
    worker.onerror = () => { status.value = 'This browser could not render the house.' }
    scene = await (await fetch('/house/scene.json')).json()
    rooms.value = scene.rooms.map(item => item.name)
    send(2)
  } catch { status.value = 'The house could not be loaded.' }
})
onBeforeUnmount(() => { clearTimeout(settle); worker?.terminate() })
watch(mode, () => { picked.value = 'Click any part of the image'; send(2) })
watch(room, () => send(2))
watch([angle, height], change)
</script>

<template>
  <figure class="house">
    <div class="bar">
      <button v-for="[id, name] in views" :key="id" type="button" :aria-pressed="mode === id"
        @click="mode = id">{{ name }}</button>
      <label v-if="mode === 'exterior'">Rotate
        <input v-model.number="angle" type="range" min="-180" max="180" step="5"></label>
      <label v-else-if="mode === 'section'">Cut at {{ height.toFixed(1) }} m
        <input v-model.number="height" type="range" min="0.2" max="6" step="0.1"></label>
      <label v-else>Room
        <select v-model.number="room"><option v-for="(name, i) in rooms" :key="name" :value="i">{{ name }}</option></select>
      </label>
    </div>
    <canvas ref="canvas" width="640" height="480" @click="pick" aria-label="Rendered house. Click to identify a part." />
    <figcaption><strong aria-live="polite">{{ picked }}</strong><span>{{ status }}</span></figcaption>
  </figure>
</template>

<style scoped>
.house { margin: 24px 0; }
.bar { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 8px; }
.bar button { padding: 4px 14px; border: 1px solid var(--vp-c-divider); border-radius: 6px; }
.bar button[aria-pressed="true"] { background: var(--vp-c-brand-soft); border-color: var(--vp-c-brand-1); }
.bar label { display: flex; align-items: center; gap: 8px; margin-left: auto; font-size: 14px; }
.bar select { max-width: 220px; padding: 3px 6px; border: 1px solid var(--vp-c-divider); border-radius: 6px; }
canvas { width: 100%; aspect-ratio: 4 / 3; border-radius: 8px; background: #f5f1ea; cursor: crosshair; }
figcaption { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 16px; font-size: 14px; }
figcaption span { color: var(--vp-c-text-2); }
</style>
