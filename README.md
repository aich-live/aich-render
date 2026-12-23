# aich-render

Render a still image and pick visible entities from the same camera samples.

[![Single-storey house rendered by the WebAssembly rasterizer](https://raw.githubusercontent.com/aich-live/aich-render/main/docs/demo.webp)](https://render.aich.live)

**[Live demo](https://render.aich.live)** · [Guide](https://render.aich.live/guide) · [Examples](https://render.aich.live/examples) · [API](https://render.aich.live/api) · [Validation](https://render.aich.live/validation)

**Speed:** 7.4 to 19.6 times as fast as the same algorithm in TypeScript (median by view), with identical bytes. [Conditions and more figures](#performance)

## What it does

A WebAssembly rasterizer draws indexed triangles with textures, cutouts and glazing.
The preview model uses one sun, one approximate bounce of sky light in perspective views,
and screen-space contact shading. Orthographic views use constant ambient light.
There is no path tracing.

## Why use it

<!-- #region why -->
- **No GPU or browser.** One Wasm module renders in Node.js, a worker thread or a browser tab,
  with no native addon and no runtime dependencies. The archive is 128 KB.
- **The same bytes on every machine.** Linux x64 and arm64, macOS and Windows produce identical
  pixels in CI, so a stored digest can prove that an image is current.
- **Every sample knows its entity.** One pass returns the picture and the ID in front at each
  sample. Labels, legends and click targets need no second render and cannot drift from the pixels.
- **Made for building interiors and sections.** Sky light through openings, sun shadows, glazing,
  leaf cutouts, filtered finishes and horizontal cuts are built in.

It is a preview renderer. Use a path tracer for photorealistic images, and a GPU for animation.
<!-- #endregion why -->

## Performance

<!-- #region performance -->
Median time for one 400 × 300 image with four samples per pixel, on one thread of an
Intel Core i3-8100B, measured with version 0.1.1. Both renderers produced byte-identical RGBA.

| View | TypeScript | aich-render | Speedup, median (lowest) |
| --- | ---: | ---: | ---: |
| Exterior | 4.97 s | 0.21 s | 19.6× (13.4×) |
| Isometric | 3.73 s | 0.19 s | 19.3× (14.0×) |
| Plan section | 4.34 s | 0.26 s | 16.9× (11.6×) |
| Interior | 11.57 s | 1.60 s | 7.4× (5.3×) |

Eight residential scenes. The TypeScript renderer implements the same algorithm.
Its time includes decoding a GLB file, and the packed scene is prepared in advance.
<!-- #endregion performance -->

## Install

```sh
npm install aich-render
```

Use Node.js 22+ with ES modules, or a browser with WebAssembly SIMD128. The archive includes the Wasm binary and TypeScript declarations.
For direct browser imports, serve `index.js` beside `render.wasm` over HTTP.

## Quick start

<!-- #region quick -->
The six faces of the box share ID 1. A blue window sits just in front of its positive Z face.
The middle sample picks the window even though the wall shows through it.

```js
import { load, pack, render } from 'aich-render'

await load()
function quad(id, positions, normal, factor, blend = 0) {
  return {
    id, positions, normals: Array(4).fill(normal).flat(),
    indices: [0, 1, 2, 0, 2, 3], factor, blend
  }
}

const corners = [
  [-1,-1,-1], [1,-1,-1], [1,1,-1], [-1,1,-1],
  [-1,-1,1], [1,-1,1], [1,1,1], [-1,1,1]
]
const faces = [
  [[4,5,6,7], [0,0,1]], [[1,0,3,2], [0,0,-1]],
  [[5,1,2,6], [1,0,0]], [[0,4,7,3], [-1,0,0]],
  [[7,6,2,3], [0,1,0]], [[0,1,5,4], [0,-1,0]]
]
const box = faces.map(([ids, normal]) =>
  quad(1, ids.flatMap(i => corners[i]), normal, [0.54, 0.24, 0.09, 1]))
const pane = quad(2, [
  -0.75,-0.6,1.01, 0.75,-0.6,1.01, 0.75,0.6,1.01, -0.75,0.6,1.01
], [0,0,1], [0.04, 0.36, 0.76, 0.72], 1)

const camera = {
  position: [2, 1.6, 5], target: [0, 0, 0], up: [0, 1, 0],
  width: 400, height: 300, nearM: 0.1, farM: 20,
  projection: 'perspective', verticalFovDeg: 36
}
const lightCamera = {
  ...camera, position: [-3, 6, 4], projection: 'orthographic', verticalSpanM: 5
}
const frame = render(pack([...box, pane]), {
  camera, lightCamera, frame: { width: 400, height: 300 }, raster: 'banded'
})
const id = frame.front[150 * camera.width + 200] // 2
```
<!-- #endregion quick -->

## API

<!-- #region api -->
### load()

Returns a promise for initialization. Repeated calls share one instance per module.

### pack(primitives)

Encodes an array of indexed triangle meshes as a new `Uint8Array`. Positions and normals are
flat XYZ arrays. Indices are zero-based. Supply a normal transform separately for rotated or
scaled geometry. Invalid array lengths, indices and texture references throw.

### render(parts, view)

After loading, call synchronously with packed bytes and a JSON-compatible view.
Returns `{ width, height, rgba, scale, front }`. The two typed arrays are independent copies.
`rgba` holds opaque RGBA8 pixels in row-major order from the top left. `front` holds unsigned
32-bit IDs at camera resolution. ID 0 means background. For frame pixel (x, y), its top-left
sample is at `(y * scale) * (width * scale) + x * scale`. Scale is 1 or 2.
Invalid input throws. A later render can reuse the loaded module.
<!-- #endregion api -->

See the [scene and view specification](docs/format.md) for the byte layout and field units.

## Worked examples

To display the quick start in a browser, set a canvas to the frame dimensions and call
`context.putImageData(new ImageData(new Uint8ClampedArray(frame.rgba), frame.width, frame.height), 0, 0)`.

For a horizontal section, use an orthographic camera with `verticalSpanM: 4` and set
`cutY: 0` on the view. Only geometry below world Y = 0 remains visible.

## Validation

<!-- #region validation -->
Rust fixtures cover projection, depth ties, textures, glazing, sky visibility and sections.
Node compares the complete Wasm frame with a threaded native render. Package tests read back
binary records, exercise malformed input and recovery, and check linear memory after warmup.

## Limits

Each input is limited to 256 MiB. Each camera allows up to 4096 samples per axis and
4,194,304 samples total. Geometry, overdraw and intermediate buffers also consume memory.
Use bounded scenes. Wasm renders synchronously on one thread.

## Determinism and platforms

Primitive order affects depth ties. Preserve record order and numeric precision.
CI installs one archive offline on Linux x64 and arm64, macOS and Windows. It checks fixed SHA-256
digests of dimensions, scale, RGBA and sample IDs for four synthetic views.
See the [benchmark](https://github.com/aich-live/aich-render/blob/main/docs/benchmark.md) for method and limits.
<!-- #endregion validation -->

## Development

```sh
rustup target add wasm32-unknown-unknown
npm ci
npm test
npm run site:build
npm pack
npm run packed
```

The native Rust entry point is `aich_render::preview::render(parts, view_json, threads)`.
Tags matching the package version (for example `v0.1.1`) release the verified archive with `SHA256SUMS`.

## License

MIT OR Apache-2.0. See LICENSE-MIT, LICENSE-APACHE and NOTICE.
