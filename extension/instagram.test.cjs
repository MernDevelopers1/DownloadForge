// P6-8: Instagram site adapter tests using redacted fixture
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const adapter = require('./siteAdapters/instagram.js');

test('Instagram adapter correctly parses recorded redacted fixture', () => {
  const fixturePath = path.join(__dirname, 'fixtures/instagram.json');
  const fixture = JSON.parse(fs.readFileSync(fixturePath, 'utf8'));

  // Ensure no sensitive tokens, cookies, or signed URLs exist in fixture
  const rawText = fs.readFileSync(fixturePath, 'utf8');
  assert.equal(/cookie|token|auth|password|secret/i.test(rawText), false);

  const parsed = adapter.parseInstagramFixture(fixture);
  assert.ok(parsed);
  assert.equal(parsed.isInstagram, true);
  assert.equal(parsed.shortcode, 'C1234567890');
  assert.equal(parsed.username, 'example_creator');
  assert.match(parsed.title, /example_creator: Exploring nature/);
  assert.ok(parsed.directItems.length >= 2);
  assert.equal(parsed.directItems[0].quality, '1080p');
  assert.equal(parsed.directItems[0].format, 'MP4');
  assert.equal(parsed.directItems[0].audioState, 'Video + audio');
});

test('Instagram adapter findInstagramMediaNodes walks nested objects and respects shortcode', () => {
  const root = {
    data: {
      items: [
        {
          code: 'WRONG_CODE',
          video_versions: [{ width: 640, height: 640, url: 'https://cdn.test/wrong.mp4' }]
        },
        {
          code: 'TARGET_CODE',
          video_versions: [
            { width: 720, height: 1280, url: 'https://cdn.test/target_720.mp4' },
            { width: 1080, height: 1920, url: 'https://cdn.test/target_1080.mp4' }
          ]
        }
      ]
    }
  };

  const results = adapter.findInstagramMediaNodes(root, 'TARGET_CODE');
  assert.equal(results.length, 2);
  assert.equal(results[0].quality, '1080p');
  assert.equal(results[0].url, 'https://cdn.test/target_1080.mp4');
});
