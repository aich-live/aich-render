// Stage the release module beside the ESM entry point.
// Respect Cargo's shared target directory on build hosts.
import { copyFileSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
const target = process.env.CARGO_TARGET_DIR || 'target'
copyFileSync(join(target, 'wasm32-unknown-unknown/release/aich_render.wasm'), 'render.wasm')

// Serve the same relative module and Wasm URLs without bundler transforms.
mkdirSync('site/public/kernel', { recursive: true })
for (const file of ['index.js', 'render.wasm']) {
  copyFileSync(file, join('site/public/kernel', file))
}

// Run the documented scene as a module in the browser and in the Node suite.
const readme = readFileSync('README.md', 'utf8')
const example = readme.split('```js\n')[1].split('\n```')[0]
writeFileSync('site/public/kernel/example.js',
  example.replace("'aich-render'", "'./index.js'") + '\nexport { frame, id }\n')
