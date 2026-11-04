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

    let dashVideo = '';
    let dashAudio = '';
    if (typeof node.video_dash_manifest === 'string') {
      const vMatch = node.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']video["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
      const aMatch = node.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']audio["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
      dashVideo = stripByteRanges(unescapeXml(vMatch?.[1]));
      dashAudio = stripByteRanges(unescapeXml(aMatch?.[1]));
    }

    if (progressiveUrls.length === 0 && !dashVideo) return null;

    return {
      shortcode,
      user,
      caption: caption.replace(/\s+/g, ' ').slice(0, 100),
      progressiveUrls,
      dashVideo,
      dashAudio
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
              if (c.code || c.shortcode || hasVersions || hasDash) {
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
      if (record.dashVideo) mediaByUrl.set(cleanUrl(record.dashVideo), record);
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
        if (txt && (txt.includes('video_versions') || txt.includes('video_dash_manifest'))) {
          try { processJson(JSON.parse(txt)); } catch {}
        }
      }
    } catch {}
  }
  parseExistingScripts();
  document.addEventListener('DOMContentLoaded', parseExistingScripts, { once: true });

  // Listen for query events from content script
  window.addEventListener('df-query-instagram-media', event => {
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

    window.dispatchEvent(new CustomEvent('df-response-instagram-media', {
      detail: { requestId, record }
    }));
  });
})();
