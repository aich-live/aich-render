// Run from a clean checkout on the benchmark host with Node 22+ and the Wasm target.
// Arguments are directories of synthetic/template parts.bin and view.json pairs.
import { execFileSync } from 'node:child_process'
import { mkdtempSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import assert from 'node:assert/strict'

const base = 'eaa6bd2fbee25d081d2880cf06452dc09bd70622'
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()
const head = git('rev-parse', 'HEAD')
const target = process.env.CARGO_TARGET_DIR
const run = (cmd, args, cwd) => execFileSync(cmd, args, { cwd, stdio: 'inherit' })

function fixture(path) {
  const view = JSON.parse(readFileSync(join(path, 'view.json'), 'utf8'))
  const parts = readFileSync(join(path, 'parts.bin'))
  const { camera, frame } = view
  assert.ok(parts.length && camera.width === 800 && camera.height === 600, path)
  assert.ok(frame.width === 400 && frame.height === 300, path)
  assert.ok(['perspective', 'orthographic'].includes(camera.projection), path)
  return { path, view, parts, room: camera.projection === 'perspective' }
}

// Only the disposable single-threaded Wasm build contains these counters.
const counters = `
#[link(wasm_import_module = "env")]
extern "C" {
    fn mark(stage: u32);
    fn totals(rays: f64, nodes: f64, triangles: f64);
}
static mut RAYS: u64 = 0;
static mut NODES: u64 = 0;
static mut TRIANGLES: u64 = 0;
fn flush() {
    unsafe {
        totals(RAYS as f64, NODES as f64, TRIANGLES as f64);
        RAYS = 0;
        NODES = 0;
        TRIANGLES = 0;
    }
}
`

function instrument(dir) {
  function edit(file, changes) {
    const path = join(dir, 'src/preview', file)
    let source = readFileSync(path, 'utf8')
    for (const [anchor, prefix] of changes) {
      assert.equal(source.split(anchor).length, 2, anchor)
      source = source.replace(anchor, prefix + '\n' + anchor)
    }
    writeFileSync(path, source)
  }
  const mark = i => `unsafe { crate::preview::mark(${i}); }`
  edit('mod.rs', [
    ['if view.room && threads >= 3 {', mark(0)],
    ['mod finish;', counters],
    ['(pixels, shadow, view.room.then(build))', mark(1)],
    ['let sky = tree.map', mark(2)],
    ['let pass = shade::Pass', mark(5) + '\nflush();']
  ])
  edit('sky.rs', [
    ['let mut samples = vec!', mark(3)],
    ['let mut values: Vec<_>', mark(4)]
  ])
  edit('tree.rs', [
    ['if self.faces.is_empty() {', 'unsafe { super::RAYS += 1; }'],
    ['let node = &self.nodes[child.index as usize];', 'unsafe { super::NODES += 1; }'],
    ['let start = child.index as usize;', 'unsafe { super::TRIANGLES += child.count as u64; }']
  ])
}

async function build(rev, profile) {
  const dir = mkdtempSync(join(tmpdir(), 'aich-interior-'))
  const archive = execFileSync('git', ['archive', rev, 'src', '.cargo', 'Cargo.toml', 'Cargo.lock',
    'index.js', 'package.json'])
  execFileSync('tar', ['-xf', '-'], { cwd: dir, input: archive })
  // Archives retain commit timestamps even when the shared target is newer.
  const root = join(dir, 'src/lib.rs')
  writeFileSync(root, readFileSync(root))
  if (profile) instrument(dir)
  run('cargo', ['build', '--locked', '--release', '--target', 'wasm32-unknown-unknown'], dir)
  const bytes = readFileSync(join(target, 'wasm32-unknown-unknown/release/aich_render.wasm'))
  writeFileSync(join(dir, 'render.wasm'), bytes)
  const api = await import(pathToFileURL(join(dir, 'index.js')))
  const instantiate = WebAssembly.instantiate
  let memory
  const counts = [0, 0, 0]
  const times = []
  const mark = i => { times[i] = performance.now() }
  const totals = (...values) => counts.splice(0, 3, ...values)
  try {
    WebAssembly.instantiate = async data => {
      const result = await instantiate(data, { env: { mark, totals } })
      memory = result.instance.exports.memory
      return result
    }
    await api.load()
  } finally {
    WebAssembly.instantiate = instantiate
  }
  return { rev, api, counts, times, memory, measurements: [] }
}

function render(model, scene) {
  model.counts.fill(0)
  model.times.length = 0
  const start = performance.now()
  const { rgba, front } = model.api.render(scene.parts, scene.view)
  const end = performance.now()
  if (!scene.expected) {
    assert.ok(front.some(Boolean), 'empty frame ' + scene.path)
    scene.expected = { rgba, front }
  }
  for (const [name, data] of Object.entries({ rgba, front })) {
    const ref = scene.expected[name]
    const actual = Buffer.from(data.buffer, data.byteOffset, data.byteLength)
    const expected = Buffer.from(ref.buffer, ref.byteOffset, ref.byteLength)
    assert.ok(actual.equals(expected), [scene.path, model.rev, name].join(' '))
  }
  if (model.times.length) {
    const [a, b, c, d, e, f] = model.times
    const [rays, nodes, triangles] = model.counts
    if (scene.room) assert.ok(rays > 0 && triangles > 0, 'no sky work ' + scene.path)
    console.log(model.rev, scene.path, { rays, nodes, triangles, setup: a - start,
      raster: b - a, tree: c - b, cells: scene.room ? d - c : 0, probes: scene.room ? e - d : 0,
      filter: scene.room ? f - e : 0, resolveAndCopy: end - f })
  }
  return end - start
}

function median(values) {
  const sorted = values.toSorted((a, b) => a - b)
  return (sorted[Math.floor((sorted.length - 1) / 2)] + sorted[Math.floor(sorted.length / 2)]) / 2
}

async function main() {
  const scenes = process.argv.slice(2).map(fixture)
  assert.ok(scenes.some(s => s.room) && scenes.some(s => !s.room), 'need interior and exterior fixtures')
  assert.ok(target && target.startsWith('/'), 'need absolute CARGO_TARGET_DIR')
  assert.ok(!git('status', '--porcelain', '--untracked-files=no'), 'dirty tracked files')
  console.log({ head, base, node: process.version })
  const revisions = [base, ...git('rev-list', '--reverse', base + '..' + head,
    '--', 'src/preview', ':(exclude)src/preview/tree/tests.rs')
    .split('\n').filter(Boolean)]
  assert.ok(revisions.length > 1, 'missing candidate')
  try {
    await benchmark(revisions, scenes)
  } finally {
    // Rebuild the normal module in the shared target even after a comparison fails.
    run('npm', ['test'], process.cwd())
  }
}

async function benchmark(revisions, scenes) {
  const models = []
  for (const rev of revisions) models.push(await build(rev, false))
  for (const scene of scenes) {
    for (const model of models) render(model, scene)
    const samples = models.map(() => [])
    for (let round = 0; round < 5; round++) {
      for (let j = 0; j < models.length; j++) {
        const i = (round + j) % models.length
        samples[i].push(render(models[i], scene))
      }
    }
    models.forEach((model, i) => {
      const ms = median(samples[i])
      model.measurements.push({ room: scene.room, ms })
      console.log(model.rev, scene.path, { ms, samples: samples[i], bytes: model.memory.buffer.byteLength })
    })
    delete scene.expected
  }
  report(models)
  await profiles(revisions, scenes, models[0])
}

async function profiles(revisions, scenes, baseline) {
  for (const rev of revisions) {
    const profile = await build(rev, true)
    for (const scene of scenes) {
      render(baseline, scene)
      render(profile, scene)
      assert.ok(profile.times.length, 'missing stage markers')
      delete scene.expected
    }
  }
}

function report(models) {
  const time = (m, room) => median(m.measurements.filter(x => x.room === room).map(x => x.ms))
  const [ref] = models
  for (const m of models.slice(1)) {
    const speedup = time(ref, true) / time(m, true)
    const exteriorRatio = time(m, false) / time(ref, false)
    const memoryRatio = m.memory.buffer.byteLength / ref.memory.buffer.byteLength
    console.log(m.rev, { speedup, exteriorRatio, memoryRatio })
    if (m === models.at(-1) && (speedup < 2 || exteriorRatio > 1.03 || memoryRatio > 1.10)) {
      console.error('Performance target missed')
      process.exitCode = 1
    }
  }
}

main().catch(error => {
  console.error('not assessed', error.message)
  process.exitCode = 1
})
