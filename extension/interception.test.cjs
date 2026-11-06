const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function loadBackground(rulesMock = null) {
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
            rules: rulesMock || {
              browser_integration: true,
              monitored_extensions: 'ZIP EXE MP4',
              min_size_bytes: 1024,
              excluded_sites: 'example.org *.internal.lan'
            }
          };
        }
        return { ok: true };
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
    module: { exports: {} }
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
});
