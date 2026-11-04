// Intercepts Instagram API responses and player manifests in the page context.
// Runs in MAIN world to extract complete progressive MP4 video+audio URLs and metadata.
(() => {
  if (window.__df_ig_installed) return;
  window.__df_ig_installed = true;

  const mediaByShortcode = new Map();
  const mediaByUrl = new Map();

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

  function walk(node, depth = 0) {
    if (!node || depth > 25) return;
    if (typeof node !== 'object') return;

    if (Array.isArray(node)) {
      for (const item of node) walk(item, depth + 1);
      return;
    }

    const shortcode = node.code || node.shortcode;
    const user = node.user?.username || node.owner?.username || '';
    const caption = node.caption?.text || (Array.isArray(node.edge_media_to_caption?.edges) ? node.edge_media_to_caption.edges[0]?.node?.text : '') || '';

    // Progressive video_versions contain direct full-length MP4 with both video and audio included
    if (Array.isArray(node.video_versions) && node.video_versions.length > 0) {
      const sorted = [...node.video_versions].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0));
      const progressiveUrls = sorted.map(v => ({
        url: stripByteRanges(v.url),
        width: v.width,
        height: v.height,
        quality: v.height ? `${Math.min(v.width || v.height, v.height)}p` : 'HD'
      }));

      let dashVideo = '';
      let dashAudio = '';
      if (typeof node.video_dash_manifest === 'string') {
        const vMatch = node.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']video["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
        const aMatch = node.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']audio["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
        dashVideo = stripByteRanges(unescapeXml(vMatch?.[1]));
        dashAudio = stripByteRanges(unescapeXml(aMatch?.[1]));
      }

      const record = {
        shortcode,
        user,
        caption: caption.replace(/\s+/g, ' ').slice(0, 100),
        progressiveUrls,
        dashVideo,
        dashAudio
      };

      if (shortcode) mediaByShortcode.set(shortcode, record);
      for (const p of progressiveUrls) {
        if (p.url) mediaByUrl.set(cleanUrl(p.url), record);
      }
      if (dashVideo) mediaByUrl.set(cleanUrl(dashVideo), record);
    } else if (typeof node.video_dash_manifest === 'string' && shortcode) {
      const vMatch = node.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']video["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
      const aMatch = node.video_dash_manifest.match(/<AdaptationSet[^>]*contentType=["']audio["'][^>]*>[\s\S]*?<BaseURL[^>]*>(.*?)<\/BaseURL>/i);
      const dashVideo = stripByteRanges(unescapeXml(vMatch?.[1]));
      const dashAudio = stripByteRanges(unescapeXml(aMatch?.[1]));

      const record = {
        shortcode,
        user,
        caption: caption.replace(/\s+/g, ' ').slice(0, 100),
        progressiveUrls: [],
        dashVideo,
        dashAudio
      };
      mediaByShortcode.set(shortcode, record);
      if (dashVideo) mediaByUrl.set(cleanUrl(dashVideo), record);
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
      if (mediaByShortcode.size > 200) {
        const oldestKey = mediaByShortcode.keys().next().value;
        mediaByShortcode.delete(oldestKey);
      }
      if (mediaByUrl.size > 400) {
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
    const shortcode = event.detail?.shortcode;
    const url = event.detail?.url;
    let record = null;
    if (shortcode && mediaByShortcode.has(shortcode)) {
      record = mediaByShortcode.get(shortcode);
    } else if (url && mediaByUrl.has(cleanUrl(url))) {
      record = mediaByUrl.get(cleanUrl(url));
    } else if (shortcode) {
      parseExistingScripts();
      if (mediaByShortcode.has(shortcode)) record = mediaByShortcode.get(shortcode);
    }

    window.dispatchEvent(new CustomEvent('df-response-instagram-media', {
      detail: { requestId: event.detail?.requestId, record }
    }));
  });
})();
