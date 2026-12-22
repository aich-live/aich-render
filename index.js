// Load one import-free instance per realm. Never retain views over a call
// that may grow linear memory, including input allocation and rendering.
import { readFile } from 'node:fs/promises'

let module
let wasm
let loading

async function initialize() {
  const bytes = await readFile(new URL('./render.wasm', import.meta.url))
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
