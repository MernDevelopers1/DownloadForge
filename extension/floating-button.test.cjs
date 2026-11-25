// Phase 13 (P13-4, boards Browser / BrowserStates): the floating "Download this video" button in
// its closed Shadow DOM. It takes the design tokens (theme-tokens.js) and the stored theme, resets
// everything the page could inherit, and walks its states: ready -> finding qualities -> the
// quality menu (quality | note | size) -> added; a missing desktop app shows "Open DownloadForge
// first". The "show the button" switch keeps it off the page.
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function element(tag) {
  const el = {
    tagName: tag, className: '', children: [], dataset: {}, attrs: {}, style: {}, listeners: {},
    disabled: false, title: '', type: '', _text: '', parentNode: null, important: {},
    get textContent() { return this.children.length ? this.children.map(c => c.textContent).join('') : this._text; },
    set textContent(v) { this.children = []; this._text = String(v); },
    append(...nodes) { for (const n of nodes) { n.parentNode = this; this.children.push(n); } },
    remove() { const p = this.parentNode; if (p) p.children = p.children.filter(c => c !== this); this.parentNode = null; },
    setAttribute(k, v) { this.attrs[k] = String(v); }, removeAttribute(k) { delete this.attrs[k]; }, getAttribute(k) { return this.attrs[k] ?? null; },
    addEventListener(type, fn) { this.listeners[type] = fn; },
    set onclick(fn) { this.listeners.click = fn; }, get onclick() { return this.listeners.click; },
    querySelector(sel) { return this.querySelectorAll(sel)[0] || null; },
    querySelectorAll(sel) {
      const cls = sel.replace(/^\./, ''), out = [];
      const walk = n => { for (const c of n.children) { if (String(c.className).split(/\s+/).includes(cls)) out.push(c); walk(c); } };
      walk(this); return out;
    },
    getBoundingClientRect() { return {top: 10, bottom: 54, left: 400, right: 640, width: 240, height: 44}; },
    closest() { return null; }
  };
  el.style.setProperty = (prop, value, priority) => { el.style[prop] = value; el.important[prop] = priority; };
  return el;
}

function page({respond, prefs = {}} = {}) {
  const hosts = [], sent = [], noop = () => {};
  class Observer { observe() {} unobserve() {} disconnect() {} }
  const store = {prefs, hidden_sites: []};
  const runtime = {id: 'test-extension', onMessage: {addListener: noop, removeListener: noop},
    async sendMessage(message) { sent.push(message); return respond(message); }};
  const storage = {local: {async get(k) { return {[k]: store[k]}; }, async set(v) { Object.assign(store, v); }},
                   onChanged: {addListener: noop}};
  const video = {currentSrc: 'https://media.example.com/clip-1080.mp4', src: '', poster: '', offsetWidth: 640, offsetHeight: 360,
    isConnected: true, querySelectorAll() { return []; }, querySelector() { return null; }, getAttribute() { return null; },
    addEventListener: noop, closest() { return null; },
    getBoundingClientRect() { return {top: 50, bottom: 410, left: 0, right: 640, width: 640, height: 360}; }};
  const document = {
    title: 'Timber Hut Build',
    documentElement: {appendChild(host) { host.parentNode = this; if (!hosts.includes(host)) hosts.push(host); }, contains(h) { return hosts.includes(h); }},
    querySelector(s) { return s === 'video' ? video : null; },
    querySelectorAll(s) { return s === 'video' ? [video] : []; },
    addEventListener: noop,
    createElement(tag) {
      const el = element(tag);
      if (tag === 'div') {
        el.attachShadow = () => {
          const root = element('#shadow');
          const parts = {};
          root.host = el;
          Object.defineProperty(root, 'innerHTML', {set(v) { el.html = v; }, get() { return el.html; }});
          const base = root.querySelector.bind(root);
          root.querySelector = sel => base(sel) || (sel === '.chooser' ? null : (parts[sel] ||= element('stub')));
          el.shadow = root;
          return root;
        };
      }
      return el;
    }
  };
  const context = {chrome: {runtime, storage}, document,
    location: {href: 'https://videos.example.com/watch/1', hostname: 'videos.example.com', pathname: '/watch/1', origin: 'https://videos.example.com'},
    window: {}, URL, AbortController, ResizeObserver: Observer, MutationObserver: Observer, addEventListener: noop, removeEventListener: noop,
    requestAnimationFrame() { return 1; }, cancelAnimationFrame: noop, setTimeout, clearTimeout, dispatchEvent: noop, Event,
    innerHeight: 800, innerWidth: 1200, getComputedStyle() { return {}; },
    matchMedia() { return {matches: false, addEventListener: noop}; }};
  context.globalThis = context;
  for (const file of ['theme-tokens.js', 'media-choices.js', 'menu-behavior.js', 'content.js'])
    vm.runInNewContext(fs.readFileSync(path.join(__dirname, file), 'utf8'), context);
  return {hosts, sent, store};
}

const settle = () => new Promise(r => setTimeout(r, 20));
const click = async el => { await el.listeners.click({preventDefault() {}, stopPropagation() {}}); };
const item = {url: 'https://media.example.com/clip-1080.mp4', title: 'Timber Hut Build', quality: '1080p', format: 'MP4',
  codecs: 'avc1.640028, mp4a.40.2', size: 412 * 1048576};

test('the button takes the tokens, the stored theme and resets the page CSS', async () => {
  const {hosts} = page({respond: async () => ({ok: true}), prefs: {theme: 'light'}});
  await settle();
  assert.equal(hosts.length, 1);
  const host = hosts[0];
  assert.ok(host.html.includes(':host([data-theme="light"])'), 'design tokens inside the Shadow DOM');
  assert.match(host.html, /:host\{all:initial/, 'nothing inherited from the page');
  assert.equal(host.getAttribute('data-theme'), 'light');
  assert.match(host.style.cssText, /^all:initial !important;position:fixed !important;z-index:2147483647 !important/);
  // Shown, placed and hidden with !important: a page rule like `div{display:none!important}`
  // cannot hide or move it (an inline !important beats any page rule).
  assert.equal(host.style.display, 'block');
  assert.equal(host.important.display, 'important');
  assert.equal(host.important.top, 'important');
  assert.equal(host.important.left, 'important');
  // System leaves the attribute off: the OS setting applies through the tokens' media query.
  const system = page({respond: async () => ({ok: true}), prefs: {theme: 'system'}});
  await settle();
  assert.equal(system.hosts[0].getAttribute('data-theme'), null);
});

test('ready -> finding qualities -> quality menu -> added to DownloadForge', async () => {
  let release;
  const listed = new Promise(r => { release = r; });
  const {hosts, sent} = page({respond: async m => {
    if (m.action === 'listForFrame') { await listed; return {ok: true, items: [item]}; }
    if (m.action === 'download') return {ok: true};
    return {ok: true};
  }});
  await settle();
  const shadow = hosts[0].shadow;
  const button = shadow.querySelector('.download');
  assert.equal(button.dataset.state, 'ready');
  assert.equal(shadow.querySelector('.label').textContent, 'Download this video');
  const opening = click(button);
  await settle();
  assert.equal(button.dataset.state, 'finding');
  assert.equal(shadow.querySelector('.label').textContent, 'Finding qualities…');
  release();
  await opening;
  await settle();
  assert.equal(button.dataset.state, 'ready');
  const chooser = shadow.querySelector('.chooser');
  assert.ok(chooser, 'quality menu open');
  assert.equal(chooser.querySelector('.caption').textContent, 'Choose quality');
  const row = chooser.querySelectorAll('.row').find(r => r.querySelector('.q'));
  assert.equal(row.querySelector('.q').textContent, '1080p');
  assert.equal(row.querySelector('.note').textContent, 'MP4 · Video + audio');
  assert.equal(row.querySelector('.size').textContent, '412 MB');
  await click(row);
  await settle();
  assert.ok(sent.some(m => m.action === 'download' && m.item.url === item.url));
  assert.equal(button.dataset.state, 'sent');
  assert.equal(shadow.querySelector('.label').textContent, 'Added to DownloadForge');
});

test('no desktop app: "Open DownloadForge first"', async () => {
  const {hosts} = page({respond: async m => {
    if (m.action === 'listForFrame') throw new Error('Specified native messaging host not found.');
    return {ok: true};
  }});
  await settle();
  const shadow = hosts[0].shadow;
  await click(shadow.querySelector('.download'));
  await settle();
  assert.equal(shadow.querySelector('.download').dataset.state, 'error');
  assert.equal(shadow.querySelector('.label').textContent, 'Open DownloadForge first');
});

test('"Show the Download this video button" off keeps it off the page', async () => {
  const {hosts} = page({respond: async () => ({ok: true}), prefs: {show_button: false}});
  await settle();
  assert.ok(hosts.every(h => h.style.display === 'none'), 'every button hidden');
  const on = page({respond: async () => ({ok: true})});
  await settle();
  assert.equal(on.hosts[0].style.display, 'block');
});
