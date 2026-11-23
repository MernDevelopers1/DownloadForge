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

  function extensionOf(url, fallback) {
    const s = String(url || '');
    const m = /dst-(jpg|jpeg|png|webp)/i.exec(s);
    if (m) return m[1].toLowerCase();
    try {
      const p = new URL(s).pathname;
      const ext = p.substring(p.lastIndexOf('.') + 1).toLowerCase();
      if (['jpg', 'jpeg', 'png', 'webp', 'mp4', 'm4a', 'mp3'].includes(ext)) return ext;
    } catch {}
    return fallback || 'jpg';
  }

  function itemsFromRecord(record) {
    if (!record) return [];
    const author = record.user || record.owner || record.author || '';
    const desc = clean(record.caption || record.title || '').slice(0, 80);
    const title = author ? `@${author}: ${desc || 'Instagram media'}` : desc || 'Instagram media';
    const base = clean(`${author ? author + ' - ' : ''}${desc || 'Instagram media'}`).slice(0, 90);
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

    // Carousel items (P12F-2: every item numbered)
    if (Array.isArray(record.carouselItems) && record.carouselItems.length > 0) {
      const total = record.carouselItems.length;
      for (let i = 0; i < total; i++) {
        const item = record.carouselItems[i];
        if (!item || !item.url) continue;
        const ext = extensionOf(item.url, item.isVideo ? 'mp4' : 'jpg');
        const num = String(i + 1).padStart(3, '0');
        const filename = `${num} - ${base}${id ? ' [' + id + ']' : ''}.${ext}`;
        out.push({
          url: stripByteRanges(item.url),
          format: ext.toUpperCase(),
          outputFormat: ext,
          quality: item.quality || (item.isVideo ? 'Video' : 'Photo'),
          audioState: item.isVideo ? 'Video + audio' : 'Photo',
          title: `${title} (${i + 1}/${total})`,
          filename
        });
      }
    } else if (Array.isArray(record.photos) && record.photos.length > 0) {
      // Single photo post
      const bestPhoto = [...record.photos].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0))[0];
      if (bestPhoto && bestPhoto.url) {
        const ext = extensionOf(bestPhoto.url, 'jpg');
        const filename = `${base}${id ? ' [' + id + ']' : ''}.${ext}`;
        out.push({
          url: stripByteRanges(bestPhoto.url),
          format: ext.toUpperCase(),
          outputFormat: ext,
          quality: bestPhoto.width ? `${bestPhoto.width}x${bestPhoto.height}` : 'Full size',
          audioState: 'Photo',
          title,
          filename
        });
      }
    }

    // Attached music audio track (photo + music)
    if (record.musicUrl) {
      // Instagram serves the track as audio-only MP4: save it as .m4a so it is filed as music.
      const ext = extensionOf(record.musicUrl, 'm4a') === 'mp4' ? 'm4a' : extensionOf(record.musicUrl, 'm4a');
      const filename = `${base}${id ? ' [' + id + ']' : ''} - Audio.${ext}`;
      out.push({
        url: stripByteRanges(record.musicUrl),
        format: ext.toUpperCase(),
        outputFormat: ext,
        quality: 'Audio',
        audioState: 'Audio only',
        title: `${title} - Audio`,
        filename
      });
    } else if (record.musicUnavailable) {
      // The post info did not load (R-1): say so instead of hiding a music track the post may have.
      out.push({
        url: '',
        format: 'M4A',
        quality: 'Audio',
        audioState: 'Music not loaded',
        unsupported: true,
        reason: record.musicUnavailable === 'checkpoint'
          ? 'Instagram asked to confirm your account. Open instagram.com, finish the check, then reopen this menu.'
          : 'Instagram did not send this post\'s music. Reopen this menu to try again.',
        title: `${title} - Music (if any) not loaded`,
        filename: ''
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

      // 1. Carousel media
      if (Array.isArray(curr.carousel_media) && curr.carousel_media.length > 0 && matchesShortcode) {
        const total = curr.carousel_media.length;
        for (let i = 0; i < total; i++) {
          const slide = curr.carousel_media[i];
          const vids = Array.isArray(slide.video_versions) ? slide.video_versions : [];
          if (vids.length > 0) {
            const best = [...vids].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0))[0];
            if (best?.url) {
              results.push({
                url: best.url,
                format: 'MP4',
                outputFormat: 'mp4',
                quality: best.height ? `${Math.min(best.width || best.height, best.height)}p` : 'HD',
                audioState: 'Video + audio',
                codecs: 'avc1,mp4a',
                filename: `${String(i + 1).padStart(3, '0')} - slide_${i + 1}.mp4`
              });
              continue;
            }
          }
          const imgs = slide.image_versions2?.candidates || [];
          if (imgs.length > 0) {
            const best = [...imgs].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0))[0];
            if (best?.url) {
              const ext = extensionOf(best.url, 'jpg');
              results.push({
                url: best.url,
                format: ext.toUpperCase(),
                outputFormat: ext,
                quality: best.width ? `${best.width}x${best.height}` : 'Photo',
                audioState: 'Photo',
                filename: `${String(i + 1).padStart(3, '0')} - slide_${i + 1}.${ext}`
              });
            }
          }
        }
        return;
      }

      // 2. Progressive video versions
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

      // 3. DASH manifest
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

      // 4. Single photo & music
      if (curr.image_versions2?.candidates && matchesShortcode) {
        const imgs = curr.image_versions2.candidates;
        const best = [...imgs].sort((a, b) => (b.width || 0) * (b.height || 0) - (a.width || 0) * (a.height || 0))[0];
        if (best?.url) {
          const ext = extensionOf(best.url, 'jpg');
          results.push({
            url: best.url,
            format: ext.toUpperCase(),
            outputFormat: ext,
            quality: best.width ? `${best.width}x${best.height}` : 'Photo',
            audioState: 'Photo',
            filename: `photo.${ext}`
          });
        }
        const musicUrl = curr.music_metadata?.music_info?.music_asset_info?.progressive_download_url ||
                         curr.clips_metadata?.music_info?.music_asset_info?.progressive_download_url;
        if (musicUrl) {
          const ext = extensionOf(musicUrl, 'm4a');
          results.push({
            url: musicUrl,
            format: ext.toUpperCase(),
            outputFormat: ext,
            quality: 'Audio',
            audioState: 'Audio only',
            filename: `audio.${ext}`
          });
        }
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
