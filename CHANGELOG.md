# Changelog

## 0.2.0

- Filter finishes along the longer axis of the pixel footprint, with at most eight samples. Planks,
  joints and weaves stay sharper on surfaces seen at a grazing angle. **Images with filtered finishes
  get new bytes**, so refresh stored digests. Other images keep theirs.
- Render rooms faster. Opaque surfaces are shaded once, after visibility is final.

## 0.1.1

- Document use cases, limits and measured performance. The renderer is unchanged.

## 0.1.0

- Render perspective and orthographic stills to RGBA8 with per-sample entity IDs.
- Encode indexed geometry, shared textures, cutouts and glazing with `pack()`.
- Include the WebAssembly module and TypeScript declarations.
