// Builds browser-specific extension folders from the single shared source in this directory.
//   node build.mjs            -> dist/chrome (Chrome, Edge, Brave) and dist/firefox
// Chrome can also load this directory unpacked directly (manifest.json is the Chromium manifest).
import { cpSync, existsSync, mkdirSync, readdirSync, rmSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, 'dist');
// Development-only files that never ship.
const excluded = (name) => name.endsWith('.test.cjs') || ['dist', 'build.mjs', 'package.json', 'node_modules'].includes(name);

function build(target, manifestFile) {
  const out = join(dist, target);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (const name of readdirSync(root)) {
    if (excluded(name) || name.startsWith('manifest')) continue;
    cpSync(join(root, name), join(out, name), { recursive: statSync(join(root, name)).isDirectory() });
  }
  cpSync(join(root, manifestFile), join(out, 'manifest.json'));
  return out;
}

for (const [target, manifest] of [['chrome', 'manifest.json'], ['firefox', 'manifest.firefox.json']]) {
  const out = build(target, manifest);
  if (!existsSync(join(out, 'manifest.json'))) throw new Error(`build failed for ${target}`);
  console.log(`built ${out}`);
}
