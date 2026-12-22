// RGBA is resolved at frame size. Entity IDs use camera resolution,
// with zero for the backdrop and scale samples per axis.
export interface Frame {
  width: number
  height: number
  rgba: Uint8Array
  scale: 1 | 2
  front: Uint32Array
}

export function load(): Promise<void>
export function render(parts: Uint8Array, view: object): Frame

type Floats = readonly number[] | Float32Array | Float64Array
type Texture = {
  uv: Floats
  wrap?: readonly [number, number]
} & (
  | { width: number, height: number, rgba: Uint8Array, filtered?: boolean, reference?: never }
  | { reference: number, rgba?: never }
)

export interface Primitive {
  id: number
  positions: Floats
  normals: Floats
  indices: readonly number[] | Uint16Array | Uint32Array
  colors?: Floats
  texture?: Texture
  blend?: 0 | 1 | 2
  factor?: Floats
  cutoff?: number
  matrix?: Floats
  normalMatrix?: Floats
}

export function pack(primitives: readonly Primitive[]): Uint8Array
