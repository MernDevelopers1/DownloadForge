// Builds browser-specific extension folders and zip packages from the single shared source in this directory.
//   node build.mjs            -> dist/chrome, dist/firefox, and dist/*.zip packages
// Chrome can also load this directory unpacked directly (manifest.json is the Chromium manifest).
import { cpSync, existsSync, mkdirSync, readdirSync, rmSync, statSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, 'dist');
// Development-only files that never ship.
const excluded = (name) => name.endsWith('.test.cjs') || ['dist', 'build.mjs', 'package.json', 'node_modules', 'PACKAGING.md', 'fixtures'].includes(name);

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

function packageZip(targetDir, zipName) {
  const zipPath = join(dist, zipName);
  rmSync(zipPath, { force: true });
  // Use system zip utility with cwd in targetDir
  execFileSync('zip', ['-qr', zipPath, '.'], { cwd: targetDir });
  console.log(`packaged ${zipPath}`);
}

for (const [target, manifest] of [['chrome', 'manifest.json'], ['firefox', 'manifest.firefox.json']]) {
  const out = build(target, manifest);
  if (!existsSync(join(out, 'manifest.json'))) throw new Error(`build failed for ${target}`);
  console.log(`built ${out}`);
}

// Produce store-ready local zip packages:
// 1. Chrome Web Store zip
packageZip(join(dist, 'chrome'), 'downloadforge-chrome.zip');
// 2. Microsoft Edge Add-ons zip (Chromium MV3 manifest)
packageZip(join(dist, 'chrome'), 'downloadforge-edge.zip');
// 3. Firefox AMO unsigned package
packageZip(join(dist, 'firefox'), 'downloadforge-firefox.zip');

