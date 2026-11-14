// P6-8: the Instagram adapter, driven through the function content.js calls
// (findInstagramMediaNodes), against a recorded and redacted payload.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const adapter = require('./siteAdapters/instagram.js');

const fixturePath = path.join(__dirname, 'fixtures/instagram.json');
const fixture = JSON.parse(fs.readFileSync(fixturePath, 'utf8'));

test('the Instagram fixture is redacted', () => {
  const raw = fs.readFileSync(fixturePath, 'utf8');
  assert.equal(/cookie|token|sessionid|csrf|password|secret|oh=|oe=|_nc_ohc|_nc_sid/i.test(raw), false);
});

test('progressive post: all video versions, best first', () => {
  const items = adapter.findInstagramMediaNodes(fixture, 'C0000000001');
  assert.equal(items.length, 2);
  assert.equal(items[0].quality, '1080p');
  assert.match(items[0].url, /redacted_1080\.mp4/);
  assert.equal(items[1].quality, '720p');
  assert.equal(items[0].audioState, 'Video + audio');
});

test('DASH post: sends raw video_dash_manifest without regex parsing', () => {
  const [item, ...rest] = adapter.findInstagramMediaNodes(fixture, 'C0000000002');
  assert.equal(rest.length, 0);
  assert.equal(item.format, 'MP4');
  assert.equal(item.outputFormat, 'mp4');
  assert.equal(item.dashManifest, fixture.data.items[1].video_dash_manifest);
  assert.equal(item.audioState, 'Video + audio');
});

test('another post on the page is never returned for this shortcode', () => {
  assert.deepEqual(adapter.findInstagramMediaNodes(fixture, 'C9999999999'), []);
  assert.deepEqual(adapter.findInstagramMediaNodes(fixture, ''), []);
});

test('the adapter is behind its feature flag', () => {
  assert.equal(typeof adapter.enabled, 'boolean');
  const content = fs.readFileSync(path.join(__dirname, 'content.js'), 'utf8');
  assert.match(content, /instagramAdapter\?\.enabled/);
});

test('instagramId parses post, reel, and tv shortcodes', () => {
  assert.equal(adapter.instagramId('https://www.instagram.com/reel/C123456789/'), 'C123456789');
  assert.equal(adapter.instagramId('https://www.instagram.com/p/B987654321/'), 'B987654321');
  assert.equal(adapter.instagramId('https://www.instagram.com/tv/A111222333/'), 'A111222333');
  assert.equal(adapter.instagramId('https://www.instagram.com/explore/'), '');
});

test('itemsFromRecord deduplicates by quality and formats output cleanly', () => {
  const record = {
    shortcode: 'C123456789',
    user: 'photography_hub',
    caption: 'Sunset over the cliffs #nature',
    progressiveUrls: [
      { url: 'https://cdn.example/v1080.mp4?bytestart=0&byteend=5000', width: 1080, height: 1920, quality: '1080p' },
      { url: 'https://cdn.example/v720.mp4?bytestart=0&byteend=2000', width: 720, height: 1280, quality: '720p' },
      { url: 'https://cdn.example/v720_dup.mp4', width: 720, height: 1280, quality: '720p' } // duplicate quality
    ]
  };

  const items = adapter.itemsFromRecord(record);
  assert.equal(items.length, 2);
  assert.equal(items[0].quality, '1080p');
  assert.equal(items[1].quality, '720p');
  assert.equal(items[0].format, 'MP4');
  assert.equal(items[0].outputFormat, 'mp4');
  assert.equal(items[0].audioState, 'Video + audio');
  assert.match(items[0].title, /^@photography_hub: Sunset over the cliffs/);
  assert.match(items[0].filename, /^photography_hub - Sunset over the cliffs/);
  assert.doesNotMatch(items[0].url, /bytestart|byteend/);
});
