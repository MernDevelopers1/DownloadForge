(() => {
  const api = globalThis.browser || chrome;
  try { globalThis.siteAdapters?.selfTest(); } catch {}
  let siteDisabled = false;
  // Promise form: Firefox's browser.* API ignores callbacks.
  try {
    Promise.resolve(api.storage.local.get('hidden_sites')).then(data => {
      const sites = data?.hidden_sites || [];
      if (Array.isArray(sites) && sites.includes(location.hostname)) siteDisabled = true;
    }).catch(() => {});
  } catch {}
  const seen = new WeakSet();
  const records = new Set();
  let pending = false;
  let stopped = false, scanFrame, mutationObserver, scrollTimer, scrolling=false;
  const listeners = new AbortController();
  const resizeObserver = new ResizeObserver(() => position());
  const direct = value => { try { const u = new URL(value, location.href); return /^https?:$/.test(u.protocol) ? u.href : null; } catch { return null; } };
  function shutdown() {
    if(stopped)return;
    stopped=true;
    listeners.abort();
    clearTimeout(scrollTimer);
    mutationObserver?.disconnect();resizeObserver.disconnect();
    if(scanFrame!==undefined)cancelAnimationFrame(scanFrame);
    for(const record of records){record.sourceObserver?.disconnect();record.host.remove();}
    records.clear();
    try{api.runtime.onMessage.removeListener(onMessage);}catch{}
  }
  function connected() {
    if(stopped)return false;
    try{if(api.runtime.id)return true;}catch{}
    shutdown();return false;
  }
  // sendMessage can throw synchronously after an extension reload, before a
  // caller's .catch exists. Always expose a promise and retire the stale script.
  async function send(message) {
    if(!connected())throw new Error('The extension was reloaded. Refresh this page to reconnect.');
    if (typeof message === 'object' && message && !message.userAgent && typeof navigator !== 'undefined') {
      message.userAgent = navigator.userAgent;
    }
    try{return await api.runtime.sendMessage(message);}
    catch(error){if(/extension context invalidated/i.test(error?.message||''))shutdown();throw error;}
  }
  function findInstagramMediaNodes(root, shortcode) {
    // P7-8: through the adapter registry (health-checked); null means "use generic sniffing".
    if (globalThis.siteAdapters) {
      return globalThis.siteAdapters.run('instagram', root, shortcode) || [];
    }
    if (globalThis.instagramAdapter?.enabled && typeof globalThis.instagramAdapter.findInstagramMediaNodes === 'function') {
      return globalThis.instagramAdapter.findInstagramMediaNodes(root, shortcode);
    }
    return [];
  }

  function ensureInstagramPage() {
    if (!/(^|\.)instagram\.com$/.test(location.hostname)) return;
    if (typeof document.getElementById === 'function' && document.getElementById('df-ig-script')) return;
    try {
      const s = document.createElement('script');
      s.id = 'df-ig-script';
      if (typeof api?.runtime?.getURL === 'function') {
        s.src = api.runtime.getURL('instagram-page.js');
      }
      (document.head || document.documentElement)?.appendChild(s);
    } catch {}
  }

  function queryInstagramPage(shortcode, url, requestId) {
    if (typeof window.dispatchEvent !== 'function' || typeof CustomEvent === 'undefined') return Promise.resolve(null);
    return new Promise(resolve => {
      const timer = setTimeout(() => {
        if (typeof window.removeEventListener === 'function') window.removeEventListener('df-response-instagram-media', onResponse);
        resolve(null);
      }, 180);
      function onResponse(e) {
        if (e.detail?.requestId === requestId) {
          clearTimeout(timer);
          if (typeof window.removeEventListener === 'function') window.removeEventListener('df-response-instagram-media', onResponse);
          resolve(e.detail?.record || null);
        }
      }
      if (typeof window.addEventListener === 'function') window.addEventListener('df-response-instagram-media', onResponse);
      window.dispatchEvent(new CustomEvent('df-query-instagram-media', {
        detail: { requestId, shortcode, url }
      }));
    });
  }

  function ensureFacebookPage() {
    if (!/(^|\.)(facebook\.com|fb\.watch)$/.test(location.hostname)) return;
    if (typeof document.getElementById === 'function' && document.getElementById('df-fb-script')) return;
    try {
      const s = document.createElement('script');
      s.id = 'df-fb-script';
      if (typeof api?.runtime?.getURL === 'function') {
        s.src = api.runtime.getURL('facebook-page.js');
      }
      (document.head || document.documentElement)?.appendChild(s);
    } catch {}
  }

  function queryFacebookPage(id, url) {
    if (typeof window.dispatchEvent !== 'function' || typeof CustomEvent === 'undefined') return Promise.resolve(null);
    return new Promise(resolve => {
      const requestId = 'dffb_' + Math.random().toString(36).slice(2);
      const timer = setTimeout(() => {
        if (typeof window.removeEventListener === 'function') window.removeEventListener('df-response-facebook', onResponse);
        resolve(null);
      }, 250);
      function onResponse(e) {
        if (e.detail?.requestId === requestId) {
          clearTimeout(timer);
          if (typeof window.removeEventListener === 'function') window.removeEventListener('df-response-facebook', onResponse);
          resolve(e.detail?.record || null);
        }
      }
      if (typeof window.addEventListener === 'function') window.addEventListener('df-response-facebook', onResponse);
      window.dispatchEvent(new CustomEvent('df-query-facebook', {
        detail: { requestId, id, url }
      }));
    });
  }

  function findReelCard(video) {
    if (!video) return null;
    let el = video.parentElement;
    let best = video.parentElement;
    while (el && el !== document.body && el !== document.documentElement) {
      if (el.tagName && el.tagName.toLowerCase() === 'article') {
        return el;
      }
      if (typeof el.querySelectorAll === 'function') {
        const vids = el.querySelectorAll('video');
        if (vids.length > 1) {
          return best;
        }
        if (el.querySelector?.('svg[aria-label="Like"], svg[aria-label="Comment"], svg[aria-label="Share"], a[href*="/audio/"]')) {
          best = el;
        }
      }
      best = el;
      el = el.parentElement;
    }
    return best;
  }

  async function inspectInstagram(video) {
    if (!/(^|\.)instagram\.com$/.test(location.hostname)) return null;
    ensureInstagramPage();
    const adapter = globalThis.instagramAdapter;
    if (!adapter?.enabled) return null;

    const container = findReelCard(video);
    const linkEl = container?.querySelector?.('a[href*="/reel/"], a[href*="/reels/"], a[href*="/p/"]');
    const permalink = linkEl?.getAttribute?.('href') || (/\/(?:reels?|p)\/[\w-]+/.test(location.pathname) ? location.pathname : '');
    const shortcodeMatch = permalink.match(/\/(?:reels?|p)\/([a-zA-Z0-9_-]+)/);
    const shortcode = shortcodeMatch ? shortcodeMatch[1] : (adapter.idFromPlayer ? adapter.idFromPlayer(video) : '');

    let username = '';
    const userEl = container?.querySelector?.('header a[role="link"], a[href^="/"][role="link"]:not([href^="/explore"]):not([href^="/reels"]):not([href^="/direct"]):not([href^="/stories"]):not([href^="/accounts"])');
    if (userEl?.textContent) {
      username = userEl.textContent.trim().replace(/^@/, '');
    }
    if (!username) {
      const avatarImg = container?.querySelector?.('img[alt*="profile picture"], img[alt*="’s profile picture"]');
      const altMatch = avatarImg?.getAttribute?.('alt')?.match(/^(.+?)(?:'s|’s|\s+profile)/i);
      if (altMatch) username = altMatch[1].trim();
    }

    let caption = '';
    const captionCandidates = (container?.querySelectorAll?.('h1, span[dir="auto"], div[dir="auto"]')) || [];
    for (const el of captionCandidates) {
      const text = el?.textContent?.trim?.() || '';
      if (text && text !== username && !/^(View all|Liked by|hours? ago|minutes? ago|days? ago|\d+[kmb]?$|Follow|Following|Audio|Original)/i.test(text)) {
        caption = text.replace(/\s+/g, ' ').slice(0, 80);
        break;
      }
    }

    const videoDirectSrc = direct(video.currentSrc || video.src || '');
    const reqId = 'df_' + Math.random().toString(36).slice(2);
    try {
      if (typeof video.setAttribute === 'function') video.setAttribute('data-df-active', reqId);
    } catch {}

    let pageRecord = null;
    try {
      pageRecord = await queryInstagramPage(shortcode, videoDirectSrc, reqId);
    } finally {
      try {
        if (typeof video.removeAttribute === 'function') video.removeAttribute('data-df-active');
      } catch {}
    }

    if (pageRecord) {
      if (!pageRecord.user && username) pageRecord.user = username;
      if (!pageRecord.caption && caption) pageRecord.caption = caption;
      const items = adapter.itemsFromRecord ? adapter.itemsFromRecord(pageRecord) : [];
      if (items && items.length) return items;
    }

    if (shortcode) {
      try {
        const scripts = typeof document.querySelectorAll === 'function' ? document.querySelectorAll('script[type="application/json"]') : [];
        for (const script of scripts) {
          const text = script.textContent;
          if (!text || (!text.includes('video_versions') && !text.includes('video_dash_manifest') && !text.includes('image_versions2') && !text.includes('carousel_media'))) continue;
          if (!text.includes(shortcode)) continue;
          try {
            const json = JSON.parse(text);
            const extracted = adapter.findInstagramMediaNodes(json, shortcode);
            if (extracted && extracted.length > 0) {
              const postTitle = username && caption ? `@${username}: ${caption}` : username ? `@${username}` : caption || document.title;
              return extracted.map(i => ({ ...i, title: i.title || postTitle, filename: i.filename || `${postTitle} ${i.quality || 'Media'}.${i.outputFormat || 'mp4'}` }));
            }
          } catch {}
        }
      } catch {}
    }

    return null;
  }

  async function inspectFacebook(video) {
    if (!/(^|\.)(facebook\.com|fb\.watch)$/.test(location.hostname)) return null;
    ensureFacebookPage();
    const adapter = globalThis.facebookAdapter;
    if (!adapter?.enabled) return null;
    const id = adapter.idFromPlayer ? adapter.idFromPlayer(video) : '';
    const videoDirectSrc = direct(video.currentSrc || video.src || '');
    const reqId = 'df_' + Math.random().toString(36).slice(2);
    try {
      if (typeof video.setAttribute === 'function') video.setAttribute('data-df-active', reqId);
    } catch {}
    let pageRecord = null;
    try {
      pageRecord = await queryFacebookPage(id, videoDirectSrc);
    } finally {
      try {
        if (typeof video.removeAttribute === 'function') video.removeAttribute('data-df-active');
      } catch {}
    }
    if (pageRecord) {
      if (!pageRecord.author || !pageRecord.caption) {
        try {
          const ogTitle = document.querySelector('meta[property="og:title"]')?.content || '';
          const ogDesc = document.querySelector('meta[property="og:description"]')?.content ||
                         document.querySelector('meta[name="description"]')?.content || '';
          if (ogTitle) {
            const dashIdx = ogTitle.indexOf(' - ');
            if (dashIdx > 0) {
              if (!pageRecord.author) pageRecord.author = ogTitle.slice(0, dashIdx).trim();
              if (!pageRecord.caption) pageRecord.caption = ogTitle.slice(dashIdx + 3).trim();
            } else if (!pageRecord.author) {
              pageRecord.author = ogTitle.trim();
            }
          }
          if (ogDesc && !pageRecord.caption) pageRecord.caption = ogDesc.trim();
          if (!pageRecord.author || !pageRecord.caption) {
            let docTitle = document.title || '';
            docTitle = docTitle.replace(/\s*[\u2014|]\s*Facebook$/i, '').trim();
            if (docTitle) {
              const dashIdx = docTitle.indexOf(' - ');
              if (dashIdx > 0) {
                if (!pageRecord.author) pageRecord.author = docTitle.slice(0, dashIdx).trim();
                if (!pageRecord.caption) pageRecord.caption = docTitle.slice(dashIdx + 3).trim();
              } else if (!pageRecord.caption) {
                pageRecord.caption = docTitle;
              }
            }
          }
        } catch {}
      }
      const items = adapter.itemsFromRecord ? adapter.itemsFromRecord(pageRecord) : [];
      if (items && items.length) return items;
    }
    return null;
  }

  // TikTok: the page holds the real video in every quality; sniffed requests are previews and chunks.
  function queryTikTokPage(id) {
    return new Promise(resolve => {
      const requestId = 'dftt_' + Math.random().toString(36).slice(2);
      const timer = setTimeout(() => { window.removeEventListener('df-response-tiktok', onResponse); resolve(null); }, 400);
      function onResponse(e) {
        if (e.detail?.requestId !== requestId) return;
        clearTimeout(timer); window.removeEventListener('df-response-tiktok', onResponse);
        resolve(e.detail?.item || null);
      }
      window.addEventListener('df-response-tiktok', onResponse);
      window.dispatchEvent(new CustomEvent('df-query-tiktok', {detail: {requestId, id}}));
    });
  }

  // TikTok: the page holds the real video in every quality; sniffed requests are previews and chunks.
  async function inspectTikTok(video) {
    if (!/(^|\.)tiktok\.com$/.test(location.hostname)) return null;
    const adapter = globalThis.tiktokAdapter;
    if (!adapter) return null;
    const id = adapter.idFromPlayer(video) || adapter.tiktokId(location.pathname)
      || adapter.tiktokId(video.closest('article')?.querySelector('a[href*="/video/"]')?.getAttribute('href'));
    if (!id) return null;
    let items = [];
    const script = document.getElementById('__UNIVERSAL_DATA_FOR_REHYDRATION__');
    if (script) { try { items = adapter.tiktokItems(JSON.parse(script.textContent), id); } catch {} }
    // Feed videos come from TikTok's API; tiktok-page.js (page context) keeps those records.
    if (!items.length) items = adapter.itemsFromStruct(await queryTikTokPage(id));
    return items.length ? items : null;
  }

  function parseVideoCountText(text) {
    if (!text) return null;
    const m = /(\d[\d,.]*)\s*videos?/i.exec(text);
    if (m) {
      const n = parseInt(m[1].replace(/[,.]/g, ''), 10);
      if (Number.isFinite(n) && n > 0) return n;
    }
    return null;
  }

  function playlistInfo() {
    if (!/(^|\.)youtube\.com$/.test(location.hostname)) return null;
    try {
      const url = new URL(location.href);
      const listId = url.searchParams.get('list');
      if (listId && listId !== 'WL' && listId !== 'LL') {
        let count = null;
        const headerStats = document.querySelector('ytd-playlist-header-renderer #stats, ytd-playlist-header-renderer .metadata-stats, ytd-playlist-header-renderer yt-formatted-string, ytd-playlist-panel-renderer #publisher-container, ytd-playlist-panel-renderer .header-description');
        if (headerStats?.textContent) {
          count = parseVideoCountText(headerStats.textContent);
        }
        if (!count) {
          const statsTexts = document.querySelectorAll('ytd-playlist-header-renderer span, ytd-playlist-header-renderer yt-formatted-string');
          for (const el of statsTexts) {
            count = parseVideoCountText(el.textContent);
            if (count) break;
          }
        }
        if (!count) {
          const items = document.querySelectorAll('ytd-playlist-video-renderer, ytd-playlist-panel-video-renderer, #contents > ytd-playlist-video-renderer, ytd-item-section-renderer ytd-playlist-video-renderer');
          if (items.length > 0) count = items.length;
        }
        if (!count && typeof window !== 'undefined' && window.ytInitialData) {
          const raw = JSON.stringify(window.ytInitialData);
          const m = /"numVideosText":\s*\{\s*"runs":\s*\[\s*\{\s*"text":\s*"(\d[\d,.]*)"/i.exec(raw);
          if (m) count = parseInt(m[1].replace(/[,.]/g, ''), 10);
        }
        return { url: location.href, count: count || null };
      }
      if (/\/channel\/|\/@.*\/videos|\/c\/.*\/videos/i.test(location.pathname)) {
        const items = document.querySelectorAll('ytd-rich-item-renderer, ytd-grid-video-renderer');
        const count = items.length > 0 ? items.length : null;
        return { url: location.href, count };
      }
    } catch {}
    return null;
  }

  let playlistHost = null;
  function ensurePlaylistButton() {
    const pl = playlistInfo();
    if (!pl || siteDisabled) {
      if (playlistHost) { playlistHost.remove(); playlistHost = null; }
      return;
    }
    // A playing video gets its own menu (with a playlist row). YouTube's playlist page keeps a
    // hidden 0x0 <video> for hover previews: that one must not hide the button.
    const playingVideo = [...document.querySelectorAll('video')].some(v => (v.currentSrc || v.src) && v.offsetWidth > 0 && v.offsetHeight > 0);
    if (playingVideo) {
      if (playlistHost) { playlistHost.remove(); playlistHost = null; }
      return;
    }
    if (playlistHost && document.documentElement.contains(playlistHost)) return;

    playlistHost = document.createElement('div');
    playlistHost.style.cssText = 'position:fixed;top:60px;right:20px;z-index:2147483647;pointer-events:auto';
    const shadow = playlistHost.attachShadow({mode:'closed'});
    shadow.innerHTML = '<style>:host{font:12px -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;color:#f0f6fc}.btn{font:inherit;font-size:12px;font-weight:600;background:rgba(13,17,23,0.92);backdrop-filter:blur(12px);-webkit-backdrop-filter:blur(12px);color:#f0f6fc;border:1px solid rgba(0,229,255,0.4);border-radius:6px;cursor:pointer;height:32px;padding:0 14px;display:inline-flex;align-items:center;gap:6px;box-shadow:0 4px 14px rgba(0,0,0,0.6);transition:all .15s ease}.btn:hover{background:rgba(22,27,34,0.98);border-color:#00e5ff;color:#00e5ff;box-shadow:0 0 12px rgba(0,229,255,0.4)}</style><button class="btn" type="button">⚡ Download playlist' + (pl.count ? ' (' + pl.count + ')' : '') + '</button>';
    const btn = shadow.querySelector('.btn');
    btn.onclick = async (e) => {
      e.preventDefault(); e.stopPropagation();
      btn.disabled = true;
      btn.textContent = 'Opening DownloadForge…';
      try {
        await send({action: 'playlist', url: pl.url});
      } catch (err) {}
      btn.disabled = false;
      btn.textContent = '⚡ Download playlist' + (pl.count ? ' (' + pl.count + ')' : '');
    };
    document.documentElement.appendChild(playlistHost);
  }

  function attachMedia(video, isImage = false) {
    if (seen.has(video)) return;
    const initialSrc = video.currentSrc || video.src || '';
    if (!isImage && /tiktok_web_login_static/i.test(initialSrc)) return;
    seen.add(video);
    const host = document.createElement('div');
    host.style.cssText = 'position:fixed;z-index:2147483647;display:none;pointer-events:auto';
    const shadow = host.attachShadow({mode:'closed'});
    shadow.innerHTML = '<style>:host{font:12px -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif;color:#f0f6fc}.bar{display:flex;justify-content:flex-end;align-items:stretch;filter:drop-shadow(0 4px 14px rgba(0,0,0,0.6))}.download,.dismiss{font:inherit;font-size:12px;font-weight:600;background:rgba(13,17,23,0.92);backdrop-filter:blur(12px);-webkit-backdrop-filter:blur(12px);color:#f0f6fc;border:1px solid rgba(0,229,255,0.4);cursor:pointer;height:28px;transition:all .15s ease}.download{border-radius:6px 0 0 6px;padding:0 12px;display:inline-flex;align-items:center;gap:5px}.download:hover{background:rgba(22,27,34,0.98);border-color:#00e5ff;color:#00e5ff;box-shadow:0 0 12px rgba(0,229,255,0.4)}.download:disabled{opacity:.5;cursor:not-allowed}.dismiss{width:26px;padding:0;border-left:0;border-radius:0 6px 6px 0;font-size:15px;line-height:26px;color:#8b949e}.dismiss:hover{background:rgba(22,27,34,0.98);border-color:#ff7b72;color:#ff7b72}.chooser{position:fixed;background:rgba(13,17,23,0.96);backdrop-filter:blur(16px);color:#f0f6fc;padding:6px;border:1px solid rgba(0,229,255,0.45);border-radius:8px;width:min(420px,calc(100vw - 12px));box-shadow:0 8px 30px rgba(0,0,0,0.7),0 0 16px rgba(0,229,255,0.25);max-height:min(340px,55vh);overflow:auto}.chooser p{margin:4px 6px 8px;font-size:11px;font-weight:700;text-transform:uppercase;letter-spacing:.6px;color:#00e5ff}.row{display:block;width:100%;text-align:left;background:transparent;border:0;border-radius:4px;padding:6px 9px;font:12px inherit;color:#f0f6fc;cursor:pointer;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;transition:all .12s ease}.row:hover:not(:disabled),.row:focus-visible{background:rgba(0,229,255,0.16);color:#00e5ff;outline:none}.row:disabled{color:#484f58}</style><div class="bar"><button class="download" type="button">⚡ DownloadForge ▾</button><button class="dismiss" type="button" title="Hide DownloadForge panel" aria-label="Hide DownloadForge panel">×</button></div>';
    const button = shadow.querySelector('.download');
    const dismiss = shadow.querySelector('.dismiss');
    const record = {video, host, shadow, dismissed:false}; records.add(record);
    resizeObserver.observe(video);
    document.documentElement.appendChild(host);
    const report = () => {
      const urls = isImage
        ? [video.currentSrc, video.src].map(direct).filter(Boolean)
        : [video.currentSrc, video.src, ...Array.from(video.querySelectorAll('source'), source => source.src)].map(direct).filter(Boolean).filter(u => !/tiktok_web_login_static/i.test(u));
      if (urls.length) send({action:'remember', items: urls.map(url => ({url, title:document.title}))}).catch(() => {});
    };
    if (!isImage) {
      video.addEventListener('loadedmetadata', report, {signal:listeners.signal});
      record.sourceObserver=new MutationObserver(report);
      record.sourceObserver.observe(video,{attributes:true,attributeFilter:['src'],subtree:true,childList:true});
    } else {
      video.addEventListener('load', report, {signal:listeners.signal});
    }
    report();if(stopped)return;
    dismiss.addEventListener('click',event=>{
      event.preventDefault();event.stopPropagation();
      record.dismissed=true;
      shadow.querySelector('.chooser')?.remove();
      host.style.display='none';
    });
    button.addEventListener('click', async event => {
      event.preventDefault(); event.stopPropagation();
      const url = direct(video.currentSrc || video.src || (!isImage ? video.querySelector('source')?.src : ''));
      {
        const old = shadow.querySelector('.chooser'); if(old) { old.remove(); position(); return; }
        closeChoosers(record);
        const chooser=document.createElement('div'); chooser.className='chooser';
        const hint=document.createElement('p'); hint.textContent=isImage ? 'Checking available media items…' : 'Checking available video formats…';
        chooser.append(hint); shadow.append(chooser); position();
        try {
          const result=await send({action:'listForFrame'});
          if(!result?.ok)throw new Error(result?.error||'Could not list media formats.');
          hint.textContent='Choose a format to download';
          let candidates=result?.items||[];
          const ttItems = !isImage ? await inspectTikTok(video).catch(() => null) : null;
          const igItems = await inspectInstagram(video).catch(() => null);
          const fbItems = !isImage ? await inspectFacebook(video).catch(() => null) : null;
          const directSiteItems = ttItems || igItems || fbItems;
          if (directSiteItems) candidates = directSiteItems;
          const youtube=/(^|\.)youtube\.com$/.test(location.hostname);
          if (!directSiteItems && !youtube && url && !/tiktok_web_login_static/i.test(url) && !candidates.some(item => item.url === url)) {
            candidates.unshift({ url, title: document.title });
          }
          if (!candidates.length) { hint.textContent=result.notice || (youtube?'Play the video briefly, then reopen this menu. No complete video with audio has been captured yet.':'No direct media links detected. Play the video and try again.'); return; }
          const poster = !isImage ? (video.poster || video.getAttribute('poster') || video.closest('article, [role="presentation"]')?.querySelector('img')?.src) : (video.currentSrc || video.src);
          const choices=directSiteItems||globalThis.mediaChoices(candidates,{
            url,
            poster,
            title: document.title,
          });
          if(!choices.length){hint.textContent='No complete formats detected for this media yet.';return;}
          const pl = !isImage ? playlistInfo() : null;
          if (pl) {
            const plRow = document.createElement('button');
            plRow.className = 'row';
            plRow.type = 'button';
            plRow.style.color = '#00e5ff';
            plRow.style.fontWeight = 'bold';
            plRow.style.borderBottom = '1px solid rgba(0,229,255,0.2)';
            plRow.style.marginBottom = '4px';
            plRow.textContent = pl.count ? `📥 Download playlist (${pl.count})` : '📥 Download playlist';
            plRow.onclick = async event => {
              event.preventDefault(); event.stopPropagation(); plRow.disabled = true;
              hint.textContent = 'Opening playlist in DownloadForge…';
              try {
                const response = await send({action: 'playlist', url: pl.url});
                globalThis.awesomeMenuResult(response, {
                  accepted: () => { chooser.remove(); position(); },
                  rejected: message => { hint.textContent = friendlyError(message); }
                });
              } catch(error) { hint.textContent = friendlyError(error.message); }
              plRow.disabled = false;
            };
            chooser.append(plRow);
          }
          choices.forEach((item,index)=>{
            const row=document.createElement('button');row.className='row';row.type='button';row.disabled=item.unsupported;
            row.title=item.reason||'';
            const format=item.format||(/\.m3u8(?:[?#]|$)/i.test(item.url)?'HLS':/\.(mp4|webm|mp3|m4a|mov|jpg|jpeg|png|webp)(?:[?#]|$)/i.exec(item.url)?.[1]?.toUpperCase()||'Media');
            const title = item.title || (item.asset ? `Video ${item.asset}` : document.title || 'Media');
            row.textContent = `${index+1}. ${item.quality || format} · ${format} · ${item.audioState}${item.bitrate ? ' · '+Math.round(item.bitrate/1000)+' kbps' : ''}${item.size ? ' · '+(item.size/1048576).toFixed(1)+' MB' : ''} — ${title}`;
            row.onclick=async event=>{
              event.preventDefault();event.stopPropagation();row.disabled=true;
              hint.textContent='Opening download options…';
              try{
                const filename = item.filename || `${(item.title || 'media').replace(/[\\/:*?"<>|]/g, ' ').replace(/\s+/g, ' ').trim()}.${item.outputFormat || (item.audioState === 'Audio only' ? 'm4a' : 'mp4')}`;
                const response=await send({action:'download',item:{...item,filename,referer:location.href,startNow:false}});
                globalThis.awesomeMenuResult(response,{
                  accepted:()=>{chooser.remove();position();},
                  rejected:message=>{hint.textContent=friendlyError(message);}
                });
              }catch(error){hint.textContent=friendlyError(error.message);}
              row.disabled=!!item.unsupported;
            };chooser.append(row);
          });
          const hideRow=document.createElement('button');
          hideRow.className='row';hideRow.type='button';
          hideRow.style.color='#8b949e';hideRow.style.borderTop='1px solid rgba(255,255,255,0.1)';hideRow.style.marginTop='4px';
          hideRow.textContent='🚫 Hide DownloadForge panel on this site';
          hideRow.onclick=event=>{
            event.preventDefault();event.stopPropagation();
            siteDisabled=true;
            try {
              Promise.resolve(api.storage.local.get('hidden_sites')).then(data=>{
                const current = Array.isArray(data?.hidden_sites) ? data.hidden_sites : [];
                return api.storage.local.set({hidden_sites: Array.from(new Set([...current, location.hostname]))});
              }).catch(()=>{});
            } catch {}
            for(const rec of records){rec.host.style.display='none';}
          };
          chooser.append(hideRow);
          position();
        } catch(error) {hint.textContent=error.message;}
        return;
      }
    });
  }

  function scan() {
    pending = false;
    if(!connected())return;
    ensureInstagramPage();
    ensureFacebookPage();
    ensurePlaylistButton();
    for (const video of document.querySelectorAll('video')) {
      attachMedia(video, false);
    }
    if (/(^|\.)instagram\.com$/.test(location.hostname)) {
      const containers = document.querySelectorAll('article, main, [role="main"]');
      for (const container of containers) {
        if (container.querySelector('video')) continue;
        const imgs = container.querySelectorAll('img[src*="cdninstagram.com"], img[src*="fbcdn.net"], div._aagv img, div[role="button"] img');
        for (const img of imgs) {
          if (seen.has(img)) break;
          const rect = img.getBoundingClientRect();
          if (rect.width > 120 && rect.height > 120) {
            attachMedia(img, true);
            break;
          }
        }
      }
    }
    position();
  }
  function friendlyError(message) { return /native messaging host not found/i.test(message || '') ? 'Browser cannot find the desktop connector. Please ensure DownloadForge is running and native messaging is registered. Details: '+message : message; }
  function closeChoosers(except) {
    for(const record of records){
      if(record===except)continue;
      if(record.shadow.querySelector('.chooser'))record.shadow.querySelector('.chooser').remove();
    }
    position();
  }
  function position() {
    if(!connected())return;
    for (const record of records) {
      if (!record.video.isConnected) { resizeObserver.unobserve(record.video); record.sourceObserver.disconnect(); record.host.remove(); records.delete(record); continue; }
      const fullscreen=document.fullscreenElement;
      const parent=fullscreen && fullscreen !== record.video && fullscreen.contains(record.video) ? fullscreen : document.documentElement;
      if(record.host.parentNode !== parent) parent.appendChild(record.host);
      const rect = record.video.getBoundingClientRect();
      const visible = !siteDisabled && !scrolling && !record.dismissed && !/tiktok_web_login_static/i.test(record.video.currentSrc || record.video.src || '') && rect.width > 100 && rect.height > 60 && rect.top >= 0 && rect.top < innerHeight-30 && rect.right > 0 && rect.left < innerWidth;
      record.host.style.display = visible ? 'block' : 'none';
      if(!visible)continue;
      const width = record.host.offsetWidth || 180, height = record.host.offsetHeight || 27;
      const above = rect.top >= height + 6;
      record.host.style.top = `${Math.max(5, Math.min(innerHeight - height - 5,above ? rect.top-height-4 : rect.top+4))}px`;
      record.host.style.left = `${Math.max(5, Math.min(innerWidth - width - 5, rect.right - width - 8))}px`;
      const chooser=record.shadow.querySelector('.chooser');
      if(chooser){
        const chooserWidth=Math.min(410,innerWidth-10), chooserHeight=Math.min(chooser.scrollHeight||330,Math.min(330,innerHeight*.55));
        const hostRect=record.host.getBoundingClientRect();
        chooser.style.left=`${Math.max(5,Math.min(innerWidth-chooserWidth-5,hostRect.right-chooserWidth))}px`;
        const below=hostRect.bottom+4, aboveMenu=hostRect.top-chooserHeight-4;
        chooser.style.top=`${below+chooserHeight<=innerHeight-5?below:Math.max(5,aboveMenu)}px`;
      }
    }
  }
  mutationObserver=new MutationObserver(() => { if (!stopped && !pending) { pending = true; scanFrame=requestAnimationFrame(scan); } });
  mutationObserver.observe(document.documentElement, {subtree:true, childList:true});
  document.addEventListener('pointerdown',event=>{
    const path=event.composedPath();
    const inside=[...records].find(record=>path.includes(record.host));
    if(!inside)closeChoosers();
  },{capture:true,signal:listeners.signal});
  document.addEventListener('keydown',event=>{if(event.key==='Escape')closeChoosers();},{capture:true,signal:listeners.signal});
  function onScroll(event) {
    // Scrolling the quality list itself must remain usable.
    if(event?.composedPath?.().some(node=>[...records].some(record=>node===record.host)))return;
    scrolling=true;closeChoosers();clearTimeout(scrollTimer);
    scrollTimer=setTimeout(()=>{scrolling=false;position();},140);
  }
  addEventListener('scroll', onScroll, {capture:true,signal:listeners.signal}); addEventListener('resize', position, {signal:listeners.signal}); document.addEventListener('fullscreenchange',position,{signal:listeners.signal});
  function onMessage(message, sender, respond) {
    if (!connected() || sender.id !== api.runtime.id || message.action !== 'collectLinks') return;
    const items = Array.from(document.querySelectorAll('a[href]')).slice(0, 1000).map(a => ({url:direct(a.href), title:a.textContent.trim()})).filter(item => item.url);
    send({action:'remember', items:items.slice(0, 100)}).catch(()=>{});
    send({action:'batch_links', links:items.slice(0, 500)}).then(respond,error=>{try{respond({ok:false,error:error.message});}catch{}}).catch(()=>{});
    return true;
  }
  api.runtime.onMessage.addListener(onMessage);
  document.addEventListener('click', event => {
    // isTrusted: a page script cannot fake an Alt-click to keep its downloads away from DownloadForge.
    if (event.altKey && event.isTrusted) {
      send({action: 'bypassNext'}).catch(() => {});
    }
  }, {capture: true, signal: listeners.signal});
  scan();
})();
