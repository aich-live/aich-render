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
