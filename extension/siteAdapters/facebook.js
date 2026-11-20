// Facebook adapter: extracts real Facebook video metadata and streams (one row per quality).
// No hover previews, no duplicate chunks.
(function (root) {
  function facebookId(href) {
    const s = String(href || '');
    let m = /\/videos\/(?:[^/]+\/)?(\d{6,25})/.exec(s);
    if (m) return m[1];
    m = /\/reel\/(\d{6,25})/.exec(s);
    if (m) return m[1];
    m = /[?&]v=(\d{6,25})/.exec(s);
    if (m) return m[1];
    m = /\/watch\/(?:live\/)?\?v=(\d{6,25})/.exec(s);
    if (m) return m[1];
    m = /\/watch\/(\d{6,25})/.exec(s);
    if (m) return m[1];
    m = /fb\.watch\/(?:video\/)?([a-zA-Z0-9_-]{5,25})/.exec(s);
    if (m) return m[1];
    return '';
  }

  function idFromPlayer(video) {
    if (!video) return '';
    const vid = video.getAttribute?.('data-video-id');
    if (vid) return vid;
    let curr = video;
    for (let i = 0; curr && i < 15; i++, curr = curr.parentElement) {
      if (curr.getAttribute) {
        const dId = curr.getAttribute('data-video-id');
        if (dId) return dId;
      }
      const links = curr.querySelectorAll?.('a[href*="/videos/"], a[href*="/reel/"], a[href*="/watch"]') || [];
      for (const a of links) {
        const id = facebookId(a.href);
        if (id) return id;
      }
    }
    return facebookId(typeof location !== 'undefined' ? location.href : '');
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
    const author = record.author || record.owner || record.user || '';
    const desc = clean(record.caption || record.title || '').slice(0, 80);
    const title = author && desc ? `${author}: ${desc}` : (author ? `${author}'s video` : (desc || 'Facebook video'));
    const base = clean(`${author ? author + ' - ' : ''}${desc || 'Facebook video'}`).slice(0, 90);
    const id = record.id || record.videoId || '';

    const candidates = [];
    if (record.hdUrl || record.playable_url_quality_hd || record.browser_native_hd_url) {
      const url = stripByteRanges(record.hdUrl || record.playable_url_quality_hd || record.browser_native_hd_url);
      if (/^https?:/i.test(url)) candidates.push({ url, quality: 'HD', priority: 1080 });
    }
    if (record.sdUrl || record.playable_url || record.browser_native_sd_url) {
      const url = stripByteRanges(record.sdUrl || record.playable_url || record.browser_native_sd_url);
      if (/^https?:/i.test(url)) candidates.push({ url, quality: 'SD', priority: 480 });
    }
    for (const f of record.formats || []) {
      const url = stripByteRanges(f.url);
      if (!/^https?:/i.test(url)) continue;
      const w = Number(f.width) || 0;
      const h = Number(f.height) || 0;
      const res = (w && h) ? Math.min(w, h) : h;
      candidates.push({ url, quality: res ? `${res}p` : (f.quality || 'HD'), priority: res || 720 });
    }

    // P12F-6 (Item 9) & P12Fb-4 (O-2): offer inline DASH manifest heights (1080p/720p/540p...)
    // labeled by the short side (e.g. 1080p for 1080x1920 vertical video) as rows next to HD/SD
    const dashManifest = record.dashManifest || record.dash_manifest;
    if (dashManifest && typeof dashManifest === 'string') {
      const repRegex = /<Representation\b([^>]+)>/gi;
      let match;
      const heights = new Set();
      while ((match = repRegex.exec(dashManifest)) !== null) {
        const attrs = match[1];
        if (/mimeType=["']audio/i.test(attrs)) continue;
        const hMatch = /\bheight=["'](\d+)["']/i.exec(attrs);
        const wMatch = /\bwidth=["'](\d+)["']/i.exec(attrs);
        const qLabelMatch = /\bFBQualityLabel=["'](\d+)p?["']/i.exec(attrs);
        const h = hMatch ? parseInt(hMatch[1], 10) : 0;
        const w = wMatch ? parseInt(wMatch[1], 10) : 0;
        const ql = qLabelMatch ? parseInt(qLabelMatch[1], 10) : 0;
        const res = (w && h) ? Math.min(w, h) : (ql || h);
        if (res && res >= 144 && res <= 4320) {
          heights.add(res);
        }
      }
      for (const res of Array.from(heights).sort((a, b) => b - a)) {
        candidates.push({
          dashManifest,
          quality: `${res}p`,
          priority: res
        });
      }
    }

    candidates.sort((a, b) => b.priority - a.priority);

    const seenUrl = new Set(), seenQ = new Set(), out = [];
    for (const c of candidates) {
      const dedupKey = c.url || (c.dashManifest ? `dash-${c.quality}` : '');
      if (seenUrl.has(dedupKey) || seenQ.has(c.quality)) continue;
      if (dedupKey) seenUrl.add(dedupKey);
      seenQ.add(c.quality);

      if (c.dashManifest) {
        out.push({
          format: 'MP4',
          outputFormat: 'mp4',
          dashManifest: c.dashManifest,
          // The desktop keeps only the video Representations with this short side (R-4).
          dashHeight: c.priority,
          quality: c.quality,
          audioState: 'Video + audio',
          title,
          filename: `${base}${id ? ' [' + id + ']' : ''} ${c.quality}.mp4`
        });
      } else {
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
    }

    if (!out.length && dashManifest) {
      out.push({
        format: 'MP4',
        outputFormat: 'mp4',
        dashManifest,
        quality: 'HD',
        audioState: 'Video + audio',
        title,
        filename: `${base}${id ? ' [' + id + ']' : ''} HD.mp4`
      });
    }
    return out;
  }

  const adapter = { name: 'facebook', enabled: true, facebookId, idFromPlayer, itemsFromRecord };
  root.facebookAdapter = adapter;
  if (root.siteAdapters) {
    root.siteAdapters.register({
      name: 'facebook',
      hosts: ['facebook.com', 'fb.watch'],
      enabled: true,
      run: itemsFromRecord,
      selfTest: () => {
        const r = itemsFromRecord({ id: '123', hdUrl: 'https://video.fbcdn.net/hd.mp4', sdUrl: 'https://video.fbcdn.net/sd.mp4' });
        return r.length === 2 && r[0].quality === 'HD';
      }
    });
  }
  if (typeof module !== 'undefined') module.exports = adapter;
})(typeof globalThis !== 'undefined' ? globalThis : this);
