# Packed scene and view

## Record stream

Concatenate records in draw order, with no global header, separators, alignment padding or
terminator. Stop at the end of the buffer. An empty buffer draws the backdrop. All integers
are unsigned 32-bit little-endian. Floats are finite little-endian IEEE 754 binary32 (f32)
or binary64 (f64). Offsets are in bytes from the start of each record. Doubles may be unaligned.

| Offset | Type | Field |
| --- | --- | --- |
| 0 | u32 | Entity ID, 1 through 4294967295. Multiple records can share an ID. |
| 4 | u32 | Vertex count N |
| 8 | u32 | Index count K, a multiple of 3 up to 3,000,000 |
| 12 | u32 | Texture flag 0 through 4 |
| 16 | u32 | Vertex colors present, 0 or 1 |
| 20 | u32 | Blend mode 0, 1 or 2 |
| 24 | u32 | Texture width W in texels |
| 28 | u32 | Texture height H in texels |
| 32 | u32 | Wrap S (U axis) |
| 36 | u32 | Wrap T (V axis) |
| 40 | f64 × 4 | Linear RGBA factor, default [1,1,1,1] |
| 72 | f64 | Alpha cutoff, default -1 (disabled) |
| 80 | f64 × 16 | Column-major affine model matrix, default identity |
| 208 | f64 × 11 | First 11 entries of column-major normal matrix, default truncated identity |

At byte 296 append these tightly packed arrays in sequence. Each vertex uses the same index
in every attribute array. Triangles are double-sided.

1. Positions, N triples of f32 XYZ in local metres.
2. Normals, N triples of f32 XYZ in local space.
3. Indices, K u32 values in triangle order, each less than N.
4. For any nonzero texture flag, N pairs of f32 UV.
5. If colors are present, N quadruples of f32 linear RGBA.
6. Texture payload as specified below. The next record begins immediately afterward.

The byte count is 296 + 24N + 4K, plus 8N for UVs, 16N for colors and the payload length.
An untextured triangle with three vertices and no colors takes 380 bytes.

For row i = 0, 1, 2 the world position is
`m[i]*x + m[i+4]*y + m[i+8]*z + m[i+12]`. World Y points up.
Use the inverse transpose of the linear transform for normals. Store its three columns
as XYZ, zero, XYZ, zero, XYZ. Normals are interpolated before transformation and normalization.

## Materials

Use components in [0,1]. Multiply factor, interpolated vertex color and texture in linear light.
Missing multipliers are white. Discard alpha below cutoff. Mode 0 is opaque after cutoff.
In perspective, mode 1 composites partial alpha and mode 2 attenuates partial alpha by
`0.25 + 0.75 * (1 - abs(cos(angle)))^3` using the ray and face normal.
Orthographic views treat surviving samples as opaque. Only mode 0 casts sun shadows or
enters the sky probe mesh. The first equal-depth opaque hit wins. Transparent layers strictly
in front are composited far to near, with the last equal-depth layer on top.

| Flag | Payload |
| --- | --- |
| 0 | None. Set W and H to zero. |
| 1 | 4WH bytes of straight RGBA8, sRGB color and linear alpha |
| 2 | One u32 index of an earlier ordinary textured record |
| 3 | 4WH bytes of RGBA8 for a filtered greyscale finish |
| 4 | One u32 index of an earlier filtered record |

References are zero-based **record indices**. Repeat the source dimensions and supply fresh UVs.
W and H are 1 through 2048 for textures. X varies fastest, with UV (0,0) at the first texel.
Ordinary sampling floors the wrapped coordinate times the dimension, capped at the final texel.
Use 10497 for repeat, 33071 for clamp to edge or 33648 for mirrored repeat on each axis.
Filtered finishes require a square power of two. They use repeating linear-light mipmaps
with up to eight samples along the longer axis of the pixel footprint. Values are taken
from red, tinted by the factor. Use opaque greyscale texels without vertex colors for these
finishes since color filtering ignores vertex colors and texture alpha while cutoff can sample them.

## JavaScript encoder

Supply each primitive with `id`, `positions`, `normals` and `indices`. Optional fields are
`colors`, `factor`, `cutoff`, `blend` (default 0), `matrix`, `normalMatrix` and `texture`.
Use flat arrays in the order above. For inline data use
`{ uv, width, height, rgba, filtered, wrap }` with a Uint8Array for rgba.
For sharing use `{ uv, reference, wrap }`. The encoder infers counts, flags and shared dimensions.
The optional filtered flag defaults to false and wrap defaults to [10497,10497].

## View object

Pass a JSON object with required `camera`, `lightCamera` and `frame`.
Both cameras have the following fields. Use finite numbers, metres and square samples.

| Field | Meaning |
| --- | --- |
| position | Eye XYZ array in world space |
| target | Distinct world XYZ point in the forward direction |
| up | Nonzero XYZ direction independent of forward. Right is forward cross up. |
| width, height | Integer sample dimensions, 1–4096 each, product at most 4194304 |
| nearM, farM | Forward clipping depths in increasing order. Use positive nearM for perspective. |
| projection | String `perspective` or `orthographic` |
| verticalFovDeg | Required for perspective, full vertical field of view between 0 and 180 degrees |
| verticalSpanM | Required for orthographic, positive vertical extent |

The horizontal extent scales by width / height. Samples lie at pixel centers, starting at
the upper left. Use an orthographic lightCamera looking from the sun toward the scene.
Its extent and depth range define shadow coverage. The sun direction toward the light is
the normalized difference of its position and target.

Set `frame` to an object with positive integer width and height equal to the camera dimensions
or exactly half of both. Half dimensions resolve four display samples per pixel.
Optional `raster: "banded"` selects deferred orthographic shading and enables row partitioning
on threaded native renders. Omit it for the standard raster.
Optional numeric `cutY` requires an orthographic camera, discards samples at or above the
specified world height and disables the shadow pass. The light camera remains required.

The packed buffer and UTF-8 view JSON each have a 256 MiB limit.
