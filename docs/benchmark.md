# Frame time

Linux x86_64, Intel Core i3-8100B at 3.60 GHz, Node v22.23.4, one thread, version 0.1.0.
Eight residential scenes of 14,039 to 63,279 triangles with textured finishes and leaf cutouts.
Each frame is 400 × 300 with four samples per pixel. The renderer uses the banded raster.

| View | Median ms | Slowest scene ms | Median of first calls ms |
| --- | ---: | ---: | ---: |
| Orthographic exterior | 359 | 526 | 394 |
| Perspective interior | 2260 | 5344 | 2213 |

Each scene has three timed calls, and the table uses the median of each scene. Times include
decoding the packed scene and copying the results. Loading the module took 3.4 ms. The scenes
are not distributed, so these figures cannot be reproduced from this repository. They
describe these scenes and this host only.
