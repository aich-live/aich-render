// Run from the gate's temporary package with the native frame example.
// Exercise recovery from rejected inputs and ownership across repeated renders.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { writeFileSync } from 'node:fs'
import test from 'node:test'
import { load, render } from './index.js'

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
  const view = { camera, lightCamera, frame: { width: 4, height: 4 }, packing: 'p2' }
  writeFileSync('parts.bin', parts)
  writeFileSync('view.json', JSON.stringify(view))
  const native = execFileSync(process.env.FRAME, ['parts.bin', 'view.json', '1', 'dump'])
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
