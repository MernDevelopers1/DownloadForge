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

test('allowed-ids.json is single source of truth and synced with bridge configs', () => {
  const allowed = load('allowed-ids.json');
  assert.ok(Array.isArray(allowed.chromium) && allowed.chromium.length > 0);
  assert.ok(Array.isArray(allowed.firefox) && allowed.firefox.length > 0);

  // Firefox manifest gecko ID must be listed in allowed-ids.json
  assert.ok(allowed.firefox.includes(firefox.browser_specific_settings.gecko.id));

  // Bridge templates / manifests must reference the allowed IDs
  const bridgeFirefoxJson = JSON.parse(fs.readFileSync(path.join(__dirname, '../bridge/com.downloadforge.nativehost.firefox.json'), 'utf8'));
  for (const id of allowed.firefox) {
    assert.ok(bridgeFirefoxJson.allowed_extensions.includes(id), `com.downloadforge.nativehost.firefox.json missing ${id}`);
  }

  const registerLinuxSh = fs.readFileSync(path.join(__dirname, '../bridge/register-linux-hosts.sh'), 'utf8');
  assert.ok(registerLinuxSh.includes('allowed-ids.json'));

  const registerWinPs1 = fs.readFileSync(path.join(__dirname, '../bridge/register-windows-host.ps1'), 'utf8');
  assert.ok(registerWinPs1.includes('allowed-ids.json'));

  // P6 review: the scripts keep a fallback list for when the JSON is not shipped next to them.
  // Every list must hold exactly the canonical IDs, Chromium included.
  const sorted = list => [...list].sort().join(',');
  const quoted = text => [...text.matchAll(/['"]([^'"]+)['"]/g)].map(m => m[1]);
  const shChromium = registerLinuxSh.match(/EXT_IDS=\(("[a-p]{32}"\s*)+\)/g);
  const shFirefox = registerLinuxSh.match(/FF_EXTS=\(("[^"]+@[^"]+"\s*)+\)/g);
  assert.equal(shChromium.length, 1, 'one Chromium fallback list in register-linux-hosts.sh');
  assert.equal(sorted(quoted(shChromium[0])), sorted(allowed.chromium), 'register-linux-hosts.sh Chromium fallback drifted');
  assert.equal(sorted(quoted(shFirefox[0])), sorted(allowed.firefox), 'register-linux-hosts.sh Firefox fallback drifted');
  const psChromium = registerWinPs1.match(/\$crList = .*else \{ @\(([^)]*)\)/);
  const psFirefox = registerWinPs1.match(/\$ffList = .*else \{ @\(([^)]*)\)/);
  assert.equal(sorted(quoted(psChromium[1])), sorted(allowed.chromium), 'register-windows-host.ps1 Chromium fallback drifted');
  assert.equal(sorted(quoted(psFirefox[1])), sorted(allowed.firefox), 'register-windows-host.ps1 Firefox fallback drifted');
  for (const id of allowed.chromium) assert.match(id, /^[a-p]{32}$/, `not a Chromium extension ID: ${id}`);

  // P10-0: Windows NSIS installer allowed_ids.nsh must match allowed-ids.json exactly
  const nsh = fs.readFileSync(path.join(__dirname, '../packaging/windows/allowed_ids.nsh'), 'utf8');
  for (const id of allowed.chromium) {
    assert.ok(nsh.includes(id), `allowed_ids.nsh missing chromium id ${id}`);
  }
  for (const id of allowed.firefox) {
    assert.ok(nsh.includes(id), `allowed_ids.nsh missing firefox id ${id}`);
  }
  const nsi = fs.readFileSync(path.join(__dirname, '../packaging/windows/installer.nsi'), 'utf8');
  assert.ok(nsi.includes('!include "allowed_ids.nsh"'), 'installer.nsi must include allowed_ids.nsh');
  assert.ok(nsi.includes('${ALLOWED_ORIGINS_JSON}'), 'installer.nsi must use ALLOWED_ORIGINS_JSON');
  assert.ok(nsi.includes('${ALLOWED_EXTENSIONS_JSON}'), 'installer.nsi must use ALLOWED_EXTENSIONS_JSON');

  // The Debian postinst writes the system-wide host manifests. It once listed made-up Firefox
  // IDs (downloadforge@native.idm), so Firefox could never reach the installed bridge.
  const postinst = fs.readFileSync(path.join(__dirname, '../packaging/linux/debian/DEBIAN/postinst'), 'utf8');
  const debOrigins = postinst.match(/"allowed_origins": \[([^\]]*)\]/);
  const debExtensions = postinst.match(/"allowed_extensions": \[([^\]]*)\]/);
  const originIds = text => [...text.matchAll(/chrome-extension:\/\/([a-p]{32})\//g)].map(m => m[1]);
  assert.equal(sorted(originIds(debOrigins[1])), sorted(allowed.chromium), 'postinst Chromium IDs drifted');
  assert.equal(sorted(quoted(debExtensions[1])), sorted(allowed.firefox), 'postinst Firefox IDs drifted');
});

// P7-8: the adapter registry loads before the adapters that register with it and before
// content.js, in both browsers.
test('site adapter registry loads before adapters and content.js', () => {
  for (const m of [chrome, firefox]) {
    const scripts = m.content_scripts.find(c => c.js.includes('content.js')).js;
    const reg = scripts.indexOf('siteAdapters/registry.js');
    assert.ok(reg >= 0, 'registry missing');
    for (const f of scripts.filter(f => f.startsWith('siteAdapters/') && f !== 'siteAdapters/registry.js')) {
      assert.ok(scripts.indexOf(f) > reg, `${f} loads before the registry`);
    }
    assert.ok(scripts.indexOf('content.js') > reg);
  }
});

// Windows installer: the unpacked extension it ships carries a fixed "key", so Chrome/Edge give it
// an ID the native host already allows; the store packages must not carry it.
test('the manifest key yields an allowed ID, and only the unpacked build keeps it', () => {
  const crypto = require('node:crypto');
  const { execFileSync } = require('node:child_process');
  const idOf = (key) => [...crypto.createHash('sha256').update(Buffer.from(key, 'base64')).digest('hex').slice(0, 32)]
    .map(c => String.fromCharCode(97 + parseInt(c, 16))).join('');
  assert.ok(chrome.key, 'manifest.json has a key');
  assert.equal(idOf(chrome.key), 'dbnjkkbpijeedjeobakkomeninodanfi');
  assert.ok(load('allowed-ids.json').chromium.includes(idOf(chrome.key)), 'the unpacked ID is allowed');
  assert.equal(firefox.key, undefined, 'Firefox has its gecko ID, not a key');

  execFileSync(process.execPath, [path.join(__dirname, 'build.mjs'), '--no-zip'], { stdio: 'ignore' });
  const built = (t) => JSON.parse(fs.readFileSync(path.join(__dirname, 'dist', t, 'manifest.json'), 'utf8'));
  assert.equal(built('chrome').key, chrome.key, 'dist/chrome keeps the key');
  assert.equal(built('chrome-store').key, undefined, 'dist/chrome-store drops the key');
  assert.equal(built('firefox').key, undefined);
});
