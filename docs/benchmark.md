# Benchmark

## Against a TypeScript renderer

The reference is a CPU renderer in TypeScript with the same rasterizer, lighting and
filtering as aich-render 0.1.1. Every pair of images was compared, and one different RGBA byte
failed the run. Version 0.2.0 filters finishes differently, so its textured images differ.

| View | TypeScript median ms | aich-render median ms | Median speedup | Lowest speedup |
| --- | ---: | ---: | ---: | ---: |
| Exterior | 4973 | 210 | 19.6× | 13.4× |
| Isometric | 3725 | 193 | 19.3× | 14.0× |
| Plan section | 4338 | 258 | 16.9× | 11.6× |
| Interior | 11573 | 1597 | 7.4× | 5.3× |

- Host: Linux x86_64, Intel Core i3-8100B at 3.60 GHz, Node v22.23.4. No other benchmark ran at the same time.
- Both renderers run on one thread in one process, on eight residential scenes with one timed
  sample per view. The order alternates between scenes. An untimed scene comes first.
- Images are 400 × 300 with four samples per pixel, using untextured or stored materials.
- The TypeScript time includes decoding a GLB file. The aich-render time includes decoding the
  packed scene. It excludes packing, which runs once per scene.
- The speedup columns take the ratio per scene first, so they differ from the ratio of the medians.

GPU renderers, headless browsers and path tracers were not measured.

## Textured scenes

Measured with version 0.1.1.
The same host and one thread. Eight residential scenes of 14,039 to 63,279 triangles with textured finishes and leaf cutouts.
Each frame is 400 × 300 with four samples per pixel. The renderer uses the banded raster.

| View | Median ms | Slowest scene ms | Median of first calls ms |
| --- | ---: | ---: | ---: |
| Orthographic exterior | 359 | 526 | 394 |
| Perspective interior | 2260 | 5344 | 2213 |

Each scene has three timed calls, and the table uses the median of each scene. Times include
decoding the packed scene and copying the results. Loading the module took 3.4 ms. The scenes
are not distributed, so these figures cannot be reproduced from this repository. They
describe these scenes and this host only.

## Version 0.2.0 against 0.1.1

Total time for one 400 × 300 view of each of 32 residential scenes with textured finishes.
Each view takes the median of three calls per version in alternating order, on one thread.

| View | 0.1.1 s | 0.2.0 s | Speedup of the total | Least favourable scene |
| --- | ---: | ---: | ---: | ---: |
| Interior | 161.2 | 103.9 | 1.55× | 1.20× |
| Exterior | 25.4 | 23.1 | 1.10× | 0.95× |

The host is a shared Linux x86_64 virtual machine and is slower than the one above. Compare the
ratios, not the times, with the other tables. The scenes are not distributed.

## Version 0.2.1 against 0.2.0

The same kind of scenes, views and image size, on one thread in WebAssembly. Each view takes the
median of five calls per version in alternating order.

| View | 0.2.0 s | 0.2.1 s | Speedup of the total | Least favourable scene |
| --- | ---: | ---: | ---: | ---: |
| Interior | 55.6 | 40.0 | 1.39× | 1.15× |
| Exterior | 10.2 | 10.2 | 0.99× | 0.95× |

All 64 images are identical in both versions. The host is a shared Linux x86_64 virtual machine, and
the scenes are not distributed. Peak memory rose by at most 4.8 %.
