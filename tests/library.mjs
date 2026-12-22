// Compare Wasm with the threaded native frame example.
// Exercise recovery from rejected inputs and ownership across repeated renders.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { resolve } from 'node:path'
import test from 'node:test'
import { load, render } from 'aich-render'

function triangle(id, z, alpha) {
  const matrix = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, z, 1]
  const arrays = [
    Uint32Array.of(id, 3, 3, 0, 0, alpha < 1 ? 2 : 0, 0, 0, 0, 0),
    Float64Array.of(1, 0.3, 0, alpha, -1, ...matrix, ...matrix.slice(0, 11)),
    Float32Array.of(-2, -2, 0, 2, -2, 0, 0, 2, 0, 0, 0, 1, 0, 0, 1, 0, 0, 1),
    Uint32Array.of(0, 1, 2)
  ]
  return Buffer.concat(arrays.map(a => Buffer.from(a.buffer)))
}

test('two independent copies match the complete native frame', async () => {
  await load()
  const parts = Buffer.concat([triangle(1, 0, 1), triangle(70001, 0.5, 0.4)])
  const camera = {
    position: [0, 0, 2], target: [0, 0, 0], up: [0, 1, 0], width: 8, height: 8,
    nearM: 1, farM: 4, verticalFovDeg: 80, projection: 'perspective'
  }
  const lightCamera = { ...camera, projection: 'orthographic', verticalSpanM: 4 }
  const view = { camera, lightCamera, frame: { width: 4, height: 4 }, raster: 'banded' }
  const exe = process.platform === 'win32' ? 'frame.exe' : 'frame'
  const path = resolve(process.env.CARGO_TARGET_DIR || 'target', 'debug/examples', exe)
  const length = Buffer.alloc(4)
  length.writeUInt32LE(parts.length)
  const input = Buffer.concat([length, parts, Buffer.from(JSON.stringify(view))])
  const native = execFileSync(path, { input })
  assert.throws(() => render(parts, { ...view, cutY: 0 }), /orthographic/)
  assert.throws(() => render(parts.subarray(0, 20), view), /buffer|bytes|input/i)
  const first = render(parts, view)
  const second = render(parts, view)
  for (const { width, height, scale, rgba, front } of [first, second]) {
    assert.ok(front.includes(70001))
    const header = Uint32Array.of(width, height, scale)
    const bytes = Buffer.concat([Buffer.from(header.buffer), rgba, Buffer.from(front.buffer)])
    assert.deepEqual(bytes, native)
  }
  first.rgba.fill(0)
  first.front.fill(0)
  assert.ok(second.rgba.some(Boolean) && second.front.some(Boolean))
})

test('the quick start picks the window over the box', async () => {
  const { frame, id } = await import('../site/public/kernel/example.js')
  assert.equal(id, 2)
  assert.ok(frame.front.includes(1))
  assert.ok(frame.front.includes(0))
})
