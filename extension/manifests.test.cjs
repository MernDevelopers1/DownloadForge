// P0-G1: the Chromium and Firefox manifests must describe the same extension.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const load = (f) => JSON.parse(fs.readFileSync(path.join(__dirname, f), 'utf8'));
const chrome = load('manifest.json');
const firefox = load('manifest.firefox.json');

test('identity and version match across browsers', () => {
  for (const key of ['name', 'version', 'description', 'permissions', 'optional_permissions', 'host_permissions', 'manifest_version']) {
    assert.deepEqual(firefox[key], chrome[key], key);
  }
  assert.equal(firefox.browser_specific_settings.gecko.id, 'downloadforge@native.local');
  for (const m of [chrome, firefox]) assert.doesNotMatch(JSON.stringify(m), /awesome/i);
});

test('content scripts are identical and every referenced file exists', () => {
  assert.deepEqual(firefox.content_scripts, chrome.content_scripts);
  assert.deepEqual(firefox.web_accessible_resources, chrome.web_accessible_resources);
  const files = [
    ...chrome.content_scripts.flatMap((c) => c.js),
    ...firefox.background.scripts,
    chrome.background.service_worker,
    chrome.action.default_popup,
    ...Object.values(chrome.icons),
  ];
  for (const f of files) assert.ok(fs.existsSync(path.join(__dirname, f)), `missing ${f}`);
});

test('Firefox background loads the same globals the service worker imports', () => {
  // Chromium's service worker loads helpers via importScripts; Firefox lists them explicitly.
  const sw = fs.readFileSync(path.join(__dirname, chrome.background.service_worker), 'utf8');
  const imported = [...sw.matchAll(/importScripts\(([^)]*)\)/g)].flatMap((m) => m[1].match(/['"][^'"]+['"]/g) || []).map((s) => s.slice(1, -1));
  for (const f of imported) assert.ok(firefox.background.scripts.includes(f), `firefox background missing ${f}`);
  assert.equal(firefox.background.scripts.at(-1), 'background.js');
});
