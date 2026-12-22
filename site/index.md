<script setup>
import Preview from './Preview.vue'
</script>

# aich-render

Turn indexed triangles into a still image with a selectable entity at every camera sample.

[Pick an entity](./examples.md) · [Guide](./guide.md) · [API](./api.md) · [Performance](./benchmark.md) · [Changelog](./changelog.md)

<Preview />

Select the box, the window or the background. This page renders the image in WebAssembly.

## Why use it

<!--@include: ../README.md#why-->

## Performance

<!--@include: ../README.md#performance-->

[Method and all views](./benchmark.md)

## Install

With Node.js 22 or later, install the release archive:

```sh
npm install https://github.com/aich-live/aich-render/releases/download/v0.1.1/aich-render-0.1.1.tgz
```

## Box and window

<!--@include: ../README.md#quick-->
