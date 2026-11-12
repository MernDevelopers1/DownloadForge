// TikTok adapter: reads the page's own data (not sniffed requests), so the menu lists the real
// video in every quality, never hover previews or duplicate chunks. Shape recorded from a live
// video page (2026-11-12) and redacted.
const test = require('node:test');
const assert = require('node:assert/strict');
const adapter = require('./siteAdapters/tiktok.js');

const page = {
  __DEFAULT_SCOPE__: {
    'webapp.video-detail': {
      itemInfo: {
        itemStruct: {
          id: '7000000000000000001',
          desc: 'Dance: "fun" / test?  #tag',
          author: {uniqueId: 'someone'},
          video: {
            duration: 95, width: 720, height: 1280,
            playAddr: 'https://v16.example/video/tos/play-ve/a/?x=1',
            downloadAddr: 'https://v16.example/video/tos/play-ve/d/?x=1',
            bitrateInfo: [
              {GearName: 'normal_720_0', Bitrate: 1173641, PlayAddr: {Width: 720, Height: 1280, DataSize: '13952987', UrlList: ['https://v16.example/video/tos/720/?a=1', 'https://v19.example/video/tos/720/?a=1']}},
              {GearName: 'adapt_lowest_1080_1', Bitrate: 1423099, PlayAddr: {Width: 1080, Height: 1920, DataSize: '16918695', UrlList: ['https://v16.example/video/tos/1080/?a=1']}},
              {GearName: 'adapt_540_1', Bitrate: 501004, PlayAddr: {Width: 576, Height: 1024, DataSize: '5956254', UrlList: ['https://v16.example/video/tos/540/?a=1']}},
              {GearName: 'dup_720', Bitrate: 1173641, PlayAddr: {Width: 720, Height: 1280, DataSize: '13952987', UrlList: ['https://v16.example/video/tos/720/?a=1']}},
            ],
          },
        },
      },
    },
  },
};

test('lists each quality once, best first, with size and a readable title', () => {
  const items = adapter.tiktokItems(page, '7000000000000000001');
  assert.deepEqual(items.map(i => i.quality), ['1080p', '720p', '576p']);
  assert.equal(items[0].url, 'https://v16.example/video/tos/1080/?a=1');
  assert.equal(items[0].size, 16918695);
  assert.equal(items[0].audioState, 'Video + audio');
  assert.equal(items[0].format, 'MP4');
  assert.match(items[0].title, /^@someone: Dance/);
  assert.match(items[0].filename, /^[^\\/:*?"<>|]+\.mp4$/);
  assert.match(items[0].filename, /7000000000000000001/);
});

test('falls back to playAddr when there is no bitrate list', () => {
  const p = JSON.parse(JSON.stringify(page));
  delete p.__DEFAULT_SCOPE__['webapp.video-detail'].itemInfo.itemStruct.video.bitrateInfo;
  const items = adapter.tiktokItems(p, '7000000000000000001');
  assert.equal(items.length, 1);
  assert.equal(items[0].url, 'https://v16.example/video/tos/play-ve/a/?x=1');
});

test('a different video id returns nothing (feed pages hold one item only)', () => {
  assert.deepEqual(adapter.tiktokItems(page, '999'), []);
});

test('id from a link or path, and extraction from page HTML', () => {
  assert.equal(adapter.tiktokId('/@someone/video/7000000000000000001?lang=en'), '7000000000000000001');
  assert.equal(adapter.tiktokId('https://www.tiktok.com/@a.b/video/123'), '123');
  assert.equal(adapter.tiktokId('/foryou'), '');
  const html = '<html><script id="__UNIVERSAL_DATA_FOR_REHYDRATION__" type="application/json">' + JSON.stringify(page) + '</script></html>';
  assert.equal(adapter.tiktokItems(adapter.dataFromHtml(html), '7000000000000000001').length, 3);
  assert.equal(adapter.dataFromHtml('<html></html>'), null);
});

test('a feed item captured from the API gives the same rows; the player wrapper gives the id', () => {
  const struct = page.__DEFAULT_SCOPE__['webapp.video-detail'].itemInfo.itemStruct;
  assert.deepEqual(adapter.itemsFromStruct(struct).map(i => i.quality), ['1080p', '720p', '576p']);
  assert.deepEqual(adapter.itemsFromStruct({id: '1'}), []);
  const wrapper = {id: 'xgwrapper-0-7706974005353336097', parentElement: null};
  const video = {id: '', parentElement: {id: '', parentElement: wrapper}};
  assert.equal(adapter.idFromPlayer(video), '7706974005353336097');
  assert.equal(adapter.idFromPlayer({id: '', parentElement: null}), '');
});

test('the page helper keeps items from feed API responses and answers queries by id', async () => {
  const listeners = {};
  const dispatched = [];
  const fakeFetchBody = {itemList: [{id: '42', author: {uniqueId: 'a'}, video: {playAddr: 'https://cdn.example/42.mp4'}}]};
  global.window = {
    fetch: async () => ({clone: () => ({json: async () => fakeFetchBody})}),
    addEventListener: (n, f) => { listeners[n] = f; },
    dispatchEvent: e => dispatched.push(e),
  };
  global.document = {getElementById: () => null, addEventListener: () => {}};
  global.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };
  delete require.cache[require.resolve('./tiktok-page.js')];
  require('./tiktok-page.js');
  await window.fetch('https://www.tiktok.com/api/recommend/item_list/?count=5');
  await new Promise(r => setTimeout(r, 10));
  listeners['df-query-tiktok']({detail: {requestId: 'r1', id: '42'}});
  assert.equal(dispatched.at(-1).detail.item.id, '42');
  assert.equal(adapter.itemsFromStruct(dispatched.at(-1).detail.item)[0].url, 'https://cdn.example/42.mp4');
  listeners['df-query-tiktok']({detail: {requestId: 'r2', id: 'nope'}});
  assert.equal(dispatched.at(-1).detail.item, null);
  delete global.window; delete global.document; delete global.CustomEvent;
});
