// Facebook Page Helper (MAIN world)
// Intercepts GraphQL / Relay responses and extracts clean video metadata and streams
// (one row per quality, no duplicate chunks, no hover previews).
(() => {
  if (window.__df_fb_installed) return;
  window.__df_fb_installed = true;

  const mediaById = new Map();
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

  function extractFacebookDomMeta() {
    let author = '';
    let caption = '';
    try {
      const ogTitle = document.querySelector('meta[property="og:title"]')?.content || '';
      const ogDesc = document.querySelector('meta[property="og:description"]')?.content ||
                     document.querySelector('meta[name="description"]')?.content || '';
      if (ogTitle) {
        const dashIdx = ogTitle.indexOf(' - ');
        if (dashIdx > 0) {
          author = ogTitle.slice(0, dashIdx).trim();
          caption = ogTitle.slice(dashIdx + 3).trim();
        } else {
          author = ogTitle.trim();
        }
      }
      if (ogDesc && !caption) {
        caption = ogDesc.trim();
      }
      if (!author || !caption) {
        let docTitle = document.title || '';
        docTitle = docTitle.replace(/\s*[\u2014|]\s*Facebook$/i, '').trim();
        if (docTitle) {
          const dashIdx = docTitle.indexOf(' - ');
          if (dashIdx > 0) {
            if (!author) author = docTitle.slice(0, dashIdx).trim();
            if (!caption) caption = docTitle.slice(dashIdx + 3).trim();
          } else if (!caption) {
            caption = docTitle;
          }
        }
      }
      if (!author) {
        const authorEl = document.querySelector('a[role="link"][href^="/"] strong, [role="main"] h2 a, [role="main"] h1');
        if (authorEl && authorEl.textContent) author = authorEl.textContent.trim();
      }
      if (!caption) {
        const captionEl = document.querySelector('[role="main"] div[dir="auto"], [data-ad-preview="message"]');
        if (captionEl && captionEl.textContent) caption = captionEl.textContent.trim().slice(0, 100);
      }
    } catch {}
    return { author, caption };
  }

  function createRecordFromNode(node, contextAuthor = '', contextCaption = '', contextId = '') {
    if (!node || typeof node !== 'object') return null;
    const id = String(node.id || node.video_id || node.videoId || contextId || '');
    const vdr = node.videoDeliveryResponseResult || node.videoDeliveryResponseFragment?.videoDeliveryResponseResult || node.playback_video;
    // facebook.com since 2026: `videoDeliveryResponseResult` has `progressive_urls`
    // ([{progressive_url, metadata: {quality: 'HD' | 'SD'}}]) and inline `dash_manifests`.
    const progressive = quality => {
      const list = Array.isArray(node.progressive_urls)
        ? node.progressive_urls
        : (vdr && Array.isArray(vdr.progressive_urls))
          ? vdr.progressive_urls
          : null;
      if (!list) return '';
      const p = list.find(e => e && !e.failure_reason && e.metadata?.quality === quality);
      return typeof p?.progressive_url === 'string' ? p.progressive_url : '';
    };
    const manifests = Array.isArray(node.dash_manifests)
      ? node.dash_manifests
      : (vdr && Array.isArray(vdr.dash_manifests))
        ? vdr.dash_manifests
        : null;
    const inlineDash = manifests
      ? manifests.find(d => d && !d.failure_reason && typeof d.manifest_xml === 'string')?.manifest_xml || ''
      : '';
    const hdUrl = node.playable_url_quality_hd || node.browser_native_hd_url || node.hd_src || node.hdUrl || progressive('HD');
    const sdUrl = node.playable_url || node.browser_native_sd_url || node.sd_src || node.sdUrl || progressive('SD');
    const dashManifest = node.dash_manifest || node.dashManifest || inlineDash;

    if (!hdUrl && !sdUrl && !dashManifest && !Array.isArray(node.formats) && !Array.isArray(node.video_versions)) {
      return null;
    }

    const author = node.owner?.name || node.author?.name || node.actors?.[0]?.name || node.user?.name || node.actor?.name || contextAuthor || '';
    const caption = node.message?.text || node.story?.text || node.caption || node.title || node.savable_description?.text || contextCaption || '';

    return {
      id,
      author,
      caption: String(caption).slice(0, 100),
      hdUrl: stripByteRanges(hdUrl),
      sdUrl: stripByteRanges(sdUrl),
      dashManifest,
      formats: Array.isArray(node.formats) ? node.formats : undefined
    };
  }

  function walk(node, depth = 0, currentAuthor = '', currentCaption = '', currentId = '') {
    if (!node || depth > 25) return;
    if (typeof node !== 'object') return;

    const explicitId = (node.id && /^\d+$/.test(String(node.id))) ? String(node.id) : (node.video_id ? String(node.video_id) : (node.videoId ? String(node.videoId) : ''));
    const id = explicitId || currentId;

    const author = node.owner?.name || node.author?.name || node.actors?.[0]?.name || node.user?.name || node.actor?.name || currentAuthor;
    const caption = node.message?.text || node.story?.text || node.caption || node.title || node.savable_description?.text || currentCaption;

    if (Array.isArray(node)) {
      for (const item of node) walk(item, depth + 1, author, caption, id);
      return;
    }

    const record = createRecordFromNode(node, author, caption, id);
    if (record) {
      if (record.id) {
        if (!mediaById.has(record.id)) {
          mediaById.set(record.id, record);
          orderedMediaList.push(record);
          if (orderedMediaList.length > 250) orderedMediaList.shift();
        } else {
          const existing = mediaById.get(record.id);
          if (!existing.dashManifest && record.dashManifest) existing.dashManifest = record.dashManifest;
          if (!existing.hdUrl && record.hdUrl) existing.hdUrl = record.hdUrl;
          if (!existing.sdUrl && record.sdUrl) existing.sdUrl = record.sdUrl;
          if (!existing.formats && record.formats) existing.formats = record.formats;
          if (!existing.author && record.author) existing.author = record.author;
          if (!existing.caption && record.caption) existing.caption = record.caption;
        }
      }
      const canonicalRecord = record.id ? mediaById.get(record.id) : record;
      if (record.hdUrl) mediaByUrl.set(cleanUrl(record.hdUrl), canonicalRecord);
      if (record.sdUrl) mediaByUrl.set(cleanUrl(record.sdUrl), canonicalRecord);
    }

    for (const key of Object.keys(node)) {
      if (key !== 'formats' && key !== 'video_versions') {
        walk(node[key], depth + 1, author, caption, id);
      }
    }
  }

  function processJson(json) {
    try {
      walk(json);
      if (mediaById.size > 250) {
        const oldestKey = mediaById.keys().next().value;
        mediaById.delete(oldestKey);
      }
      if (mediaByUrl.size > 500) {
        const oldestKey = mediaByUrl.keys().next().value;
        mediaByUrl.delete(oldestKey);
      }
    } catch {}
  }

  const isFacebookApi = url => {
    const s = String(url || '');
    return s.includes('/api/graphql/') || s.includes('/graphql') || s.includes('graph.facebook.com');
  };

  const origFetch = window.fetch;
  if (typeof origFetch === 'function') {
    window.fetch = function (...args) {
      const p = origFetch.apply(this, args);
      try {
        const url = typeof args[0] === 'string' ? args[0] : args[0]?.url;
        if (isFacebookApi(url)) {
          p.then(r => {
            if (!r.ok) return;
            r.clone().json().then(processJson).catch(() => {});
          }).catch(() => {});
        }
      } catch {}
      return p;
    };
  }

  const XHR = window.XMLHttpRequest;
  if (XHR) {
    const open = XHR.prototype.open;
    XHR.prototype.open = function (method, url, ...rest) {
      if (isFacebookApi(url)) {
        this.addEventListener('load', () => {
          try {
            const body = this.responseType === 'json' ? this.response : (this.responseType === '' || this.responseType === 'text') ? JSON.parse(this.responseText) : null;
            if (body) processJson(body);
          } catch {}
        });
      }
      return open.call(this, method, url, ...rest);
    };
  }

  function parseScripts() {
    try {
      const scripts = document.querySelectorAll('script[type="application/json"]');
      for (const s of scripts) {
        const txt = s.textContent;
        if (txt && (txt.includes('playable_url') || txt.includes('progressive_url') || txt.includes('dash_manifest') || txt.includes('browser_native_hd_url'))) {
          try { processJson(JSON.parse(txt)); } catch {}
        }
      }
    } catch {}
  }
  parseScripts();
  document.addEventListener('DOMContentLoaded', parseScripts, { once: true });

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
          const candidates = [props.videoData, props.video, props.item, props.feedItem, props.media, props];
          for (const c of candidates) {
            if (c && typeof c === 'object') {
              const rec = createRecordFromNode(c);
              if (rec) return rec;
            }
          }
        }
      }
      target = target.parentElement;
    }
    return null;
  }

  window.addEventListener('df-query-facebook', event => {
    const requestId = event.detail?.requestId;
    const id = String(event.detail?.id || '');
    const url = event.detail?.url;
    let record = null;

    if (id && mediaById.has(id)) {
      record = mediaById.get(id);
    }
    if (!record && url && mediaByUrl.has(cleanUrl(url))) {
      record = mediaByUrl.get(cleanUrl(url));
    }
    if (!record && requestId) {
      try {
        const videoEl = document.querySelector(`[data-df-active="${requestId}"]`);
        if (videoEl) {
          record = extractFromReactFiber(videoEl);
        }
      } catch {}
    }
    if (!record) {
      parseScripts();
      if (id && mediaById.has(id)) record = mediaById.get(id);
    }

    if (record) {
      if (!record.author || !record.caption) {
        try {
          const domMeta = extractFacebookDomMeta();
          if (!record.author && domMeta.author) record.author = domMeta.author;
          if (!record.caption && domMeta.caption) record.caption = domMeta.caption;
        } catch {}
      }
    }

    window.dispatchEvent(new CustomEvent('df-response-facebook', {
      detail: { requestId, record }
    }));
  });

  if (typeof module !== 'undefined') module.exports = { createRecordFromNode, walk, processJson, mediaById };
})();

