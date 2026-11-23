// Intercepts Instagram API responses and player manifests in the page context.
// Runs in MAIN world to extract complete progressive MP4 video+audio URLs and metadata.
(() => {
  if (window.__df_ig_installed) return;
  window.__df_ig_installed = true;

  const mediaByShortcode = new Map();
  const mediaByUrl = new Map();
  const orderedMediaList = [];

  function cleanUrl(u) {
    try {
      const p = new URL(u);
      return p.origin + p.pathname;
    } catch {
      return u || '';
    }
  }

  function stripByteRanges(value) {
    try {
      const u = new URL(value);
      let changed = false;
      for (const p of ['bytestart', 'byteend', '_nc_rid', 'sq']) {
        if (u.searchParams.has(p)) {
          u.searchParams.delete(p);
          changed = true;
        }
      }
      return changed ? u.href : value;
    } catch {
      return value || '';
    }
  }

  function unescapeXml(s) {
    return s ? s.replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').trim() : '';
  }

  function createRecordFromNode(node) {
    if (!node || typeof node !== 'object') return null;
    const shortcode = node.code || node.shortcode || '';
    const user = node.user?.username || node.owner?.username || '';
    const caption = node.caption?.text || (Array.isArray(node.edge_media_to_caption?.edges) ? node.edge_media_to_caption.edges[0]?.node?.text : '') || '';

    let progressiveUrls = [];
    if (Array.isArray(node.video_versions) && node.video_versions.length > 0) {
      const sorted = [...node.video_versions].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0));
      progressiveUrls = sorted.map(v => ({
        url: stripByteRanges(v.url),
        width: v.width,
        height: v.height,
        quality: v.height ? `${Math.min(v.width || v.height, v.height)}p` : 'HD'
      }));
    }

    let dashManifest = '';
    if (typeof node.video_dash_manifest === 'string') {
      dashManifest = node.video_dash_manifest;
    }

    let photos = [];
    if (Array.isArray(node.image_versions2?.candidates) && node.image_versions2.candidates.length > 0) {
      photos = node.image_versions2.candidates.map(c => ({
        url: stripByteRanges(c.url),
        width: c.width,
        height: c.height
      }));
    }

    let carouselItems = [];
    if (Array.isArray(node.carousel_media) && node.carousel_media.length > 0) {
      for (const item of node.carousel_media) {
        if (Array.isArray(item.video_versions) && item.video_versions.length > 0) {
          const best = [...item.video_versions].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0))[0];
          if (best?.url) {
            carouselItems.push({
              url: stripByteRanges(best.url),
              width: best.width,
              height: best.height,
              isVideo: true,
              quality: best.height ? `${Math.min(best.width || best.height, best.height)}p` : 'HD'
            });
            continue;
          }
        }
        if (Array.isArray(item.image_versions2?.candidates) && item.image_versions2.candidates.length > 0) {
          const best = [...item.image_versions2.candidates].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0))[0];
          if (best?.url) {
            carouselItems.push({
              url: stripByteRanges(best.url),
              width: best.width,
              height: best.height,
              isVideo: false,
              quality: best.width ? `${best.width}x${best.height}` : 'Photo'
            });
          }
        }
      }
    }

    const musicUrl = node.music_metadata?.music_info?.music_asset_info?.progressive_download_url ||
                     node.clips_metadata?.music_info?.music_asset_info?.progressive_download_url || '';

    if (progressiveUrls.length === 0 && !dashManifest && photos.length === 0 && carouselItems.length === 0) return null;

    return {
      shortcode,
      pk: String(node.pk || (typeof node.id === 'string' && /^\d+_\d+$/.test(node.id) ? node.id.split('_')[0] : '') || ''),
      user,
      caption: caption.replace(/\s+/g, ' ').slice(0, 100),
      progressiveUrls,
      dashManifest,
      photos,
      carouselItems,
      musicUrl: musicUrl ? stripByteRanges(musicUrl) : ''
    };
  }

  function extractFromReactFiber(el) {
    if (!el) return null;
    let target = el;
    while (target && target !== document.body && target !== document.documentElement) {
      const key = Object.keys(target).find(k => k.startsWith('__reactFiber$') || k.startsWith('__reactInternalInstance$'));
      if (key) {
        let curr = target[key];
        for (let i = 0; curr && i < 35; i++, curr = curr.return) {
          const props = curr.memoizedProps;
          if (!props || typeof props !== 'object') continue;
          const candidates = [
            props.post, props.item, props.media, props.clip, props.reel,
            props.feedItem, props.videoData, props.video, props
          ];
          for (const c of candidates) {
            if (c && typeof c === 'object') {
              const hasVersions = Array.isArray(c.video_versions) && c.video_versions.length > 0;
              const hasDash = typeof c.video_dash_manifest === 'string';
              const hasImages = Array.isArray(c.image_versions2?.candidates) && c.image_versions2.candidates.length > 0;
              const hasCarousel = Array.isArray(c.carousel_media) && c.carousel_media.length > 0;
              if (c.code || c.shortcode || hasVersions || hasDash || hasImages || hasCarousel) {
                return c;
              }
            }
          }
        }
      }
      target = target.parentElement;
    }
    return null;
  }

  function walk(node, depth = 0) {
    if (!node || depth > 25) return;
    if (typeof node !== 'object') return;

    if (Array.isArray(node)) {
      for (const item of node) walk(item, depth + 1);
      return;
    }

    const record = createRecordFromNode(node);
    if (record) {
      if (record.shortcode && !mediaByShortcode.has(record.shortcode)) {
        mediaByShortcode.set(record.shortcode, record);
        orderedMediaList.push(record);
        if (orderedMediaList.length > 250) orderedMediaList.shift();
      }
      for (const p of record.progressiveUrls) {
        if (p.url) mediaByUrl.set(cleanUrl(p.url), record);
      }
      for (const p of (record.photos || [])) {
        if (p.url) mediaByUrl.set(cleanUrl(p.url), record);
      }
      for (const c of (record.carouselItems || [])) {
        if (c.url) mediaByUrl.set(cleanUrl(c.url), record);
      }
    }

    for (const key of Object.keys(node)) {
      if (key !== 'video_versions' && key !== 'video_dash_manifest') {
        walk(node[key], depth + 1);
      }
    }
  }

  function processJson(json) {
    try {
      walk(json);
      if (mediaByShortcode.size > 250) {
        const oldestKey = mediaByShortcode.keys().next().value;
        mediaByShortcode.delete(oldestKey);
      }
      if (mediaByUrl.size > 500) {
        const oldestKey = mediaByUrl.keys().next().value;
        mediaByUrl.delete(oldestKey);
      }
    } catch {}
  }

  // Intercept window.fetch for Instagram API / GraphQL
  const originalFetch = window.fetch;
  window.fetch = function(...args) {
    const result = originalFetch.apply(this, args);
    try {
      const req = args[0];
      const url = typeof req === 'string' ? req : req?.url || '';
      if (url && (url.includes('/api/v1/') || url.includes('/graphql/') || url.includes('/clips/'))) {
        result.then(async response => {
          if (!response.ok) return;
          try {
            const clone = response.clone();
            clone.json().then(processJson).catch(() => {});
          } catch {}
        }).catch(() => {});
      }
    } catch {}
    return result;
  };

  // Intercept XMLHttpRequest for Instagram API / GraphQL
  const originalOpen = XMLHttpRequest.prototype.open;
  XMLHttpRequest.prototype.open = function(method, url, ...rest) {
    if (typeof url === 'string' && (url.includes('/api/v1/') || url.includes('/graphql/') || url.includes('/clips/'))) {
      this.addEventListener('load', function() {
        try {
          if (this.responseType === 'json') processJson(this.response);
          else if (!this.responseType || this.responseType === 'text') processJson(JSON.parse(this.responseText));
        } catch {}
      }, { once: true });
    }
    return originalOpen.apply(this, [method, url, ...rest]);
  };

  // Parse existing inline script tags
  function parseExistingScripts() {
    try {
      const scripts = document.querySelectorAll('script[type="application/json"]');
      for (const s of scripts) {
        const txt = s.textContent;
        if (txt && (txt.includes('video_versions') || txt.includes('video_dash_manifest') || txt.includes('image_versions2') || txt.includes('carousel_media') || txt.includes('music_metadata'))) {
          try { processJson(JSON.parse(txt)); } catch {}
        }
      }
    } catch {}
  }
  parseExistingScripts();
  document.addEventListener('DOMContentLoaded', parseExistingScripts, { once: true });

  // A photo post's music is not in the page JSON on a direct load (instagram.com, 2026-11-16):
  // the post info the page itself uses (same origin, the user's session) has it.
  const musicLookups = new Map();
  function addMusicFromPostInfo(record) {
    const photoOnly = record && !record.musicUrl && record.pk && !record.dashManifest &&
      !(record.progressiveUrls || []).length && !(record.carouselItems || []).some(i => i.isVideo);
    if (!photoOnly) return Promise.resolve(record);
    if (!musicLookups.has(record.pk)) {
      // { url } when Instagram answered (url '' = the post has no music), { failed } when it did
      // not: an account check (HTTP 400 checkpoint_required), another error or no answer in 6 s.
      // The menu then says the music could not be loaded instead of silently leaving it out (R-1).
      const lookup = Promise.race([
        originalFetch.call(window, `/api/v1/media/${record.pk}/info/`, {
          headers: { 'X-IG-App-ID': '936619743392459' },
          credentials: 'include'
        }).then(async r => {
          if (r && r.ok) return { json: await r.json() };
          let body = null;
          try { body = await r.json(); } catch {}
          const checkpoint = /checkpoint/i.test(String(body?.message || '')) || !!body?.checkpoint_url;
          return { failed: checkpoint ? 'checkpoint' : 'error' };
        }),
        new Promise(resolve => setTimeout(() => resolve({ failed: 'timeout' }), 6000))
      ]).then(res => {
        if (res.failed) return res;
        const item = Array.isArray(res.json?.items) ? res.json.items[0] : null;
        const url = item?.music_metadata?.music_info?.music_asset_info?.progressive_download_url ||
                    item?.clips_metadata?.music_info?.music_asset_info?.progressive_download_url || '';
        return { url: typeof url === 'string' && /^https:/i.test(url) ? url : '' };
      }).catch(() => ({ failed: 'error' }));
      musicLookups.set(record.pk, lookup);
    }
    return musicLookups.get(record.pk).then(res => {
      if (res.failed) {
        musicLookups.delete(record.pk); // reopening the menu asks again (e.g. after the account check)
        record.musicUnavailable = res.failed;
      } else {
        record.musicUnavailable = '';
        if (res.url) record.musicUrl = stripByteRanges(res.url);
      }
      return record;
    });
  }

  // Listen for query events from content script
  window.addEventListener('df-query-instagram-media', async event => {
    const requestId = event.detail?.requestId;
    const shortcode = event.detail?.shortcode;
    const url = event.detail?.url;
    let record = null;

    // 1. Try finding by active video element's React Fiber
    if (requestId) {
      try {
        const videoEl = document.querySelector(`[data-df-active="${requestId}"]`);
        if (videoEl) {
          const fiberNode = extractFromReactFiber(videoEl);
          if (fiberNode) {
            record = createRecordFromNode(fiberNode);
          }
        }
      } catch {}
    }

    // 2. Try finding by shortcode from DOM
    if (!record && shortcode && mediaByShortcode.has(shortcode)) {
      record = mediaByShortcode.get(shortcode);
    }

    // 3. Try finding by clean CDN URL
    if (!record && url && mediaByUrl.has(cleanUrl(url))) {
      record = mediaByUrl.get(cleanUrl(url));
    }

    // 4. Try finding by index among visible video elements in the DOM
    if (!record && requestId) {
      try {
        const videoEl = document.querySelector(`[data-df-active="${requestId}"]`);
        if (videoEl) {
          const allVideos = Array.from(document.querySelectorAll('video')).filter(v => {
            const r = v.getBoundingClientRect();
            return r.width > 80 && r.height > 60;
          });
          const idx = allVideos.indexOf(videoEl);
          if (idx >= 0 && idx < orderedMediaList.length) {
            record = orderedMediaList[idx];
          }
        }
      } catch {}
    }

    // 5. Fallback: if shortcode search in scripts
    if (!record && shortcode) {
      parseExistingScripts();
      if (mediaByShortcode.has(shortcode)) record = mediaByShortcode.get(shortcode);
    }

    try { record = await addMusicFromPostInfo(record); } catch {}

    window.dispatchEvent(new CustomEvent('df-response-instagram-media', {
      detail: { requestId, record }
    }));
  });
})();
