const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

function loadBackground(rulesMock = null, extra = {}) {
  const events = {}, specs = {}, nativeRequests = [], downloadCalls = [], menus = [];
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
    contextMenus: { onClicked: event('context'), async removeAll() {}, create(spec) { menus.push(spec); } },
    downloads: {
      onCreated: event('download'),
      async pause(id) { downloadCalls.push(['pause', id]); if (downloads.has(id)) downloads.get(id).state = 'paused'; },
      async resume(id) { downloadCalls.push(['resume', id]); if (downloads.has(id)) downloads.get(id).state = 'in_progress'; },
      async cancel(id) { downloadCalls.push(['cancel', id]); downloads.delete(id); },
      async erase(query) { downloadCalls.push(['erase', query.id]); }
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
    navigator: { userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0' },
    module: { exports: {} },
    ...extra
  };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'background.js'), 'utf8'), context);
  return { context, events, browser, nativeRequests, downloadCalls, downloads, menus };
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
  for (const [fileSize, totalBytes, expected] of [[-1, 500, false], [-1, 1024, true], [-1, -1, true]]) {
    assert.equal(context.shouldIntercept({ url: 'https://cdn.com/file.zip', fileSize, totalBytes }, rules), expected);
  }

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
  const item = { id: 9, tabId: 7, url: 'https://cdn.com/file.zip', filename: 'file.zip' };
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

test('without tab metadata only the Alt-clicked link bypasses interception', async () => {
  const { events, downloads, downloadCalls } = loadBackground();
  const sender = { id: 'extension-id', tab: { id: 7 } };
  const url = 'https://cdn.com/file.zip';
  await new Promise(resolve => events.message({ action: 'bypassNext', url }, sender, resolve));
  for (const [id, target] of [[1, 'https://other.com/a.zip'], [2, url]]) {
    const item = { id, url: target, filename: 'file.zip' };
    downloads.set(id, item);
    await events.download(item);
  }
  assert.deepEqual(downloadCalls.filter(([act]) => act === 'pause').map(([, id]) => id), [1]);
});

test('a different tab cannot consume a pending Alt-click', async () => {
  const { events, downloads, downloadCalls } = loadBackground();
  const sender = { id: 'extension-id', tab: { id: 7 } };
  const url = 'https://cdn.com/file.zip';
  await new Promise(resolve => events.message({ action: 'bypassNext', url }, sender, resolve));
  for (const [id, tabId] of [[1, 8], [2, 7], [3, 7]]) {
    const item = { id, tabId, url, filename: 'file.zip' };
    downloads.set(id, item);
    await events.download(item);
  }
  assert.deepEqual(downloadCalls.filter(([act]) => act === 'pause').map(([, id]) => id), [1, 3]);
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
  assert.equal(nativeRequests.find(r => r.action === 'download').filename, 'report-2026.zip');
});

test('GitHub release asset keeps its attachment name through the native handoff', async () => {
  const fetch = async () => ({ok:true, headers:new Map([
    ['content-type', 'application/octet-stream'],
    ['content-disposition', 'attachment; filename=Git-2.56.1.2-64-bit.exe']
  ])});
  const {events,nativeRequests} = loadBackground(null,{fetch});
  const finalUrl = 'https://release-assets.githubusercontent.com/assets/opaque-id';
  await events.download({id:41,url:'https://github.com/git-for-windows/git/releases/download/version/Git-2.56.1.2-64-bit.exe',
    finalUrl, mime:'application/octet-stream', filename:'',fileSize:5000});
  const sent = nativeRequests.find(r => r.action === 'download');
  assert.equal(sent.url,finalUrl);
  assert.equal(sent.filename,'Git-2.56.1.2-64-bit.exe');
});

test('opaque installer names prefer UTF-8 disposition and preserve browser Save As', async () => {
  const fetch = async () => ({ok:true, headers:new Map([
    ['content-disposition', "attachment; filename=fallback.exe; filename*=UTF-8''ChatGPT%20Setup.exe"]
  ])});
  const {events,nativeRequests} = loadBackground(null,{fetch});
  const item = {id:42,url:'https://cdn.example/download',mime:'application/octet-stream',fileSize:5000};
  await events.download(item);
  await events.download({...item,id:43,filename:'C:\\Downloads\\Chosen.exe'});
  assert.deepEqual(nativeRequests.filter(r=>r.action==='download').map(r=>r.filename),['ChatGPT Setup.exe','Chosen.exe']);
});

test('a signed redirect declining HEAD retains the installer name and respects exclusions', async () => {
  const {events,nativeRequests} = loadBackground(null,{fetch:async()=>({ok:false})});
  const item = {id:44,url:'https://cdn.example/ChatGPTSetup.exe',finalUrl:'https://assets.example/opaque-id',
    filename:'',mime:'application/octet-stream',fileSize:5000};
  await events.download(item);
  await events.download({...item,id:45,url:'https://example.org/Excluded.exe'});
  await events.download({...item,id:46,mime:'text/html'});
  assert.deepEqual(nativeRequests.filter(r=>r.action==='download').map(r=>r.filename),['ChatGPTSetup.exe']);
});

test('Microsoft installer rejecting HEAD uses a bounded GET and the full response size', async () => {
  const calls = [];
  let cancelled = false;
  const fetch = async (_, options) => {
    calls.push([options.method, options.credentials, options.headers?.Range]);
    if (options.method === 'HEAD') return {ok:false,status:405};
    return {ok:true,status:206,body:{async cancel(){cancelled=true;}},headers:new Map([
      ['content-type','application/octet-stream'], ['content-length','1'],
      ['content-range','bytes 0-0/204800'],
      ['content-disposition', 'attachment; filename="ChatGPT Installer.exe"; filename*=UTF-8\'\'ChatGPT%20Installer.exe']
    ])};
  };
  const {events,nativeRequests} = loadBackground(null,{fetch});
  await events.download({id:47,url:'https://get.microsoft.com/installer/download/9PLM9XGG6VKS',
    filename:'',mime:'application/octet-stream'});
  assert.deepEqual(calls,[['HEAD','omit',undefined],['GET','omit','bytes=0-0']]);
  assert.ok(cancelled);
  assert.equal(nativeRequests.find(r=>r.action==='download').filename,'ChatGPT Installer.exe');
});

test('downloads.onCreated calls downloads.erase and attaches navigator.userAgent (O-4)', async () => {
  const { events, downloadCalls, nativeRequests, downloads } = loadBackground({
    browser_integration: true,
    monitored_extensions: 'ZIP',
    min_size_bytes: 1000
  });

  const dl = { id: 42, url: 'https://cdn.com/archive.zip', filename: 'archive.zip', fileSize: 5000 };
  downloads.set(42, dl);
  await events.download(dl);

  // Erase must be called on Chrome's download item
  assert.ok(downloadCalls.some(([act, id]) => act === 'cancel' && id === 42), 'download must be canceled');
  assert.ok(downloadCalls.some(([act, id]) => act === 'erase' && id === 42), 'canceled download must be erased');

  // Request to desktop must contain navigator.userAgent
  const req = nativeRequests.find(r => r.action === 'download');
  assert.ok(req, 'download request sent to desktop');
  assert.equal(req.requestHeaders?.['user-agent'], 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0');
});

test('cross-tab headers lookup when DownloadItem has no tabId (O-4)', async () => {
  const { events, nativeRequests, downloads } = loadBackground({
    browser_integration: true,
    monitored_extensions: 'ZIP',
    min_size_bytes: 1000
  });

  // Tab 3 made a request to the protected CDN URL with auth & cookie headers
  events.requestHeaders({
    tabId: 3,
    url: 'https://protected-cdn.com/dataset.zip',
    requestHeaders: [
      { name: 'User-Agent', value: 'Custom-Browser-UA/1.0' },
      { name: 'Authorization', value: 'Bearer secret_cdn_token' },
      { name: 'Cookie', value: 'session_token=xyz987' }
    ]
  });

  // Chrome download created without tabId (tabId undefined or -1)
  const dl = { id: 77, url: 'https://protected-cdn.com/dataset.zip', filename: 'dataset.zip', fileSize: 5000 };
  downloads.set(77, dl);
  await events.download(dl);

  const req = nativeRequests.find(r => r.action === 'download');
  assert.ok(req);
  assert.equal(req.requestHeaders?.authorization, 'Bearer secret_cdn_token');
  assert.equal(req.requestHeaders?.cookie, 'session_token=xyz987');
  assert.equal(req.requestHeaders?.['user-agent'], 'Custom-Browser-UA/1.0');
});

test('test server returns 403 unless User-Agent matches the browser UA (O-4)', async () => {
  const http = require('node:http');
  const expectedUA = 'DownloadForgeBrowserUA/2026.11';
  let serverHits = 0;
  let rejectedHits = 0;

  const server = http.createServer((req, res) => {
    serverHits++;
    if (req.headers['user-agent'] === expectedUA) {
      res.writeHead(200, { 'Content-Type': 'application/zip' });
      res.end('PKfakezipcontent');
    } else {
      rejectedHits++;
      res.writeHead(403, { 'Content-Type': 'text/plain' });
      res.end('Forbidden: UA mismatch');
    }
  });

  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const port = server.address().port;
  const targetUrl = `http://127.0.0.1:${port}/bundle.zip`;

  try {
    const { events, nativeRequests, downloads } = loadBackground({
      browser_integration: true,
      monitored_extensions: 'ZIP',
      min_size_bytes: 0
    }, {
      navigator: { userAgent: expectedUA }
    });

    const dl = { id: 88, url: targetUrl, filename: 'bundle.zip', fileSize: 5000 };
    downloads.set(88, dl);
    await events.download(dl);

    const req = nativeRequests.find(r => r.action === 'download');
    assert.ok(req);
    assert.equal(req.requestHeaders?.['user-agent'], expectedUA);

    // Verify against the real local HTTP test server
    const fetchWithUA = await fetch(targetUrl, {
      headers: { 'User-Agent': req.requestHeaders['user-agent'] }
    });
    assert.equal(fetchWithUA.status, 200, 'server returns 200 with matching UA');

    const fetchWithoutUA = await fetch(targetUrl, {
      headers: { 'User-Agent': 'OtherUA/0.1' }
    });
    assert.equal(fetchWithoutUA.status, 403, 'server returns 403 without matching UA');
  } finally {
    server.close();
  }
});

// Phase 13 (P13-4, boards ExtPopup / ExtOptions): the extension's own switches, kept in
// storage.local `prefs`, add to the desktop's rules: "Capture downloads" off hands every download
// back to the browser, and the extension's ignored sites join the desktop's excluded sites.
test('the extension prefs turn capture off and add ignored sites', async () => {
  const zip = (id, host) => ({ id, url: `https://${host}/file.zip`, filename: 'file.zip', fileSize: 5000 });
  const rules = { browser_integration: true, monitored_extensions: 'ZIP', min_size_bytes: 0, excluded_sites: 'excluded.com' };
  {
    const { events, browser, nativeRequests, downloads } = loadBackground(rules);
    await browser.storage.local.set({ prefs: { capture_enabled: false } });
    const dl = zip(21, 'cdn.com');
    downloads.set(21, dl);
    await events.download(dl);
    assert.equal(nativeRequests.filter(r => r.action === 'download').length, 0, 'capture off');
    await browser.storage.local.set({ prefs: { capture_enabled: true, ignored_sites: ['*.Mirror.org'] } });
    const ignored = zip(22, 'eu.mirror.org');
    downloads.set(22, ignored);
    await events.download(ignored);
    assert.equal(nativeRequests.filter(r => r.action === 'download').length, 0, 'ignored site');
    const still = zip(23, 'excluded.com');
    downloads.set(23, still);
    await events.download(still);
    assert.equal(nativeRequests.filter(r => r.action === 'download').length, 0, 'desktop excluded site');
    const taken = zip(24, 'cdn.com');
    downloads.set(24, taken);
    await events.download(taken);
    assert.equal(nativeRequests.filter(r => r.action === 'download').length, 1, 'captured');
  }
});

// Phase 13 (P13-4, board BrowserMenu): the right-click entries use the board's words.
test('right-click menu: "Download with DownloadForge" and "Download all links on page"', async () => {
  const { events, menus } = loadBackground();
  await events.installed?.({});
  await new Promise(r => setTimeout(r, 0));
  const titles = Object.fromEntries(menus.map(m => [m.id, m.title]));
  assert.equal(titles['downloadforge-link'], 'Download with DownloadForge');
  assert.equal(titles['downloadforge-page'], 'Download all links on page');
});
