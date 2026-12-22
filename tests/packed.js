// Install the tarball outside the package scope to prevent a self-import.
// Copy only test sources into the temporary consumer.
import { execFileSync } from 'node:child_process'
import { cpSync, mkdtempSync, statSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'

const cwd = mkdtempSync(join(tmpdir(), 'render-'))
const run = (...args) => execFileSync(process.execPath, args, { cwd, stdio: 'inherit' })
writeFileSync(join(cwd, 'package.json'), JSON.stringify({ private: true, type: 'module' }))
cpSync('tests', join(cwd, 'tests'), { recursive: true })
run(process.env.npm_execpath, 'install', '--ignore-scripts', '--offline', '--no-audit', '--no-fund',
  resolve(`aich-render-${process.env.npm_package_version}.tgz`))
for (const file of ['index.js', 'index.d.ts', 'render.wasm', 'LICENSE-MIT', 'LICENSE-APACHE',
  'README.md', 'NOTICE', 'docs/format.md']) {
  const info = statSync(join(cwd, 'node_modules', 'aich-render', file))
  if (!info.isFile() || !info.size) throw new Error('Missing package file ' + file)
}
run('--test', 'tests/package.mjs')
