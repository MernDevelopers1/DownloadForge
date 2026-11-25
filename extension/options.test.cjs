// Phase 13 (P13-4, board ExtOptions): the options page keeps the extension's switches in
// storage.local `prefs` (capture, the floating button, the theme, sites to ignore), asks for the
// optional cookies permission on a click, and shows whether the desktop app answers.
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function fakeElement(tag = 'div', id = '') {
  return {tagName: tag, id, hidden: false, checked: false, value: '', className: '', type: '', title: '',
    dataset: {}, attrs: {}, listeners: {}, children: [], _text: '',
    get textContent() { return this.children.length ? this.children.map(c => c.textContent).join('') : this._text; },
    set textContent(v) { this.children = []; this._text = String(v); },
    append(...n) { this.children.push(...n); }, replaceChildren(...n) { this.children = [...n]; },
    setAttribute(k, v) { this.attrs[k] = String(v); }, getAttribute(k) { return this.attrs[k] ?? null; },
    addEventListener(type, fn) { this.listeners[type] = fn; }};
}

function options({prefs = {}, status = {ok: true, version: '0.1.0'}, granted = false} = {}) {
  const ids = ['captureDownloads', 'showButton', 'sendCookies', 'theme', 'ignoreInput', 'ignoreAdd', 'ignoredList', 'connection'];
  const nodes = Object.fromEntries(ids.map(id => [id, fakeElement('div', id)]));
  const data = {prefs}, calls = [];
  const browser = {
    runtime: {async sendMessage(m) { return m.action === 'status' ? status : {ok: true}; }},
    permissions: {async contains() { return granted; }, async request(p) { calls.push(['request', p]); granted = true; return true; },
                  async remove(p) { calls.push(['remove', p]); granted = false; return true; }},
    storage: {local: {async get(k) { return structuredClone({[k]: data[k]}); }, async set(v) { Object.assign(data, structuredClone(v)); }}}
  };
  const document = {getElementById: id => nodes[id], createElement: tag => fakeElement(tag), documentElement: fakeElement('html')};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'options.js'), 'utf8'), {browser, document});
  const settle = async () => { for (let i = 0; i < 4; ++i) await new Promise(r => setTimeout(r, 0)); };
  return {nodes, data, calls, settle, document};
}

test('switches load from and save to prefs', async () => {
  const o = options({prefs: {show_button: false, theme: 'dark'}});
  await o.settle();
  assert.equal(o.nodes.captureDownloads.checked, true);
  assert.equal(o.nodes.showButton.checked, false);
  assert.equal(o.nodes.theme.value, 'dark');
  assert.equal(o.document.documentElement.dataset.theme, 'dark');
  o.nodes.captureDownloads.checked = false;
  await o.nodes.captureDownloads.listeners.change();
  o.nodes.showButton.checked = true;
  await o.nodes.showButton.listeners.change();
  o.nodes.theme.value = 'system';
  await o.nodes.theme.listeners.change();
  assert.deepEqual(o.data.prefs, {show_button: true, theme: 'system', capture_enabled: false});
  assert.equal(o.document.documentElement.dataset.theme, undefined, 'System leaves the OS in charge');
});

test('sites to ignore are added once, in lower case, and removed with their chip', async () => {
  const o = options();
  await o.settle();
  o.nodes.ignoreInput.value = '  *.Internal.LAN ';
  await o.nodes.ignoreAdd.listeners.click();
  o.nodes.ignoreInput.value = '*.internal.lan';
  await o.nodes.ignoreAdd.listeners.click();
  o.nodes.ignoreInput.value = 'update.example.com';
  await o.nodes.ignoreAdd.listeners.click();
  assert.deepEqual(o.data.prefs.ignored_sites, ['*.internal.lan', 'update.example.com']);
  assert.equal(o.nodes.ignoredList.children.length, 2);
  assert.equal(o.nodes.ignoreInput.value, '');
  const chip = o.nodes.ignoredList.children[0];
  assert.match(chip.textContent, /\*\.internal\.lan/);
  await chip.children.find(c => c.className === 'remove').listeners.click();
  assert.deepEqual(o.data.prefs.ignored_sites, ['update.example.com']);
  assert.equal(o.nodes.ignoredList.children.length, 1);
});

test('cookies ask for the optional permission; the connection note follows the app', async () => {
  const o = options();
  await o.settle();
  assert.equal(o.nodes.connection.textContent, 'Connected to DownloadForge on this computer');
  assert.equal(o.nodes.connection.className, 'note ok');
  o.nodes.sendCookies.checked = true;
  await o.nodes.sendCookies.listeners.change();
  assert.equal(JSON.stringify(o.calls[0]), JSON.stringify(['request', {permissions: ['cookies']}]));
  const off = options({status: {ok: false, error: 'not found'}});
  await off.settle();
  assert.equal(off.nodes.connection.className, 'note warn');
  assert.match(off.nodes.connection.textContent, /not running/);
});

test('both manifests open the options page and ask for no new permission', () => {
  for (const file of ['manifest.json', 'manifest.firefox.json']) {
    const m = JSON.parse(fs.readFileSync(path.join(__dirname, file), 'utf8'));
    assert.equal(m.options_ui?.page, 'options.html', file);
    assert.equal(m.options_ui?.open_in_tab, true, file);
    assert.deepEqual(m.optional_permissions, ['cookies'], file);
    for (const p of m.permissions) assert.ok(['nativeMessaging', 'storage', 'contextMenus', 'webRequest', 'downloads', 'webRequestBlocking', 'tabs'].includes(p), `${file}: ${p}`);
  }
  for (const f of ['options.html', 'options.js', 'options.css']) assert.ok(fs.existsSync(path.join(__dirname, f)), f);
});
