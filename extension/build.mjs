// Builds browser-specific extension folders and zip packages from the single shared source in this directory.
//   node build.mjs            -> dist/chrome, dist/chrome-store, dist/firefox, and dist/*.zip packages
//   node build.mjs --no-zip   -> the folders only (the Windows installer build: no `zip` there)
// dist/chrome is for "Load unpacked": its manifest keeps the "key", so the extension gets the fixed
// ID dbnjkkbpijeedjeobakkomeninodanfi that the native host allows (allowed-ids.json). The stores
// assign their own ID and reject a "key", so dist/chrome-store (the store zips) drops it.
// Chrome can also load this directory unpacked directly (manifest.json is the Chromium manifest).
import { cpSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, 'dist');
const zip = !process.argv.includes('--no-zip');
// Development-only files that never ship.
const excluded = (name) => name.endsWith('.test.cjs') || ['dist', 'build.mjs', 'package.json', 'node_modules', 'PACKAGING.md', 'fixtures'].includes(name);

function build(target, manifestFile, { dropKey = false } = {}) {
  const out = join(dist, target);
  rmSync(out, { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (const name of readdirSync(root)) {
    if (excluded(name) || name.startsWith('manifest')) continue;
    cpSync(join(root, name), join(out, name), { recursive: statSync(join(root, name)).isDirectory() });
  }
  const manifest = JSON.parse(readFileSync(join(root, manifestFile), 'utf8'));
  if (dropKey) delete manifest.key;
  writeFileSync(join(out, 'manifest.json'), JSON.stringify(manifest, null, 2) + '\n');
  if (!existsSync(join(out, 'manifest.json'))) throw new Error(`build failed for ${target}`);
  console.log(`built ${out}`);
  return out;
}

function packageZip(targetDir, zipName) {
  const zipPath = join(dist, zipName);
  rmSync(zipPath, { force: true });
  // Windows release builds already require Python. Keep the manifest at the ZIP root.
  if (process.platform === 'win32') {
    execFileSync('python', ['-m', 'zipfile', '-c', zipPath, ...readdirSync(targetDir)], { cwd: targetDir });
  } else {
    execFileSync('zip', ['-qr', zipPath, '.'], { cwd: targetDir });
  }
  console.log(`packaged ${zipPath}`);
}

build('chrome', 'manifest.json');
const store = build('chrome-store', 'manifest.json', { dropKey: true });
const firefox = build('firefox', 'manifest.firefox.json');

if (zip) {
  // Store-ready packages:
  // 1. Chrome Web Store zip
  packageZip(store, 'downloadforge-chrome.zip');
  // 2. Microsoft Edge Add-ons zip (Chromium MV3 manifest)
  packageZip(store, 'downloadforge-edge.zip');
  // 3. Firefox AMO unsigned package
  packageZip(firefox, 'downloadforge-firefox.zip');
}
