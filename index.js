// Load one import-free instance per realm. Never retain views over a call
// that may grow linear memory, including input allocation and rendering.

let module
let wasm
let loading

async function initialize() {
  const url = new URL('./render.wasm', import.meta.url)
  const bytes = url.protocol === 'file:'
    ? await (await import('node:fs/promises')).readFile(url)
    : await (await fetch(url)).arrayBuffer()
  const result = await WebAssembly.instantiate(bytes)
  module = result.module
  wasm = result.instance.exports
}

export function load() {
  return loading ??= initialize()
}

function failure() {
  const bytes = new Uint8Array(wasm.memory.buffer, wasm.error_ptr() >>> 0, wasm.error_len())
  return new Error(new TextDecoder().decode(bytes))
}

export function render(parts, view) {
  if (!wasm) throw new Error('Call await load() before render')
  if (!(parts instanceof Uint8Array)) throw new TypeError('Expected Uint8Array parts')
  const json = new TextEncoder().encode(JSON.stringify(view))
  if (parts.length > 256 << 20 || json.length > 256 << 20) throw new RangeError('Input exceeds 256 MiB')
  try {
    const address = wasm.allocate(parts.length, json.length) >>> 0
    if (!address) throw failure()
    new Uint8Array(wasm.memory.buffer, address, parts.length).set(parts)
    new Uint8Array(wasm.memory.buffer, wasm.view_ptr() >>> 0, json.length).set(json)
    if (!wasm.render()) throw failure()
    const width = wasm.width()
    const height = wasm.height()
    const scale = wasm.scale()
    const n = width * height
    const { buffer } = wasm.memory
    const rgba = new Uint8Array(buffer, wasm.rgba() >>> 0, n * 4).slice()
    const front = new Uint32Array(buffer, wasm.front() >>> 0, n * scale * scale).slice()
    return { width, height, rgba, scale, front }
  } catch (error) {
    // A trap leaves the instance unusable, so later calls get a new one.
    if (error instanceof WebAssembly.RuntimeError) wasm = new WebAssembly.Instance(module).exports
    throw error
  } finally {
    wasm.release()
  }
}

const identity = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1]

function check(ok, field) {
  if (!ok) throw new RangeError('Invalid ' + field)
}

function textureInfo(texture, previous) {
  if (!texture) return { flag: 0, width: 0, height: 0, size: 0 }
  const { reference, rgba, filtered = false } = texture
  if (reference !== undefined) {
    const source = previous[reference]
    check(Number.isInteger(reference) && source?.flag && rgba === undefined, 'texture reference')
    return { ...source, flag: source.flag <= 2 ? 2 : 4, size: 4 }
  }
  const { width, height } = texture
  for (const n of [width, height]) check(Number.isInteger(n) && n > 0 && n <= 2048, 'texture size')
  check(!filtered || (width === height && !(width & (width - 1))), 'filtered size')
  check(rgba instanceof Uint8Array && rgba.length === width * height * 4, 'texture bytes')
  return { flag: filtered ? 3 : 1, width, height, size: rgba.length }
}

function writeRecord(buffer, offset, p, info) {
  const { flag, width, height } = info
  const { positions, indices, normals, colors, texture, blend = 0 } = p
  const n = positions.length / 3
  const k = indices.length
  check(p.id > 0 && blend >= 0 && blend <= 2 && k <= 3000000 && k % 3 === 0, 'header')
  function uint(x) {
    check((x >>> 0) === x, 'unsigned integer')
    buffer.setUint32(offset, x, true)
    offset += 4
  }
  function floats(values, length, size = 4) {
    check(values?.length === length, 'attribute length')
    for (const x of values) {
      check(Number.isFinite(x) && (size === 8 || Number.isFinite(Math.fround(x))), 'float')
      if (size === 8) buffer.setFloat64(offset, x, true)
      else buffer.setFloat32(offset, x, true)
      offset += size
    }
  }
  const wrap = texture?.wrap ?? [10497, 10497]
  for (const v of [p.id, n, k, flag, colors ? 1 : 0, blend, width, height, wrap[0], wrap[1]]) uint(v)
  floats(p.factor ?? [1, 1, 1, 1], 4, 8)
  floats([p.cutoff ?? -1], 1, 8)
  floats(p.matrix ?? identity, 16, 8)
  floats(p.normalMatrix ?? identity.slice(0, 11), 11, 8)
  floats(positions, n * 3)
  floats(normals, n * 3)
  for (const i of indices) {
    check(i < n, 'index')
    uint(i)
  }
  if (flag) floats(texture.uv, n * 2)
  if (colors) floats(colors, n * 4)
  if (flag === 2 || flag === 4) uint(texture.reference)
  else if (flag) {
    new Uint8Array(buffer.buffer, offset, info.size).set(texture.rgba)
    offset += info.size
  }
  return offset
}

export function pack(primitives) {
  const textures = []
  let size = 0
  for (const p of primitives) {
    const info = textureInfo(p.texture, textures)
    textures.push(info)
    const stride = 24 + (info.flag ? 8 : 0) + (p.colors ? 16 : 0)
    size += 296 + stride * (p.positions.length / 3) + p.indices.length * 4 + info.size
    check(Number.isSafeInteger(size) && size <= 256 << 20, 'scene size')
  }
  const buffer = new DataView(new ArrayBuffer(size))
  let offset = 0
  for (const [i, p] of primitives.entries()) offset = writeRecord(buffer, offset, p, textures[i])
  return new Uint8Array(buffer.buffer)
}
