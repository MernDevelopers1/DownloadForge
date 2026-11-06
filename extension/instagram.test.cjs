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

test('DASH post: video and audio tracks with XML entities decoded', () => {
  const [item, ...rest] = adapter.findInstagramMediaNodes(fixture, 'C0000000002');
  assert.equal(rest.length, 0);
  assert.equal(item.url, 'https://instagram.example.fbcdn.net/v/redacted_dash_video.mp4?a=1&b=2');
  assert.equal(item.audioUrl, 'https://instagram.example.fbcdn.net/v/redacted_dash_audio.mp4?a=1');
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
