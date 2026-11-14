// Instagram Site Adapter (P6-8, P12-0): extracts Instagram post metadata and media tracks.
// One row per quality, no hover previews or duplicate chunks.
(function(root) {
  function instagramId(href) {
    const s = String(href || '');
    let m = /\/(?:p|reel|tv)\/([A-Za-z0-9_-]+)/.exec(s);
    if (m) return m[1];
    return '';
  }

  function idFromPlayer(video) {
    if (!video) return '';
    let curr = video;
    for (let i = 0; curr && i < 15; i++, curr = curr.parentElement) {
      const links = curr.querySelectorAll?.('a[href*="/p/"], a[href*="/reel/"], a[href*="/tv/"]') || [];
      for (const a of links) {
        const id = instagramId(a.href);
        if (id) return id;
      }
    }
    return instagramId(typeof location !== 'undefined' ? location.href : '');
  }

  const clean = s => String(s || '').replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim();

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

  function itemsFromRecord(record) {
    if (!record) return [];
    const author = record.user || record.owner || record.author || '';
    const desc = clean(record.caption || record.title || '').slice(0, 80);
    const title = author ? `@${author}: ${desc || 'Instagram video'}` : desc || 'Instagram video';
    const base = clean(`${author ? author + ' - ' : ''}${desc || 'Instagram video'}`).slice(0, 90);
    const id = record.shortcode || record.code || record.id || '';

    const candidates = [];
    if (Array.isArray(record.progressiveUrls)) {
      for (const p of record.progressiveUrls) {
        if (!p.url) continue;
        const w = Number(p.width) || 0, h = Number(p.height) || 0;
        const res = Math.min(w, h) ? Math.min(w, h) : (h || w);
        candidates.push({
          url: stripByteRanges(p.url),
          quality: res ? `${res}p` : (p.quality || 'HD'),
          priority: res || (p.quality === 'HD' ? 1080 : 720)
        });
      }
    }
    if (Array.isArray(record.video_versions)) {
      for (const v of record.video_versions) {
        if (!v.url) continue;
        const w = Number(v.width) || 0, h = Number(v.height) || 0;
        const res = Math.min(w, h) ? Math.min(w, h) : (h || w);
        candidates.push({
          url: stripByteRanges(v.url),
          quality: res ? `${res}p` : 'HD',
          priority: res || 720
        });
      }
    }
    candidates.sort((a, b) => b.priority - a.priority);

    const seenUrl = new Set(), seenQ = new Set(), out = [];
    for (const c of candidates) {
      if (seenUrl.has(c.url) || seenQ.has(c.quality)) continue;
      seenUrl.add(c.url); seenQ.add(c.quality);
      out.push({
        url: c.url,
        format: 'MP4',
        outputFormat: 'mp4',
        quality: c.quality,
        audioState: 'Video + audio',
        codecs: 'avc1,mp4a',
        title,
        filename: `${base}${id ? ' [' + id + ']' : ''} ${c.quality}.mp4`
      });
    }
    const dash = record.dashManifest || record.video_dash_manifest;
    if (!out.length && dash) {
      out.push({
        format: 'MP4',
        outputFormat: 'mp4',
        dashManifest: dash,
        quality: 'HD',
        audioState: 'Video + audio',
        title,
        filename: `${base}${id ? ' [' + id + ']' : ''} HD.mp4`
      });
    }
    return out;
  }

  function findInstagramMediaNodes(node, shortcode) {
    const results = [];
    function walk(curr, depth = 0) {
      if (!curr || depth > 20 || results.length > 0) return;
      if (typeof curr !== 'object') return;

      if (Array.isArray(curr)) {
        for (const item of curr) walk(item, depth + 1);
        return;
      }

      const matchesShortcode = shortcode ? (curr.code === shortcode || curr.shortcode === shortcode) : false;

      if (Array.isArray(curr.video_versions) && curr.video_versions.length > 0 && matchesShortcode) {
        const sorted = [...curr.video_versions].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0));
        for (const v of sorted) {
          if (v.url) {
            results.push({
              url: v.url,
              format: 'MP4',
              outputFormat: 'mp4',
              quality: v.height ? `${Math.min(v.width || v.height, v.height)}p` : 'HD',
              audioState: 'Video + audio',
              codecs: 'avc1,mp4a'
            });
          }
        }
        return;
      }

      if (typeof curr.video_dash_manifest === 'string' && matchesShortcode) {
        results.push({
          format: 'MP4',
          outputFormat: 'mp4',
          dashManifest: curr.video_dash_manifest,
          quality: 'HD',
          audioState: 'Video + audio'
        });
        return;
      }

      for (const key of Object.keys(curr)) {
        walk(curr[key], depth + 1);
      }
    }
    walk(node);
    return results;
  }

  const adapter = {
    name: 'instagram',
    enabled: true,
    instagramId,
    idFromPlayer,
    itemsFromRecord,
    findInstagramMediaNodes,
  };

  root.instagramAdapter = adapter;
  if (root.siteAdapters) {
    root.siteAdapters.register({
      name: 'instagram',
      hosts: ['instagram.com'],
      enabled: adapter.enabled,
      run: (node, id) => {
        if (node && (node.progressiveUrls || node.user || node.caption)) {
          return itemsFromRecord(node);
        }
        return findInstagramMediaNodes(node, id);
      },
      selfTest: () => {
        const sample = {items: [{code: 'S1', video_versions: [{width: 2, height: 2, url: 'https://cdn.example/s.mp4'}]}]};
        const r = findInstagramMediaNodes(sample, 'S1');
        return r.length === 1 && r[0].url === 'https://cdn.example/s.mp4';
      },
    });
  }
  if (typeof module !== 'undefined') module.exports = adapter;
})(typeof globalThis !== 'undefined' ? globalThis : this);
