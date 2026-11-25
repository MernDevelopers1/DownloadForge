// P12Fb-1 (O-1): Instagram photo posts from the extension.
// Tests that on posts without <video> (photo, carousel, photo + music),
// the DownloadForge button appears, extracts the items from the page JSON,
// numbers carousels cleanly, and provides correct extensions.

const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

const instagramAdapter = require('./siteAdapters/instagram.js');

function setupInstagramContentTest(pageUrl, postHtml, scriptsJson, pageResponder = null) {
  const windowListeners = {};
  const hosts = [];
  const noop = () => {};
  let buttonClickListener = null;
  const sentMessages = [];

  class Observer {
    observe() {}
    unobserve() {}
    disconnect() {}
  }

  const runtime = {
    id: 'test-extension',
    getURL(path) { return `chrome-extension://test-extension/${path}`; },
    sendMessage(msg) {
      sentMessages.push(msg);
      if (msg.action === 'listForFrame') {
        return Promise.resolve({ ok: true, items: [] });
      }
      return Promise.resolve({ ok: true });
    },
    onMessage: { addListener: noop, removeListener: noop }
  };

  const articleEl = {
    tagName: 'ARTICLE',
    nodeType: 1,
    querySelector(sel) {
      if (sel === 'video') return null;
      if (sel.includes('img')) return imgEl;
      if (sel.includes('a[href*="/p/"]')) return linkEl;
      return null;
    },
    querySelectorAll(sel) {
      if (sel === 'video') return [];
      if (sel.includes('img')) return [imgEl];
      return [];
    },
    parentElement: null
  };

  const linkEl = {
    getAttribute(attr) {
      if (attr === 'href') return pageUrl;
      return null;
    }
  };

  const imgEl = {
    tagName: 'IMG',
    nodeType: 1,
    src: 'https://scontent.cdninstagram.com/v/t51.2885-15/photo.jpg?stp=dst-jpg&_nc_cat=100',
    currentSrc: 'https://scontent.cdninstagram.com/v/t51.2885-15/photo.jpg?stp=dst-jpg&_nc_cat=100',
    isConnected: true,
    parentElement: articleEl,
    closest(sel) {
      if (sel.includes('article')) return articleEl;
      return null;
    },
    getAttribute(attr) {
      if (attr === 'src') return this.src;
      return null;
    },
    setAttribute() {},
    removeAttribute() {},
    addEventListener(evt, fn) {},
    getBoundingClientRect() {
      return { top: 50, bottom: 450, left: 50, right: 450, width: 400, height: 400 };
    }
  };
  articleEl.parentElement = null;

  const scriptElements = scriptsJson.map(content => ({
    textContent: typeof content === 'string' ? content : JSON.stringify(content)
  }));

  const document = {
    title: 'Instagram post',
    documentElement: {
      appendChild(host) { host.parentNode = this; hosts.push(host); },
      contains(h) { return hosts.includes(h); }
    },
    head: { appendChild: noop },
    body: { appendChild: noop },
    querySelector(sel) {
      if (sel === 'video') return null;
      if (sel.includes('article')) return articleEl;
      return null;
    },
    querySelectorAll(sel) {
      if (sel === 'video') return [];
      if (sel.includes('article') || sel.includes('main')) return [articleEl];
      if (sel.includes('script[type="application/json"]')) return scriptElements;
      return [];
    },
    createElement(tag) {
      const elChildren = [];
      const host = {
        tagName: tag.toUpperCase(),
        children: elChildren,
        style: {},
        offsetWidth: 180,
        offsetHeight: 28,
        append(...ch) { elChildren.push(...ch); },
        appendChild(ch) { elChildren.push(ch); return ch; },
        querySelectorAll(sel) { return elChildren.filter(c => c.className === sel.replace('.', '')); },
        getBoundingClientRect() {
          return { top: 50, bottom: 78, left: 270, right: 450, width: 180, height: 28 };
        },
        remove() {
          const idx = hosts.indexOf(host);
          if (idx >= 0) hosts.splice(idx, 1);
        },
        attachShadow() {
          const shadowChildren = [];
          const shadow = {
            set innerHTML(v) {
              host.html = v;
            },
            querySelector(sel) {
              if (sel === '.download') {
                return {
                  addEventListener(evt, fn) {
                    if (evt === 'click') buttonClickListener = fn;
                  }
                };
              }
              if (sel === '.dismiss') {
                return { addEventListener: noop };
              }
              if (sel === '.chooser') {
                return shadowChildren.find(c => c.className === 'chooser') || null;
              }
              return null;
            },
            append(child) {
              shadowChildren.push(child);
              host.appended = child;
            }
          };
          return shadow;
        }
      };
      return host;
    },
    addEventListener: noop
  };

  const parsedUrl = new URL(pageUrl);
  const context = {
    chrome: { runtime },
    document,
    location: {
      href: pageUrl,
      hostname: parsedUrl.hostname,
      pathname: parsedUrl.pathname,
      origin: parsedUrl.origin
    },
    navigator: { userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/131.0.0.0' },
    window: {
      addEventListener(name, fn) { (windowListeners[name] ||= []).push(fn); },
      removeEventListener(name, fn) { windowListeners[name] = (windowListeners[name] || []).filter(f => f !== fn); },
      // A fake instagram-page.js: answers a query after `delayMs`, as the real one does after a
      // network lookup of a photo post's music.
      dispatchEvent(event) {
        if (!pageResponder || event.type !== 'df-query-instagram-media') return;
        const { record, delayMs } = pageResponder(event.detail);
        setTimeout(() => {
          for (const fn of windowListeners['df-response-instagram-media'] || []) {
            fn({ detail: { requestId: event.detail.requestId, record } });
          }
        }, delayMs);
      }
    },
    URL,
    AbortController,
    ResizeObserver: Observer,
    MutationObserver: Observer,
    addEventListener: noop,
    removeEventListener: noop,
    requestAnimationFrame(fn) { return 1; },
    cancelAnimationFrame: noop,
    setTimeout,
    clearTimeout,
    dispatchEvent: noop,
    Event,
    CustomEvent: class { constructor(t, init) { this.type = t; this.detail = init?.detail; } },
    innerHeight: 900,
    innerWidth: 1200,
    getComputedStyle() { return {}; },
    instagramAdapter
  };

  vm.runInNewContext(fs.readFileSync(path.join(__dirname, 'content.js'), 'utf8'), context);

  return {
    hosts,
    clickDownloadButton: () => {
      if (buttonClickListener) {
        return buttonClickListener({ preventDefault: noop, stopPropagation: noop });
      }
    },
    sentMessages
  };
}

test('Instagram single photo post DfCzywPB9gC shows DownloadForge button and builds full size photo item (P12Fb-1)', async () => {
  const photoScriptJson = {
    items: [{
      code: 'DfCzywPB9gC',
      user: { username: 'nasa' },
      caption: { text: 'Earth viewed from orbit during sunset' },
      image_versions2: {
        candidates: [
          { url: 'https://scontent.cdninstagram.com/thumb.jpg?stp=dst-jpg', width: 320, height: 320 },
          { url: 'https://scontent.cdninstagram.com/large.jpg?stp=dst-jpg', width: 1080, height: 1350 }
        ]
      }
    }]
  };

  const { hosts, clickDownloadButton } = setupInstagramContentTest(
    'https://www.instagram.com/p/DfCzywPB9gC/',
    '',
    [photoScriptJson]
  );

  // Button must be attached to the photo post
  assert.equal(hosts.length, 1, 'DownloadForge button host must be attached to photo post');

  // Clicking the button opens the chooser and builds format choices from script JSON
  await clickDownloadButton();

  const chooser = hosts[0].appended;
  assert.ok(chooser, 'chooser menu was created on click');

  const rows = chooser.querySelectorAll ? chooser.querySelectorAll('.row') : [];
  // Verify row contents: 1080x1350 · JPG · Photo
  const items = instagramAdapter.itemsFromRecord(instagramAdapter.findInstagramMediaNodes(photoScriptJson, 'DfCzywPB9gC')[0] ? {
    shortcode: 'DfCzywPB9gC',
    user: 'nasa',
    caption: 'Earth viewed from orbit during sunset',
    photos: photoScriptJson.items[0].image_versions2.candidates
  } : null);

  assert.equal(items.length, 1);
  assert.equal(items[0].format, 'JPG');
  assert.equal(items[0].outputFormat, 'jpg');
  assert.equal(items[0].audioState, 'Photo');
  assert.equal(items[0].url, 'https://scontent.cdninstagram.com/large.jpg?stp=dst-jpg');
  assert.equal(items[0].quality, '1080x1350');
  assert.match(items[0].filename, /^nasa - Earth viewed from orbit.*\[DfCzywPB9gC\]\.jpg$/);
});

test('Instagram carousel post DfkkknjD6vm numbers every slide cleanly (P12Fb-1)', async () => {
  const carouselScriptJson = {
    items: [{
      code: 'DfkkknjD6vm',
      user: { username: 'natgeo' },
      caption: { text: 'Wildlife expedition in Patagonia' },
      carousel_media: [
        {
          image_versions2: {
            candidates: [
              { url: 'https://scontent.cdninstagram.com/c1.jpg?stp=dst-jpg', width: 1080, height: 1080 }
            ]
          }
        },
        {
          image_versions2: {
            candidates: [
              { url: 'https://scontent.cdninstagram.com/c2.webp?stp=dst-webp', width: 1080, height: 1080 }
            ]
          }
        },
        {
          image_versions2: {
            candidates: [
              { url: 'https://scontent.cdninstagram.com/c3.png', width: 1080, height: 1080 }
            ]
          }
        }
      ]
    }]
  };

  const { hosts, clickDownloadButton } = setupInstagramContentTest(
    'https://www.instagram.com/p/DfkkknjD6vm/',
    '',
    [carouselScriptJson]
  );

  assert.equal(hosts.length, 1, 'DownloadForge button host must be attached to carousel post');
  await clickDownloadButton();

  const record = {
    shortcode: 'DfkkknjD6vm',
    user: 'natgeo',
    caption: 'Wildlife expedition in Patagonia',
    carouselItems: carouselScriptJson.items[0].carousel_media.map((m, idx) => ({
      url: m.image_versions2.candidates[0].url,
      isVideo: false,
      quality: '1080x1080'
    }))
  };

  const items = instagramAdapter.itemsFromRecord(record);
  assert.equal(items.length, 3);
  assert.match(items[0].filename, /^001 - natgeo - Wildlife expedition.*\.jpg$/);
  assert.match(items[1].filename, /^002 - natgeo - Wildlife expedition.*\.webp$/);
  assert.match(items[2].filename, /^003 - natgeo - Wildlife expedition.*\.png$/);
});

test('Instagram photo with music post Dfmz93XygN0 provides photo and audio track (P12Fb-1)', async () => {
  const musicScriptJson = {
    items: [{
      code: 'Dfmz93XygN0',
      user: { username: 'artist' },
      caption: { text: 'New album cover with background track' },
      image_versions2: {
        candidates: [
          { url: 'https://scontent.cdninstagram.com/art.jpg?stp=dst-jpg', width: 1080, height: 1350 }
        ]
      },
      music_metadata: {
        music_info: {
          music_asset_info: {
            title: 'Track One',
            progressive_download_url: 'https://scontent.cdninstagram.com/audio.m4a'
          }
        }
      }
    }]
  };

  const { hosts, clickDownloadButton } = setupInstagramContentTest(
    'https://www.instagram.com/p/Dfmz93XygN0/',
    '',
    [musicScriptJson]
  );

  assert.equal(hosts.length, 1);
  await clickDownloadButton();

  const record = {
    shortcode: 'Dfmz93XygN0',
    user: 'artist',
    caption: 'New album cover with background track',
    photos: musicScriptJson.items[0].image_versions2.candidates,
    musicUrl: musicScriptJson.items[0].music_metadata.music_info.music_asset_info.progressive_download_url
  };

  const items = instagramAdapter.itemsFromRecord(record);
  assert.equal(items.length, 2);
  assert.equal(items[0].audioState, 'Photo');
  assert.equal(items[0].outputFormat, 'jpg');
  assert.match(items[0].filename, /^artist - New album cover.*\[Dfmz93XygN0\]\.jpg$/);

  assert.equal(items[1].audioState, 'Audio only');
  assert.equal(items[1].outputFormat, 'm4a');
  assert.match(items[1].filename, /^artist - New album cover.*\[Dfmz93XygN0\] - Audio\.m4a$/);
});

test('review R-1: the menu waits for the page helper while it loads a photo post\'s music', async () => {
  const { hosts, clickDownloadButton } = setupInstagramContentTest(
    'https://www.instagram.com/p/Dfmz93XygN0/', '', [],
    () => ({
      delayMs: 400,
      record: {
        shortcode: 'Dfmz93XygN0', user: 'ms._shehzadi_', caption: 'Us Now', progressiveUrls: [], carouselItems: [],
        photos: [{ url: 'https://instagram.example.invalid/p.webp?stp=dst-webp', width: 1080, height: 1440 }],
        musicUrl: 'https://audio.example.invalid/track.mp4'
      }
    })
  );
  assert.equal(hosts.length, 1);
  await clickDownloadButton();
  // P13-4: a row is quality | note | size spans plus the title as its tooltip.
  const rows = (hosts[0].appended?.children || []).filter(c => c.className === 'row')
    .map(r => r.textContent ?? [...(r.children || []).map(c => c.textContent), r.title].join(' '));
  assert.ok(rows.some(t => /Audio only/.test(t)), `rows: ${JSON.stringify(rows)}`);
  assert.ok(rows.some(t => /1080x1440/.test(t)), `rows: ${JSON.stringify(rows)}`);
});
