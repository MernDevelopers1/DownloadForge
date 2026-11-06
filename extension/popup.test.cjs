// P6 review: the popup is the only place a user gesture can grant the optional `cookies`
// permission (P6-3), and the only way back after "Hide DownloadForge panel on this site" (P6-5).
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function popup({granted = false, grant = true, hidden = [], tabUrl = 'https://video.example/watch'} = {}) {
  const el = id => ({id, hidden: false, checked: false, textContent: '', title: '', className: '', listeners: {},
    addEventListener(type, fn) { this.listeners[type] = fn; }});
  const nodes = {status: el('status'), cookies: el('cookies'), unhide: el('unhide')};
  const data = {hidden_sites: hidden}, calls = [];
  const browser = {
    runtime: {sendMessage: async () => ({ok: true, version: '0.1.0'})},
    permissions: {
      async contains(p) { calls.push(['contains', p]); return granted; },
      async request(p) { calls.push(['request', p]); granted = grant; return grant; },
      async remove(p) { calls.push(['remove', p]); granted = false; return true; }
    },
    tabs: {async query() { return [{url: tabUrl}]; }},
    storage: {local: {async get(k) { return structuredClone({[k]: data[k]}); }, async set(v) { Object.assign(data, structuredClone(v)); }}}
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'popup.js'), 'utf8'),
    {browser, URL, document: {getElementById: id => nodes[id]}});
  const settle = () => new Promise(r => setTimeout(r, 0));
  return {nodes, data, calls, settle};
}

test('the cookies toggle requests and removes the optional permission', async () => {
  const p = popup();
  await p.settle();
  assert.equal(p.nodes.cookies.checked, false);
  p.nodes.cookies.checked = true;
  await p.nodes.cookies.listeners.change();
  assert.equal(JSON.stringify(p.calls.find(c => c[0] === 'request')), JSON.stringify(['request', {permissions: ['cookies']}]));
  assert.equal(p.nodes.cookies.checked, true);
  p.nodes.cookies.checked = false;
  await p.nodes.cookies.listeners.change();
  assert.ok(p.calls.some(c => c[0] === 'remove'));
});

test('a refused cookies request leaves the toggle off', async () => {
  const p = popup({grant: false});
  await p.settle();
  p.nodes.cookies.checked = true;
  await p.nodes.cookies.listeners.change();
  assert.equal(p.nodes.cookies.checked, false);
});

test('a hidden site can be shown again from the popup', async () => {
  const p = popup({hidden: ['video.example', 'other.example']});
  await p.settle(); await p.settle();
  assert.equal(p.nodes.unhide.hidden, false);
  assert.match(p.nodes.unhide.textContent, /video\.example/);
  await p.nodes.unhide.listeners.click();
  assert.equal(JSON.stringify(p.data.hidden_sites), '["other.example"]');
  assert.equal(p.nodes.unhide.hidden, true);
  const q = popup({hidden: ['other.example']});
  await q.settle(); await q.settle();
  assert.equal(q.nodes.unhide.hidden, true);
});
