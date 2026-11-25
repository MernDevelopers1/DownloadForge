// P6 review: the popup is the only place a user gesture can grant the optional `cookies`
// permission (P6-3), and the way back after hiding the button on a site (P6-5).
// Phase 13 (P13-4, boards ExtPopup / CookiePrompt): status, the media found on this page, the
// capture switch, the cookie prompt shown before the browser's permission request, the theme.
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function fakeElement(tag = 'div', id = '') {
  return {tagName: tag, id, hidden: false, checked: false, disabled: false, title: '', className: '', type: '',
    dataset: {}, attrs: {}, listeners: {}, children: [], _text: '',
    get textContent() { return this.children.length ? this.children.map(c => c.textContent).join('') : this._text; },
    set textContent(v) { this.children = []; this._text = String(v); },
    append(...n) { this.children.push(...n); }, replaceChildren(...n) { this.children = [...n]; },
    setAttribute(k, v) { this.attrs[k] = String(v); }, getAttribute(k) { return this.attrs[k] ?? null; },
    addEventListener(type, fn) { this.listeners[type] = fn; }};
}

function popup({granted = false, grant = true, hidden = [], prefs = {}, items = [], tabUrl = 'https://video.example/watch', status = {ok: true, version: '0.1.0'}} = {}) {
  const ids = ['status', 'pauseCapture', 'found', 'foundEmpty', 'capture', 'cookies', 'cookiePrompt', 'cookieSite',
               'cookieAllow', 'cookieNotNow', 'openOptions', 'hideButton'];
  const nodes = Object.fromEntries(ids.map(id => [id, fakeElement('div', id)]));
  nodes.cookiePrompt.hidden = true;
  const data = {hidden_sites: hidden, prefs}, calls = [], sent = [];
  const browser = {
    runtime: {
      async sendMessage(m) { sent.push(m); if (m.action === 'status') return status; if (m.action === 'list') return {ok: true, items}; return {ok: true}; },
      openOptionsPage() { calls.push(['options']); }
    },
    permissions: {
      async contains(p) { calls.push(['contains', p]); return granted; },
      async request(p) { calls.push(['request', p]); granted = grant; return grant; },
      async remove(p) { calls.push(['remove', p]); granted = false; return true; }
    },
    tabs: {async query() { return [{id: 5, url: tabUrl}]; }},
    storage: {local: {async get(k) { return structuredClone({[k]: data[k]}); }, async set(v) { Object.assign(data, structuredClone(v)); }}}
  };
  const document = {getElementById: id => nodes[id], createElement: tag => fakeElement(tag), documentElement: fakeElement('html')};
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'popup.js'), 'utf8'), {browser, URL, document});
  const settle = async () => { for (let i = 0; i < 4; ++i) await new Promise(r => setTimeout(r, 0)); };
  return {nodes, data, calls, sent, settle, document};
}

test('the cookies switch asks first, then requests and removes the optional permission', async () => {
  const p = popup();
  await p.settle();
  assert.equal(p.nodes.cookies.checked, false);
  p.nodes.cookies.checked = true;
  await p.nodes.cookies.listeners.change();
  assert.equal(p.nodes.cookiePrompt.hidden, false, 'the prompt comes first');
  assert.equal(p.nodes.cookieSite.textContent, 'video.example');
  assert.ok(!p.calls.some(c => c[0] === 'request'), 'nothing requested before Allow');
  await p.nodes.cookieAllow.listeners.click();
  assert.equal(JSON.stringify(p.calls.find(c => c[0] === 'request')), JSON.stringify(['request', {permissions: ['cookies']}]));
  assert.equal(p.nodes.cookies.checked, true);
  assert.equal(p.nodes.cookiePrompt.hidden, true);
  p.nodes.cookies.checked = false;
  await p.nodes.cookies.listeners.change();
  assert.ok(p.calls.some(c => c[0] === 'remove'));
});

test('"Not now" and a refused request leave cookies off', async () => {
  const p = popup({grant: false});
  await p.settle();
  p.nodes.cookies.checked = true;
  await p.nodes.cookies.listeners.change();
  await p.nodes.cookieAllow.listeners.click();
  assert.equal(p.nodes.cookies.checked, false);
  p.nodes.cookies.checked = true;
  await p.nodes.cookies.listeners.change();
  await p.nodes.cookieNotNow.listeners.click();
  assert.equal(p.nodes.cookies.checked, false);
  assert.equal(p.nodes.cookiePrompt.hidden, true);
  assert.equal(p.calls.filter(c => c[0] === 'request').length, 1, '"Not now" asks nothing');
});

test('the button can be hidden on this site and shown again', async () => {
  const p = popup({hidden: ['video.example', 'other.example']});
  await p.settle();
  assert.equal(p.nodes.hideButton.textContent, 'Show button');
  await p.nodes.hideButton.listeners.click();
  assert.equal(JSON.stringify(p.data.hidden_sites), '["other.example"]');
  assert.equal(p.nodes.hideButton.textContent, 'Hide button');
  await p.nodes.hideButton.listeners.click();
  assert.deepEqual(p.data.hidden_sites, ['other.example', 'video.example']);
});

test('status, capture switch, the media on this page and the theme', async () => {
  const p = popup({prefs: {theme: 'light'}, items: [{url: 'https://cdn.example/files/manual.pdf', title: 'User manual'}]});
  await p.settle();
  assert.equal(p.nodes.status.textContent, 'Connected to desktop app');
  assert.equal(p.nodes.status.className, 'ok');
  assert.equal(p.document.documentElement.dataset.theme, 'light');
  assert.equal(p.nodes.capture.checked, true);
  p.nodes.capture.checked = false;
  await p.nodes.capture.listeners.change();
  assert.equal(p.data.prefs.capture_enabled, false);
  assert.equal(p.data.prefs.theme, 'light', 'other prefs kept');
  assert.equal(p.nodes.pauseCapture.getAttribute('aria-pressed'), 'true');
  await p.nodes.pauseCapture.listeners.click();
  assert.equal(p.data.prefs.capture_enabled, true);
  assert.equal(p.nodes.capture.checked, true);
  // One row per remembered item; its button hands it to the desktop app.
  assert.ok(p.sent.some(m => m.action === 'list' && m.tabId === 5));
  assert.equal(p.nodes.found.children.length, 1);
  assert.equal(p.nodes.foundEmpty.hidden, true);
  const row = p.nodes.found.children[0];
  assert.match(row.textContent, /PDF/);
  assert.match(row.textContent, /User manual/);
  await row.children.find(c => c.className === 'get').listeners.click();
  assert.ok(p.sent.some(m => m.action === 'download' && m.tabId === 5 && m.item.url === 'https://cdn.example/files/manual.pdf'));
  await p.nodes.openOptions.listeners.click();
  assert.ok(p.calls.some(c => c[0] === 'options'));
});

test('no desktop app: the status says so and the list stays empty', async () => {
  const p = popup({status: {ok: false, error: 'Specified native messaging host not found.'}});
  await p.settle();
  assert.equal(p.nodes.status.className, 'error');
  assert.match(p.nodes.status.textContent, /not running/);
  assert.equal(p.nodes.foundEmpty.hidden, false);
});
