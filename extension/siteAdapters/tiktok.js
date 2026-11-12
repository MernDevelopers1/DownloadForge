// TikTok adapter: TikTok's video page embeds the whole item (every quality, size, title, author)
// in <script id="__UNIVERSAL_DATA_FOR_REHYDRATION__">. Reading it gives the real video in each
// quality, instead of the hover previews and request chunks that generic sniffing finds.
// If TikTok changes the shape, the registry disables this adapter and sniffing takes over.
(function (root) {
  const SCOPE = 'webapp.video-detail';

  function tiktokId(href) {
    const m = /\/video\/(\d{3,25})(?:[/?#]|$)/.exec(String(href || ''));
    return m ? m[1] : '';
  }

  function dataFromHtml(html) {
    const m = /<script[^>]*id="__UNIVERSAL_DATA_FOR_REHYDRATION__"[^>]*>([\s\S]*?)<\/script>/.exec(String(html || ''));
    if (!m) return null;
    try { return JSON.parse(m[1]); } catch { return null; }
  }

  const clean = s => String(s || '').replace(/[\\/:*?"<>|\u0000-\u001f]/g, ' ').replace(/\s+/g, ' ').trim();

  function tiktokItems(data, id) {
    const item = data?.__DEFAULT_SCOPE__?.[SCOPE]?.itemInfo?.itemStruct;
    if (!item || (id && String(item.id) !== String(id))) return [];
    return itemsFromStruct(item);
  }

  // Every TikTok player is wrapped in an element with id "xgwrapper-<n>-<videoId>".
  function idFromPlayer(video) {
    for (let e = video, i = 0; e && i < 15; e = e.parentElement, i++) {
      const m = /^xgwrapper-\d+-(\d{3,25})$/.exec(e.id || '');
      if (m) return m[1];
    }
    return '';
  }

  function itemsFromStruct(item) {
    if (!item || !item.video) return [];
    const video = item.video || {};
    const author = item.author?.uniqueId || '';
    const desc = clean(item.desc).slice(0, 80);
    const title = author ? `@${author}: ${desc || 'TikTok video'}` : desc || 'TikTok video';
    const base = clean(`${author ? author + ' - ' : ''}${desc || 'TikTok video'}`).slice(0, 90);

    const candidates = [];
    for (const b of video.bitrateInfo || []) {
      const url = (b.PlayAddr?.UrlList || []).find(u => /^https?:/i.test(u));
      if (!url) continue;
      const h = Number(b.PlayAddr?.Height) || 0, w = Number(b.PlayAddr?.Width) || 0;
      candidates.push({url, h: Math.min(h, w) ? Math.min(h, w) : h, size: Number(b.PlayAddr?.DataSize) || 0, bitrate: Number(b.Bitrate) || 0});
    }
    if (!candidates.length) {
      const url = [video.playAddr, video.downloadAddr].find(u => /^https?:/i.test(u || ''));
      if (url) candidates.push({url, h: Math.min(Number(video.width) || 0, Number(video.height) || 0), size: 0, bitrate: 0});
    }
    // One row per URL and per resolution (TikTok lists the same file under several gear names).
    candidates.sort((a, b) => b.h - a.h || b.bitrate - a.bitrate);
    const seenUrl = new Set(), seenQ = new Set(), out = [];
    for (const c of candidates) {
      const quality = c.h ? `${c.h}p` : 'HD';
      if (seenUrl.has(c.url) || seenQ.has(quality)) continue;
      seenUrl.add(c.url); seenQ.add(quality);
      out.push({
        url: c.url,
        format: 'MP4',
        outputFormat: 'mp4',
        quality,
        audioState: 'Video + audio',
        codecs: 'avc1,mp4a',
        size: c.size || undefined,
        bitrate: c.bitrate || undefined,
        title,
        filename: `${base} [${item.id}] ${quality}.mp4`,
      });
    }
    return out;
  }

  const adapter = {name: 'tiktok', enabled: true, tiktokItems, itemsFromStruct, idFromPlayer, tiktokId, dataFromHtml};
  root.tiktokAdapter = adapter;
  if (root.siteAdapters) {
    root.siteAdapters.register({
      name: 'tiktok',
      hosts: ['tiktok.com'],
      enabled: true,
      run: tiktokItems,
      selfTest: () => {
        const r = tiktokItems({__DEFAULT_SCOPE__: {[SCOPE]: {itemInfo: {itemStruct: {id: '1', video: {playAddr: 'https://cdn.example/v.mp4'}}}}}}, '1');
        return r.length === 1 && r[0].url === 'https://cdn.example/v.mp4';
      },
    });
  }
  if (typeof module !== 'undefined') module.exports = adapter;
})(typeof globalThis !== 'undefined' ? globalThis : this);
