// Facebook adapter: extracts real Facebook video metadata and streams (one row per quality).
// No hover previews, no duplicate chunks.
const test = require('node:test');
const assert = require('node:assert/strict');
const adapter = require('./siteAdapters/facebook.js');

const record = {
  id: '10158912345678901',
  author: 'Alice Cooper',
  caption: 'Live performance in Detroit! #rock',
  hdUrl: 'https://video.xx.fbcdn.net/v/t39.2544-2/1000_hd.mp4?bytestart=0&byteend=5000&_nc_rid=123',
  sdUrl: 'https://video.xx.fbcdn.net/v/t39.2544-2/1000_sd.mp4?bytestart=0&byteend=2000&_nc_rid=123',
  formats: [
    { height: 1080, url: 'https://video.xx.fbcdn.net/v/t39.2544-2/1080.mp4?bytestart=0' },
    { height: 720, url: 'https://video.xx.fbcdn.net/v/t39.2544-2/720.mp4' },
    { height: 480, url: 'https://video.xx.fbcdn.net/v/t39.2544-2/480.mp4' },
    { height: 720, url: 'https://video.xx.fbcdn.net/v/t39.2544-2/720.mp4' }, // Duplicate quality and url
  ]
};

test('facebookId parses Facebook watch, video, and reel URLs', () => {
  assert.equal(adapter.facebookId('https://www.facebook.com/watch/?v=10158912345678901'), '10158912345678901');
  assert.equal(adapter.facebookId('https://www.facebook.com/user/videos/10158912345678901/'), '10158912345678901');
  assert.equal(adapter.facebookId('https://www.facebook.com/reel/10158912345678901'), '10158912345678901');
  assert.equal(adapter.facebookId('https://fb.watch/10158912345678901/'), '10158912345678901');
  assert.equal(adapter.facebookId('https://www.facebook.com/home.php'), '');
});

test('itemsFromRecord deduplicates by quality and strips byte-range streaming parameters', () => {
  const items = adapter.itemsFromRecord(record);
  // Qualities should be ordered descending: 1080p, HD, 720p, SD, 480p (or HD deduplicated if 1080p)
  const qualities = items.map(i => i.quality);
  assert.ok(qualities.includes('HD') || qualities.includes('1080p'));
  assert.ok(qualities.includes('720p'));
  assert.ok(qualities.includes('SD') || qualities.includes('480p'));

  // Ensure no duplicate quality in the result list
  const seen = new Set();
  for (const q of qualities) {
    assert.equal(seen.has(q), false, `duplicate quality ${q}`);
    seen.add(q);
  }

  // Ensure byte-range query parameters are stripped
  for (const item of items) {
    assert.match(item.url, /^https:\/\/video\.xx\.fbcdn\.net\//);
    assert.doesNotMatch(item.url, /bytestart|byteend|_nc_rid/);
    assert.equal(item.format, 'MP4');
    assert.equal(item.outputFormat, 'mp4');
    assert.equal(item.audioState, 'Video + audio');
    assert.match(item.title, /^Alice Cooper: Live performance/);
    assert.match(item.filename, /^Alice Cooper - Live performance/);
  }
});

test('dashManifest fallback when no progressive URLs are present', () => {
  const dashRecord = {
    id: '99999',
    author: 'Bob',
    caption: 'Demo clip',
    dashManifest: '<MPD>...</MPD>'
  };
  const items = adapter.itemsFromRecord(dashRecord);
  assert.equal(items.length, 1);
  assert.equal(items[0].quality, 'HD');
  assert.equal(items[0].dashManifest, '<MPD>...</MPD>');
});

test('idFromPlayer finds video ID from container links or attributes', () => {
  const video = {
    getAttribute: (attr) => attr === 'data-video-id' ? '123456789' : null,
    parentElement: null
  };
  assert.equal(adapter.idFromPlayer(video), '123456789');

  const videoInPost = {
    getAttribute: () => null,
    parentElement: {
      getAttribute: () => null,
      querySelectorAll: (sel) => sel.includes('a[href*="/reel/"]') ? [{ href: 'https://www.facebook.com/reel/9876543210' }] : [],
      parentElement: null
    }
  };
  assert.equal(adapter.idFromPlayer(videoInPost), '9876543210');
});

test('facebook-page helper intercepts fetch and responds to queries', async () => {
  const listeners = {};
  const dispatched = [];
  const fakeGraphqlBody = {
    data: {
      video: {
        id: '555555555',
        playable_url_quality_hd: 'https://video.xx.fbcdn.net/555_hd.mp4',
        playable_url: 'https://video.xx.fbcdn.net/555_sd.mp4',
        owner: { name: 'Tech Insider' },
        message: { text: 'New tech gadget' }
      }
    }
  };
  global.window = {
    fetch: async () => ({
      ok: true,
      clone: () => ({ json: async () => fakeGraphqlBody, text: async () => JSON.stringify(fakeGraphqlBody) })
    }),
    addEventListener: (n, f) => { listeners[n] = f; },
    dispatchEvent: e => dispatched.push(e),
  };
  global.document = { querySelectorAll: () => [], addEventListener: () => {} };
  global.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };

  delete require.cache[require.resolve('./facebook-page.js')];
  require('./facebook-page.js');

  await window.fetch('https://www.facebook.com/api/graphql/');
  await new Promise(r => setTimeout(r, 10));

  listeners['df-query-facebook']({ detail: { requestId: 'req_fb', id: '555555555' } });
  assert.ok(dispatched.length > 0);
  const resp = dispatched.at(-1);
  assert.equal(resp.detail.requestId, 'req_fb');
  assert.equal(resp.detail.record.id, '555555555');
  assert.equal(resp.detail.record.hdUrl, 'https://video.xx.fbcdn.net/555_hd.mp4');

  const items = adapter.itemsFromRecord(resp.detail.record);
  assert.equal(items.length, 2);
  assert.equal(items[0].quality, 'HD');
  assert.equal(items[1].quality, 'SD');
  assert.equal(items[0].title, 'Tech Insider: New tech gadget');

  delete global.window;
  delete global.document;
  delete global.CustomEvent;
});


// Phase 12 review: facebook.com (2026-11) no longer sends playable_url / browser_native_*_url.
// The video is in `videoDeliveryResponseResult` with `progressive_urls` (SD/HD, video + audio)
// and an inline `dash_manifests[].manifest_xml`. Shape copied from the live NASA watch page.
test('facebook-page helper reads the videoDeliveryResponseResult shape from the page JSON', () => {
  const listeners = {};
  const dispatched = [];
  const pageJson = {
    require: [['ScheduledServerJS', 'handle', null, [{ __bbox: { result: { data: { video: { story: {
      attachments: [{ media: {
        __typename: 'Video',
        id: '985176134108927',
        videoDeliveryResponseFragment: { videoDeliveryResponseResult: {
          id: '985176134108927',
          progressive_urls: [
            { progressive_url: 'https://scontent.xx.fbcdn.net/o1/v/t2/f2/m412/sd.mp4?_nc_rid=9&efg=1', failure_reason: null, metadata: { quality: 'SD' } },
            { progressive_url: 'https://scontent.xx.fbcdn.net/o1/v/t2/f2/m366/hd.mp4?efg=2', failure_reason: null, metadata: { quality: 'HD' } }
          ],
          dash_manifests: [{ manifest_xml: '<MPD><Period><AdaptationSet><Representation bandwidth="1"/></AdaptationSet></Period></MPD>', failure_reason: null }],
          dash_manifest_urls: [{ manifest_url: 'https://www.facebook.com/dash_mpd_debug.mpd?v=985176134108927', failure_reason: null }],
          hls_playlist_urls: []
        } }
      } }]
    } } } } } }]]]
  };
  const script = { textContent: JSON.stringify(pageJson) };
  global.window = {
    addEventListener: (n, f) => { listeners[n] = f; },
    dispatchEvent: e => dispatched.push(e),
  };
  global.document = { querySelectorAll: () => [script], querySelector: () => null, addEventListener: () => {} };
  global.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };

  delete require.cache[require.resolve('./facebook-page.js')];
  require('./facebook-page.js');

  listeners['df-query-facebook']({ detail: { requestId: 'req_new', id: '985176134108927' } });
  const record = dispatched.at(-1).detail.record;
  assert.ok(record, 'the new shape must give a record');
  assert.equal(record.id, '985176134108927');
  assert.equal(record.hdUrl, 'https://scontent.xx.fbcdn.net/o1/v/t2/f2/m366/hd.mp4?efg=2');
  assert.equal(record.sdUrl, 'https://scontent.xx.fbcdn.net/o1/v/t2/f2/m412/sd.mp4?efg=1');
  assert.match(record.dashManifest, /^<MPD>/);

  const items = adapter.itemsFromRecord(record);
  assert.deepEqual(items.map(i => i.quality), ['HD', 'SD']);
  assert.equal(items[0].audioState, 'Video + audio');

  delete global.window;
  delete global.document;
  delete global.CustomEvent;
});

test('Facebook DASH manifest with inline Representations yields explicit resolutions and titles', () => {
  const dashXml = `<MPD>
    <Period>
      <AdaptationSet mimeType="video/mp4">
        <Representation id="1080" bandwidth="4500000" width="1920" height="1080" FBQualityLabel="1080p"/>
        <Representation id="720" bandwidth="2200000" width="1280" height="720" FBQualityLabel="720p"/>
        <Representation id="540" bandwidth="1200000" width="960" height="540" FBQualityLabel="540p"/>
      </AdaptationSet>
      <AdaptationSet mimeType="audio/mp4">
        <Representation id="audio" bandwidth="128000" FBQualityLabel="128k"/>
      </AdaptationSet>
    </Period>
  </MPD>`;

  const dashRecord = {
    id: '7788990011',
    author: 'NASA',
    caption: 'Artemis mission launch live coverage',
    hdUrl: 'https://video.xx.fbcdn.net/hd.mp4',
    dashManifest: dashXml
  };

  const items = adapter.itemsFromRecord(dashRecord);
  const qualities = items.map(i => i.quality);
  // Qualities should include 1080p, HD (from progressive), 720p, 540p
  assert.ok(qualities.includes('1080p'), 'includes 1080p DASH');
  assert.ok(qualities.includes('HD'), 'includes HD progressive');
  assert.ok(qualities.includes('720p'), 'includes 720p DASH');
  assert.ok(qualities.includes('540p'), 'includes 540p DASH');

  // Verify DASH items have dashManifest attached
  const item1080 = items.find(i => i.quality === '1080p');
  assert.ok(item1080.dashManifest, '1080p choice has dashManifest');
  assert.equal(item1080.title, 'NASA: Artemis mission launch live coverage');
  assert.match(item1080.filename, /^NASA - Artemis mission launch live coverage/);

  // Author-only title fallback
  const authorOnlyRecord = {
    id: '12345',
    author: 'SpaceX',
    dashManifest: dashXml
  };
  const authorItems = adapter.itemsFromRecord(authorOnlyRecord);
  assert.equal(authorItems[0].title, "SpaceX's video");
});

test('vertical Facebook video labels quality by short side (1080p for 1080x1920) (O-2)', () => {
  const verticalDashXml = `<MPD>
    <Period>
      <AdaptationSet mimeType="video/mp4">
        <Representation id="v1080" bandwidth="4500000" width="1080" height="1920"/>
        <Representation id="v720" bandwidth="2200000" width="720" height="1280"/>
      </AdaptationSet>
      <AdaptationSet mimeType="audio/mp4">
        <Representation id="audio" bandwidth="128000"/>
      </AdaptationSet>
    </Period>
  </MPD>`;

  const verticalRecord = {
    id: '1122334455',
    author: 'Creator',
    caption: 'Reel vertical video',
    dashManifest: verticalDashXml,
    formats: [
      { width: 1080, height: 1920, url: 'https://video.xx.fbcdn.net/reel_1080.mp4' }
    ]
  };

  const items = adapter.itemsFromRecord(verticalRecord);
  const qualities = items.map(i => i.quality);
  assert.ok(qualities.includes('1080p'), 'vertical video must be labeled 1080p by short side');
  assert.ok(!qualities.includes('1920p'), 'vertical video must NOT be labeled 1920p by long side');
});

test('Facebook feed & profile pages extract height rows via nested videoDeliveryResponseResult (O-2)', async () => {
  const listeners = {};
  const dispatched = [];
  // Feed/profile shape: outer story has id and basic SD url, child attachment has videoDeliveryResponseResult with DASH manifest
  const feedJson = {
    data: {
      node: {
        id: '9988776655',
        owner: { name: 'Science Channel' },
        message: { text: 'Deep ocean exploration' },
        playable_url: 'https://video.xx.fbcdn.net/feed_sd.mp4',
        attachments: [
          {
            media: {
              id: '9988776655',
              videoDeliveryResponseResult: {
                dash_manifests: [
                  {
                    manifest_xml: `<MPD>
                      <Period>
                        <AdaptationSet mimeType="video/mp4">
                          <Representation id="1080" bandwidth="4000000" width="1920" height="1080"/>
                          <Representation id="720" bandwidth="2000000" width="1280" height="720"/>
                        </AdaptationSet>
                      </Period>
                    </MPD>`,
                    failure_reason: null
                  }
                ],
                progressive_urls: [
                  { progressive_url: 'https://video.xx.fbcdn.net/feed_hd.mp4', metadata: { quality: 'HD' } }
                ]
              }
            }
          }
        ]
      }
    }
  };

  global.window = {
    fetch: async () => ({
      ok: true,
      clone: () => ({ json: async () => feedJson, text: async () => JSON.stringify(feedJson) })
    }),
    addEventListener: (n, f) => { listeners[n] = f; },
    dispatchEvent: e => dispatched.push(e),
  };
  global.document = { querySelectorAll: () => [], querySelector: () => null, addEventListener: () => {} };
  global.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };

  delete require.cache[require.resolve('./facebook-page.js')];
  require('./facebook-page.js');

  await window.fetch('https://www.facebook.com/api/graphql/');
  await new Promise(r => setTimeout(r, 10));

  listeners['df-query-facebook']({ detail: { requestId: 'req_feed', id: '9988776655' } });
  const record = dispatched.at(-1)?.detail?.record;
  assert.ok(record, 'record must be found for feed post');
  assert.equal(record.id, '9988776655');
  assert.ok(record.dashManifest, 'feed record must have dashManifest merged from nested videoDeliveryResponseResult');

  const items = adapter.itemsFromRecord(record);
  const qualities = items.map(i => i.quality);
  assert.ok(qualities.includes('1080p'), 'feed menu must include 1080p height row');
  assert.ok(qualities.includes('720p'), 'feed menu must include 720p height row');
  assert.ok(qualities.includes('HD'), 'feed menu must include HD');
  assert.ok(qualities.includes('SD'), 'feed menu must include SD');

  delete global.window;
  delete global.document;
  delete global.CustomEvent;
});

test('Facebook watch page extracts real title from DOM/meta when JSON lacks author/caption (O-2)', async () => {
  const listeners = {};
  const dispatched = [];
  const watchJson = {
    data: {
      video: {
        id: '4455667788',
        playable_url: 'https://video.xx.fbcdn.net/watch_sd.mp4'
      }
    }
  };

  global.window = {
    fetch: async () => ({
      ok: true,
      clone: () => ({ json: async () => watchJson, text: async () => JSON.stringify(watchJson) })
    }),
    addEventListener: (n, f) => { listeners[n] = f; },
    dispatchEvent: e => dispatched.push(e),
  };
  global.document = {
    querySelectorAll: () => [],
    querySelector: sel => {
      if (sel.includes('meta[property="og:title"]')) {
        return { content: 'NASA - Artemis SLS Test Flight' };
      }
      return null;
    },
    title: 'NASA - Artemis SLS Test Flight | Facebook',
    addEventListener: () => {}
  };
  global.CustomEvent = class { constructor(type, init) { this.type = type; this.detail = init.detail; } };

  delete require.cache[require.resolve('./facebook-page.js')];
  require('./facebook-page.js');

  await window.fetch('https://www.facebook.com/api/graphql/');
  await new Promise(r => setTimeout(r, 10));

  listeners['df-query-facebook']({ detail: { requestId: 'req_watch', id: '4455667788' } });
  const record = dispatched.at(-1)?.detail?.record;
  assert.ok(record, 'watch record must be found');
  assert.equal(record.author, 'NASA');
  assert.equal(record.caption, 'Artemis SLS Test Flight');

  const items = adapter.itemsFromRecord(record);
  assert.equal(items[0].title, 'NASA: Artemis SLS Test Flight');
  assert.notEqual(items[0].title, 'Facebook video');

  delete global.window;
  delete global.document;
  delete global.CustomEvent;
});

