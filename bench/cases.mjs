// Inputs for the shared performance check of aich-live/.github. The size is the number of triangles.
// The scene is a synthetic floor of twelve furnished rooms with one record a part, as a building model has.
const across = 4
const roomM = 4

/** Twelve triangles with outward normals, in metres. */
function box(id, [x, y, z], [w, h, d], factor, blend = 0) {
  const positions = []
  const normals = []
  const indices = []
  for (let axis = 0; axis < 3; axis++) {
    for (const side of [0, 1]) {
      const first = positions.length / 3
      for (const [u, v] of side ? [[0, 0], [1, 0], [1, 1], [0, 1]] : [[0, 0], [0, 1], [1, 1], [1, 0]]) {
        const corner = [0, 0, 0]
        corner[axis] = side
        corner[(axis + 1) % 3] = u
        corner[(axis + 2) % 3] = v
        positions.push(x + corner[0] * w, y + corner[1] * h, z + corner[2] * d)
        normals.push(...[0, 1, 2].map(i => i === axis ? 2 * side - 1 : 0))
      }
      indices.push(first, first + 1, first + 2, first, first + 2, first + 3)
    }
  }
  return { id, positions, normals, indices, factor, blend }
}

/** Floor, ceiling, one long wall, one wall with a glazed opening, and room for furniture. */
function room(at) {
  const x = at % across * roomM
  const z = Math.floor(at / across) * roomM
  const wall = [0.8, 0.78, 0.74, 1]
  const id = 1000 * (at + 1)
  return [
    box(id, [x, -0.2, z], [roomM, 0.2, roomM], [0.5, 0.36, 0.22, 1]),
    box(id + 6, [x, 2.8, z], [roomM, 0.2, roomM], wall),
    box(id + 1, [x, 0, z], [0.1, 2.8, roomM], wall),
    box(id + 2, [x + 0.1, 0, z], [1, 2.8, 0.1], wall),
    box(id + 3, [x + 2.6, 0, z], [1.4, 2.8, 0.1], wall),
    box(id + 4, [x + 1.1, 0, z], [1.5, 0.9, 0.1], wall),
    box(id + 5, [x + 1.1, 0.9, z + 0.04], [1.5, 1.9, 0.02], [0.7, 0.8, 0.85, 0.3], 2)
  ]
}

function scene(triangles) {
  const parts = Array.from({ length: 12 }, (_, at) => room(at)).flat()
  for (let i = 0; parts.length < triangles / 12; i++) {
    const at = i % 12
    const place = Math.floor(i / 12)
    const x = at % across * roomM + 0.3 + place * 0.37 % 3.4
    const z = Math.floor(at / across) * roomM + 0.4 + place * 0.61 % 3.2
    const size = [0.06 + place % 5 * 0.03, 0.1 + place % 7 * 0.1, 0.06 + place % 3 * 0.05]
    parts.push(box(100000 + i, [x, place * 0.23 % 1.1, z], size, [0.2 + at / 20, 0.4, 0.5, 1]))
  }
  return parts
}

/** Two samples an axis for each pixel of the frame, as for a stored picture. */
function view(position, target, [width, height], verticalFovDeg) {
  const camera = { position, target, up: [0, 1, 0], width: 2 * width, height: 2 * height, nearM: 0.05, farM: 80,
    projection: 'perspective', verticalFovDeg }
  const lightCamera = { position: [-6, 25, 22], target: [8, 0, 6], up: [0, 1, 0], width: 1024, height: 1024,
    nearM: 0.1, farM: 80, projection: 'orthographic', verticalSpanM: 26 }
  return { camera, lightCamera, frame: { width, height }, raster: 'banded' }
}

/**
 * Most of the linear memory holds the samples of the frame, whatever the scene.
 * It grows in steps, and V8 may collect at each of them: three times in the view from outside.
 */
const picture = (seen, bytesPerItem) => ({
  limits: { bytesPerItem, collections: 5 },
  async prepare({ load, pack, render }, size) {
    await load()
    return { render, parts: pack(scene(size)) }
  },
  run: ({ render, parts }) => render(parts, seen)
})

export default [
  {
    // Every changed scene is packed again before its first picture.
    name: 'pack a scene',
    size: 24000,
    prepare: ({ pack }, size) => ({ pack, parts: scene(size) }),
    run: ({ pack, parts }) => pack(parts)
  },
  {
    // The usual picture of a whole building.
    name: 'picture from outside',
    size: 24000,
    ...picture(view([-7, 13, 24], [8, 0, 6], [400, 300], 36), 4200)
  },
  {
    // The dearest picture for its pixels: sky light reaches the room through one window.
    name: 'picture of a room',
    size: 24000,
    ...picture(view([3.6, 1.6, 3.7], [1.5, 1.1, 0], [200, 150], 65), 3200)
  }
]
