<script setup>
// Render the guide's scene once. Map CSS coordinates back to camera samples
// so picking remains aligned when the canvas shrinks on narrow screens.
import { onMounted, ref } from 'vue'

const canvas = ref(null)
const label = ref('Rendering…')
let frame

onMounted(async () => {
  try {
    const url = '/kernel/example.js'
    const scene = await import(/* @vite-ignore */ url)
    frame = scene.frame
    const bytes = new Uint8ClampedArray(frame.rgba)
    const pixels = new ImageData(bytes, frame.width, frame.height)
    canvas.value.getContext('2d').putImageData(pixels, 0, 0)
    describe(scene.id)
  } catch {
    label.value = 'Unable to render the example.'
  }
})

function describe(id) {
  label.value = ['Background', 'Box', 'Window'][id] + ' · ID ' + id
}

function pick(event) {
  if (!frame) return
  const rect = canvas.value.getBoundingClientRect()
  const x = Math.floor((event.clientX - rect.left) * frame.width / rect.width)
  const y = Math.floor((event.clientY - rect.top) * frame.height / rect.height)
  describe(frame.front[y * frame.width + x])
}
</script>

<template>
  <figure>
    <canvas ref="canvas" width="400" height="300" @click="pick"
      style="max-width: 100%; cursor: crosshair" aria-label="Brown box with a blue window" />
    <figcaption aria-live="polite">{{ label }}</figcaption>
  </figure>
</template>
