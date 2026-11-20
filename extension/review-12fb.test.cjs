// Phase 12F-b review (R-1..R-5): regressions found in the user's Chrome on 2026-11-16.
// Fixtures in fixtures/ were recorded from the live pages (structure kept, URLs and ids replaced).
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

const fixture = name => fs.readFileSync(path.join(__dirname, 'fixtures', name), 'utf8');
const facebookAdapter = require('./siteAdapters/facebook.js');
const instagramAdapter = require('./siteAdapters/instagram.js');

// Runs a MAIN-world page helper in a fresh context with a fake page.
function loadPageHelper(file, { scripts = [], title = '', fetchImpl = null } = {}) {
  const listeners = {};
  const dispatched = [];
  const xhrs = [];
  class FakeXHR {
    constructor() { this.handlers = {}; this.responseType = ''; this.responseText = ''; xhrs.push(this); }
    addEventListener(name, fn) { (this.handlers[name] ||= []).push(fn); }
    open() {}
    fire(text) { this.responseText = text; for (const fn of this.handlers.load || []) fn.call(this); }
  }
  const fetchCalls = [];
  const window = {
    fetch: async (url, init) => {
      fetchCalls.push({ url: String(url), init });
      if (fetchImpl) return fetchImpl(String(url), init);
      return { ok: false, json: async () => ({}), clone() { return this; } };
    },
    XMLHttpRequest: FakeXHR,
    addEventListener: (name, fn) => { listeners[name] = fn; },
    dispatchEvent: event => dispatched.push(event),
  };
  const document = {
    title,
    querySelectorAll: sel => sel.includes('application/json')
      ? scripts.map(s => ({ textContent: typeof s === 'string' ? s : JSON.stringify(s) }))
      : [],
    querySelector: () => null,
    addEventListener: () => {},
  };
  const context = {
    window, document, XMLHttpRequest: FakeXHR, URL, JSON, Promise, setTimeout, clearTimeout,
    CustomEvent: class { constructor(type, init) { this.type = type; this.detail = init?.detail; } },
  };
  window.document = document;
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, file), 'utf8'), context);
  const query = async (eventName, responseName, detail) => {
    const before = dispatched.length;
    await listeners[eventName]({ detail });
    for (let i = 0; i < 50 && !dispatched.slice(before).some(e => e.type === responseName); i++) {
      await new Promise(r => setTimeout(r, 5));
    }
    return dispatched.slice(before).find(e => e.type === responseName)?.detail?.record;
  };
  return { context, window, xhrs, fetchCalls, query };
}

test('R-1 Instagram photo + music: the music track is loaded from the post info when the page JSON has none', async () => {
  const page = JSON.parse(fixture('instagram-page-Dfmz93XygN0.json')).script;
  const info = fixture('instagram-media-info-Dfmz93XygN0.json');
  const helper = loadPageHelper('instagram-page.js', {
    scripts: [page],
    fetchImpl: async url => ({
      ok: /\/api\/v1\/media\/3770000000000000001\/info\/$/.test(url),
      json: async () => JSON.parse(info),
      clone() { return this; },
    }),
  });
  const record = await helper.query('df-query-instagram-media', 'df-response-instagram-media', { requestId: 'r1', shortcode: 'Dfmz93XygN0' });
  assert.ok(record, 'record for the photo post');
  assert.ok(helper.fetchCalls.some(c => c.url === '/api/v1/media/3770000000000000001/info/'), 'post info requested by media pk');
  assert.equal(record.musicUrl, 'https://audio.example.invalid/o1/v/t2/f2/m69/track.mp4?efg=x');

  const items = instagramAdapter.itemsFromRecord(record);
  const audio = items.find(i => i.audioState === 'Audio only');
  assert.ok(audio, 'menu offers the music track');
  assert.match(audio.filename, /\.m4a$/, 'audio-only MP4 is saved as .m4a (Music folder)');
  assert.ok(items.some(i => i.audioState === 'Photo' && i.quality === '1080x1440'), 'full-size photo row kept');
});

test('R-1 Instagram: a video post never triggers the post-info request', async () => {
  const page = JSON.parse(fixture('instagram-page-Dfmz93XygN0.json')).script;
  const node = page.require[0][3][0].__bbox.result.data.xdt_api__v1__media__shortcode__web_info.items[0];
  node.video_versions = [{ width: 720, height: 1280, url: 'https://instagram.example.invalid/v.mp4' }];
  const helper = loadPageHelper('instagram-page.js', { scripts: [page] });
  const record = await helper.query('df-query-instagram-media', 'df-response-instagram-media', { requestId: 'r2', shortcode: 'Dfmz93XygN0' });
  assert.ok(record);
  assert.equal(helper.fetchCalls.length, 0);
});

test('R-2 Facebook feed: multi-line GraphQL replies (one JSON per line) yield the video with author and caption', async () => {
  const helper = loadPageHelper('facebook-page.js');
  const xhr = new helper.window.XMLHttpRequest();
  xhr.open('POST', '/api/graphql/');
  xhr.fire(fixture('facebook-feed-graphql.ndjson'));
  const record = await helper.query('df-query-facebook', 'df-response-facebook', { requestId: 'f1', id: '7711223344' });
  assert.ok(record, 'feed video found');
  assert.equal(record.author, 'Loot Poot Stage');
  assert.equal(record.caption, 'Mastana Sohail Ahmed and Amanullah khan funny comedy');
  const qualities = facebookAdapter.itemsFromRecord(record).map(i => i.quality);
  assert.deepEqual(qualities, ['HD', '1080p', '720p', '540p', 'SD']);
});

test('R-3 Facebook watch page: caption from creation_story, never the tab title "(20+) Video"', async () => {
  const { scripts } = JSON.parse(fixture('facebook-watch-1881844386526344.json'));
  const helper = loadPageHelper('facebook-page.js', { scripts, title: '(20+) Video | Facebook' });
  const record = await helper.query('df-query-facebook', 'df-response-facebook', { requestId: 'w1', id: '1881844386526344' });
  assert.ok(record);
  assert.equal(record.author, 'Bharti Rathore');
  assert.equal(record.caption, 'Mna kr rhi hai');
  assert.equal(facebookAdapter.itemsFromRecord(record)[0].title, 'Bharti Rathore: Mna kr rhi hai');
});

test('R-3 Facebook: a generic tab title is not used as a caption', async () => {
  const { scripts } = JSON.parse(fixture('facebook-watch-1881844386526344.json'));
  const helper = loadPageHelper('facebook-page.js', { scripts: [scripts[0]], title: '(20+) Video | Facebook' });
  const record = await helper.query('df-query-facebook', 'df-response-facebook', { requestId: 'w2', id: '1881844386526344' });
  assert.ok(record);
  assert.ok(!/Video|\(20\+\)/.test(record.caption || ''), `caption was "${record.caption}"`);
});

test('R-4 Facebook DASH rows carry the chosen short side and reach the bridge without a url', async () => {
  const mpd = fixture('facebook-watch-1881844386526344.mpd');
  const items = facebookAdapter.itemsFromRecord({ id: '1', author: 'A', caption: 'B', dashManifest: mpd });
  assert.deepEqual(items.map(i => [i.quality, i.dashHeight]), [['1080p', 1080], ['720p', 720], ['540p', 540]]);

  const nativeRequests = [];
  const event = () => ({ addListener() {} });
  const storage = { async get() { return {}; }, async set() {}, async remove() {} };
  const browser = {
    runtime: { id: 'x', onMessage: event(), onInstalled: event(), async sendNativeMessage(host, payload) { nativeRequests.push(payload); return { ok: true, protocolVersion: 2 }; } },
    storage: { session: storage, local: storage },
    webRequest: { onHeadersReceived: event(), onBeforeRequest: event(), onBeforeSendHeaders: event() },
    tabs: { onRemoved: event(), onUpdated: event() },
    contextMenus: { onClicked: event(), async removeAll() {}, create() {} },
    downloads: { onCreated: event() },
    action: {},
  };
  const context = { browser, chrome: browser, console, URL, setTimeout, clearTimeout, TextEncoder, Uint8Array,
    btoa: v => Buffer.from(v, 'binary').toString('base64'), youtubeMedia: require('./youtube-media.js'),
    navigator: { userAgent: 'UA/1' }, module: { exports: {} } };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'background.js'), 'utf8'), context);
  const row = items.find(i => i.quality === '540p');
  const response = await context.enqueue({ ...row, referer: 'https://www.facebook.com/watch/?v=1' }, 7);
  assert.equal(response.ok, true, JSON.stringify(response));
  const sent = nativeRequests.find(r => r.action === 'download');
  assert.ok(sent, 'download reached the bridge');
  assert.equal(sent.url, '');
  assert.equal(sent.dashHeight, 540);
  assert.ok(sent.dashManifest.includes('v683794'));
});

test('R-3 Facebook: an object title on the stream node is never used as the caption', async () => {
  const { scripts } = JSON.parse(fixture('facebook-watch-1881844386526344.json'));
  const media = scripts[0].require[0][3][0].__bbox.require[0][3][1].__bbox.result.data.video.story.attachments[0].media;
  media.title = { ranges: [], text: '' }; // the shape facebook.com uses for `title` (2026-11-16)
  const helper = loadPageHelper('facebook-page.js', { scripts, title: '(20+) Video | Facebook' });
  const record = await helper.query('df-query-facebook', 'df-response-facebook', { requestId: 'w3', id: '1881844386526344' });
  assert.equal(record.caption, 'Mna kr rhi hai');
});

// Review 2026-11-20 (R-8): a comment that links to the same video carries the video's delivery
// data under the comment's author; the uploader must stay the author, whichever reply came first.
test('R-8 Facebook: a commenter linking to the video never becomes its author', async () => {
  const { scripts } = JSON.parse(fixture('facebook-watch-1881844386526344.json'));
  const comments = JSON.stringify(JSON.parse(fixture('facebook-comments-1881844386526344.json')).response);
  const query = { requestId: 'c1', id: '1881844386526344' };

  // Page data first, comments later (the order seen live).
  const helper = loadPageHelper('facebook-page.js', { scripts, title: '(20+) Video | Facebook' });
  const xhr = new helper.window.XMLHttpRequest();
  xhr.open('POST', '/api/graphql/');
  xhr.fire(comments);
  const record = await helper.query('df-query-facebook', 'df-response-facebook', query);
  assert.equal(record.author, 'Bharti Rathore');
  assert.equal(facebookAdapter.itemsFromRecord(record)[0].title, 'Bharti Rathore: Mna kr rhi hai');

  // Comments first, the video's own data later.
  const late = loadPageHelper('facebook-page.js', { title: '(20+) Video | Facebook' });
  for (const body of [comments, ...scripts.map(s => JSON.stringify(s))]) {
    const x = new late.window.XMLHttpRequest();
    x.open('POST', '/api/graphql/');
    x.fire(body);
  }
  const lateRecord = await late.query('df-query-facebook', 'df-response-facebook', { ...query, requestId: 'c2' });
  assert.equal(lateRecord.author, 'Bharti Rathore');
});
