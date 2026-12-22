# Guide

Call `await load()` once, pack indexed geometry and render a view. Keep the packed bytes
to render a second camera without encoding the mesh again.

Use perspective for glazing and one approximate bounce of sky light. Orthographic views
use constant ambient light and support horizontal sections. Both use one sun and
screen-space contact shading. The lighting model produces previews without path tracing.

<!--@include: ../docs/format.md-->
