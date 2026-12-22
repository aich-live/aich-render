// Exercise the public entry point in both the checkout and an offline install.
// Capture the instance only during initialization to observe its memory high-water mark.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import test from 'node:test'
import { load, pack, render } from 'aich-render'

const triangle = {
  id: 70001,
  positions: [-2, -2, 0, 2, -2, 0, 0, 2, 0],
  normals: [0, 0, 1, 0, 0, 1, 0, 0, 1],
  indices: [0, 1, 2],
  factor: [1, 0, 0, 1]
}
const camera = {
  position: [0, 0, 2], target: [0, 0, 0], up: [0, 1, 0], width: 3, height: 3,
  nearM: 1, farM: 4, verticalSpanM: 3, projection: 'orthographic'
}
const view = { camera, lightCamera: camera, frame: { width: 3, height: 3 }, raster: 'banded' }
const parts = pack([triangle])
let memory
const instantiate = WebAssembly.instantiate
try {
  WebAssembly.instantiate = async (...args) => {
    const result = await instantiate(...args)
    memory = result.instance.exports.memory
    return result
  }
  await load()
} finally {
  WebAssembly.instantiate = instantiate
}

test('read both records with unaligned doubles, colours, UVs and a shared texture', () => {
  const uv = [0, 0, 1, 0, 0, 1]
  const rgba = Uint8Array.of(23, 21, 19, 255)
  const colors = Array(12).fill(0.5)
  const texture = { uv, width: 1, height: 1, rgba, filtered: true }
  const bytes = pack([{ ...triangle, colors, texture }, { ...triangle, texture: { uv, reference: 0 } }])
  const data = new DataView(bytes.buffer)
  let at = 0
  function read(method, stride, expected) {
    for (const x of expected) {
      assert.equal(data[method](at, true), x)
      at += stride
    }
  }
  const matrix = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]
  for (const flag of [3, 4]) {
    read('getUint32', 4, [70001, 3, 3, flag, flag === 3 ? 1 : 0, 0, 1, 1, 10497, 10497])
    read('getFloat64', 8, [1, 0, 0, 1, -1, ...matrix, ...matrix.slice(0, 11)])
    read('getFloat32', 4, [...triangle.positions, ...triangle.normals])
    read('getUint32', 4, triangle.indices)
    read('getFloat32', 4, uv)
    if (flag === 3) {
      read('getFloat32', 4, colors)
      read('getUint8', 1, rgba)
    } else read('getUint32', 4, [0])
  }
  assert.equal(at, bytes.length)
  assert.equal(render(bytes, view).front[4], triangle.id)
})

test('invalid input is rejected and the next frame is independent', () => {
  assert.throws(() => pack([{ ...triangle, indices: [0, 1, 3] }]), /index/)
  assert.throws(() => pack([{ ...triangle, texture: { reference: 0 } }]), /reference/)
  const expected = render(parts, view)
  const invalid = parts.slice()
  new DataView(invalid.buffer).setFloat32(296, NaN, true)
  assert.throws(() => render(invalid, view), /non-finite/)
  assert.throws(() => render(parts.slice(0, -1), view), /short/)
  assert.throws(() => render(parts, { ...view, frame: { width: 1, height: 3 } }), /frame/)
  assert.deepEqual(render(parts, view), expected)
})

test('repeated frames reuse linear memory after warmup', () => {
  const frame = { width: 32, height: 32 }
  const large = { ...view, frame, camera: { ...camera, ...frame } }
  for (let i = 0; i < 16; i++) render(parts, large)
  const size = memory.buffer.byteLength
  for (let i = 0; i < 256; i++) {
    assert.equal(render(parts, large).front[16 * 32 + 16], triangle.id)
    assert.equal(memory.buffer.byteLength, size)
  }
})

function digest(scene, options) {
  const { width, height, scale, rgba, front } = render(scene, options)
  const words = values => {
    const bytes = Buffer.alloc(values.length * 4)
    values.forEach((v, i) => bytes.writeUInt32LE(v, i * 4))
    return bytes
  }
  return createHash('sha256').update(words([width, height, scale])).update(rgba).update(words(front))
    .digest('hex')
}

test('fixed frame digests for sunlit red, a black section and translucent blue', () => {
  assert.equal(digest(parts, view),
    'bd40e178897ef1c6346215b7a66fb400ea7f117d56bba2da284ba30abe648c51')
  const black = pack([{ ...triangle, factor: [0, 0, 0, 1] }])
  assert.equal(digest(black, { ...view, cutY: 0 }),
    'b35e4dde5b50b2367ac8f66e905d004b5b35eeb5c9babef8483cfb36fdb8f292')
  const pane = pack([{
    ...triangle, positions: [-10, -10, 0, 10, -10, 0, 0, 10, 0], blend: 1, factor: [0, 0, 1, 0.5]
  }])
  const perspective = { ...camera, projection: 'perspective', verticalFovDeg: 80 }
  assert.equal(digest(pane, { ...view, camera: perspective }),
    'd967e1b3045d50e86e40261743fc4994c9cc7ac0cb37c6a4d327daa97c7b6b34')
})
