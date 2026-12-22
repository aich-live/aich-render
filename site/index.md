<script setup>
import House from './House.vue'
</script>

# aich-render

Turn indexed triangles into a still image with a selectable entity at every camera sample.

[Pick an entity](./examples.md) · [Guide](./guide.md) · [API](./api.md) · [Performance](./benchmark.md) · [Changelog](./changelog.md)

<House />

This page renders a furnished house on one CPU thread in WebAssembly, without WebGL.
Turn the exterior, step through the rooms or move the section, and click a part to identify it.
The scene has 133 entities. The house is a CC0 template from the aich gallery,
with CC0 textures from aich-materials and ambientCG.

## Why use it

<!--@include: ../README.md#why-->

## Performance

<!--@include: ../README.md#performance-->

[Method and all views](./benchmark.md)

## Install

Run `npm install aich-render` with Node.js 22 or later.

## Box and window

<!--@include: ../README.md#quick-->
