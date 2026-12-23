# Changelog

## 0.2.1

- Render rooms in 28 % less time than 0.2.0, in total over 32 residential scenes (WebAssembly, one
  thread). Exterior times stay within 1 %. All 64 compared images keep their bytes.

## 0.2.0

- Filter finishes along the longer axis of the pixel footprint, with at most eight samples. Planks,
  joints and weaves stay sharper on surfaces seen at a grazing angle. **Images with filtered finishes
  get new bytes**, so refresh stored digests. Other images keep theirs.
- Render rooms 1.55 times and exteriors 1.10 times as fast as 0.1.1, in total over 32 residential scenes.
  Opaque room surfaces are shaded once, after visibility is final.

## 0.1.1

- Document use cases, limits and measured performance. The renderer is unchanged.

## 0.1.0

- Render perspective and orthographic stills to RGBA8 with per-sample entity IDs.
- Encode indexed geometry, shared textures, cutouts and glazing with `pack()`.
- Include the WebAssembly module and TypeScript declarations.
