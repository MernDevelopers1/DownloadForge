const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function loadBackground(rulesMock = null, extra = {}) {
  const events = {}, specs = {}, nativeRequests = [], downloadCalls = [];
  const event = name => ({ addListener(fn, filter, spec) { events[name] = fn; specs[name] = spec; } });
  const data = {}, downloads = new Map();
  const storage = { async get(key) { return structuredClone({ [key]: data[key] }); }, async set(value) { Object.assign(data, structuredClone(value)); }, async remove(key) { delete data[key]; } };
  const browser = {
    runtime: {
      id: 'extension-id',
      onMessage: event('message'),
      onInstalled: event('installed'),
      async sendNativeMessage(host, payload) {
        nativeRequests.push(structuredClone(payload));
        if (payload.action === 'rules') {
          return {
            ok: true,
            protocolVersion: 2,
            rules: rulesMock || {
              browser_integration: true,
              monitored_extensions: 'ZIP EXE MP4',
              min_size_bytes: 1024,
              excluded_sites: 'example.org *.internal.lan'
            }
          };
        }
        return { ok: true, protocolVersion: 2 };
      }
    },
    storage: { session: storage, local: storage },
    webRequest: { onHeadersReceived: event('response'), onBeforeRequest: event('beforeRequest'), onBeforeSendHeaders: event('requestHeaders') },
    tabs: { onRemoved: event('removed'), onUpdated: event('updated') },
    contextMenus: { onClicked: event('context'), async removeAll() {}, create() {} },
    downloads: {
      onCreated: event('download'),
      async pause(id) { downloadCalls.push(['pause', id]); if (downloads.has(id)) downloads.get(id).state = 'paused'; },
      async resume(id) { downloadCalls.push(['resume', id]); if (downloads.has(id)) downloads.get(id).state = 'in_progress'; },
      async cancel(id) { downloadCalls.push(['cancel', id]); downloads.delete(id); }
    },
    action: {}
  };
  const context = {
    browser,
    URL,
    URLSearchParams,
    Uint8Array,
    btoa: value => Buffer.from(value, 'binary').toString('base64'),
    youtubeMedia: require('./youtube-media.js'),
    module: { exports: {} },
    ...extra
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'background.js'), 'utf8'), context);
  return { context, events, browser, nativeRequests, downloadCalls, downloads };
}

test('interception rules evaluate correctly: monitored ext, size, excluded sites, alt-click, disabled', async () => {
  const { context } = loadBackground();
  const rules = context.parseRules({
    browser_integration: true,
    monitored_extensions: 'ZIP EXE MP4 R0*',
    min_size_bytes: 1024,
    excluded_sites: 'example.org *.internal.lan'
  });

  // 1. Monitored extension matches and size is above min
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/archive.zip', fileSize: 2048 }, rules, false), true);
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/part.r01', fileSize: 2048 }, rules, false), true);

  // 2. Unmonitored extension -> false (browser keeps download)
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/doc.pdf', fileSize: 2048 }, rules, false), false);

  // 3. Alt-click bypass -> false (browser keeps download)
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/archive.zip', fileSize: 2048 }, rules, true), false);

  // 4. Browser integration turned off -> false
  const disabledRules = { ...rules, browser_integration: false };
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/archive.zip', fileSize: 2048 }, disabledRules, false), false);

  // 5. File size smaller than min_size_bytes -> false
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/archive.zip', fileSize: 500 }, rules, false), false);

  // 6. Excluded site (exact or wildcard) -> false
  assert.equal(context.shouldIntercept({ url: 'https://example.org/archive.zip', fileSize: 2048 }, rules, false), false);
  assert.equal(context.shouldIntercept({ url: 'https://sub.internal.lan/archive.zip', fileSize: 2048 }, rules, false), false);

  // 7. URL without extension but with monitored MIME type -> true
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/download?id=123', mime: 'application/zip', fileSize: 2048 }, rules, false), true);

  // 8. URL without extension and unmonitored MIME type -> false
  assert.equal(context.shouldIntercept({ url: 'https://cdn.com/page?id=123', mime: 'text/html', fileSize: 2048 }, rules, false), false);
});

test('downloads.onCreated obeys interception rules and hands bypassed downloads back to browser', async () => {
  const { events, downloadCalls, nativeRequests, downloads } = loadBackground({
    browser_integration: true,
    monitored_extensions: 'ZIP EXE',
    min_size_bytes: 1000,
    excluded_sites: 'excluded.com'
  });

  // Case A: Unmonitored extension (.pdf) -> should NOT be intercepted (no pause, no cancel, no native request)
  const dl1 = { id: 1, url: 'https://cdn.com/file.pdf', filename: 'file.pdf', fileSize: 5000 };
  downloads.set(1, dl1);
  await events.download(dl1);
  assert.equal(downloadCalls.length, 0);
  assert.equal(nativeRequests.filter(r => r.action === 'download').length, 0);

  // Case B: Monitored extension (.zip) -> should be intercepted (pause -> nativeSend -> cancel)
  const dl2 = { id: 2, url: 'https://cdn.com/file.zip', filename: 'file.zip', fileSize: 5000 };
  downloads.set(2, dl2);
  await events.download(dl2);
  assert.ok(downloadCalls.some(([act, id]) => act === 'pause' && id === 2));
  assert.ok(downloadCalls.some(([act, id]) => act === 'cancel' && id === 2));
  assert.equal(nativeRequests.filter(r => r.action === 'download').length, 1);

  // Case C: Link without extension but with monitored MIME type (.zip) -> should be intercepted
  const dl3 = { id: 3, url: 'https://cdn.com/download?id=456', filename: 'download', mime: 'application/zip', fileSize: 5000 };
  downloads.set(3, dl3);
  await events.download(dl3);
  assert.ok(downloadCalls.some(([act, id]) => act === 'pause' && id === 3));
  assert.ok(downloadCalls.some(([act, id]) => act === 'cancel' && id === 3));
  assert.equal(nativeRequests.filter(r => r.action === 'download').length, 2);
});

// P6 review: the real Alt-click path. The page's content script reports a trusted Alt-click with
// `bypassNext`; the download the browser then creates must stay in the browser untouched.
test('Alt-click reported by the content script hands the next download back to the browser', async () => {
  const { events, downloadCalls, nativeRequests, downloads } = loadBackground({
    browser_integration: true, monitored_extensions: 'ZIP', min_size_bytes: 0, excluded_sites: ''
  });
  const sender = { id: 'extension-id', tab: { id: 7 } };
  const reply = await new Promise(resolve => { if (events.message({ action: 'bypassNext' }, sender, resolve) !== true) resolve(undefined); });
  assert.equal(reply.ok, true);
  const item = { id: 9, url: 'https://cdn.com/file.zip', filename: 'file.zip' };
  downloads.set(9, item);
  await events.download(item);
  assert.deepEqual(downloadCalls, []);
  assert.equal(nativeRequests.filter(r => r.action === 'download').length, 0);
  // The bypass is used once: the next monitored download is captured again.
  const next = { id: 10, url: 'https://cdn.com/other.zip', filename: 'other.zip' };
  downloads.set(10, next);
  await events.download(next);
  assert.ok(downloadCalls.some(([act, id]) => act === 'pause' && id === 10));
});

// P6 review: a native host that predates the protocol (no protocolVersion in its reply) is a
// visible mismatch, not silently "connected".
test('a native host without protocolVersion is reported as a version mismatch', async () => {
  const { events, browser } = loadBackground();
  browser.runtime.sendNativeMessage = async () => ({ ok: true, version: '0.1.0', engine: 'DownloadForge Native' });
  const reply = await new Promise(resolve => { if (events.message({ action: 'status' }, { id: 'extension-id' }, resolve) !== true) resolve(undefined); });
  assert.equal(reply.ok, false);
  assert.match(reply.error, /protocol version mismatch/i);
});

// Phase 9 review (P9-0, P8-3): a link without an extension is probed once with HEAD, and only
// then. The first version probed every download it did not take (each .pdf, each small file),
// sending an extra cookie-less request to the site for each.
test('only extension-less downloads with no usable type are probed, and the probe decides', async () => {
  const probes = [];
  const fetch = async (url, opts) => {
    probes.push([url, opts && opts.method]);
    return {
      ok: true,
      headers: new Map([
        ['content-type', 'application/octet-stream'],
        ['content-disposition', 'attachment; filename="report-2026.zip"'],
        ['content-length', '5000']
      ])
    };
  };
  const { events, downloadCalls, nativeRequests, downloads } = loadBackground({
    browser_integration: true,
    monitored_extensions: 'ZIP EXE',
    min_size_bytes: 1000,
    excluded_sites: 'excluded.com'
  }, { fetch });

  // A named file of a type that is not monitored: no probe, stays in the browser.
  const pdf = { id: 11, url: 'https://cdn.com/file.pdf', filename: 'file.pdf', fileSize: 5000 };
  downloads.set(11, pdf);
  await events.download(pdf);
  // A known, unmonitored MIME type without an extension: no probe either.
  const page = { id: 12, url: 'https://cdn.com/view?id=1', filename: '', mime: 'text/html', fileSize: 5000 };
  downloads.set(12, page);
  await events.download(page);
  assert.deepEqual(probes, []);
  assert.equal(downloadCalls.length, 0);

  // No extension and a generic type: one HEAD; its Content-Disposition names a .zip.
  const opaque = { id: 13, url: 'https://cdn.com/download?id=99', filename: '', mime: 'application/octet-stream', fileSize: 5000 };
  downloads.set(13, opaque);
  await events.download(opaque);
  assert.deepEqual(probes, [['https://cdn.com/download?id=99', 'HEAD']]);
  assert.ok(downloadCalls.some(([act, id]) => act === 'cancel' && id === 13));
  assert.equal(nativeRequests.filter(r => r.action === 'download').length, 1);
});
