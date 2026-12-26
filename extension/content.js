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
  // Phase 13 (P13-4): the extension's switches from the popup and the options page: the theme
  // (System / Dark / Light) and whether the floating button shows at all.
  let prefs = {};
  const prefsLoaded = (async () => {
    try { const data = await api.storage.local.get('prefs'); prefs = data?.prefs && typeof data.prefs === 'object' ? data.prefs : {}; } catch {}
  })();
  const buttonsOn = () => prefs.show_button !== false;
  function applyTheme(host) {
    const theme = prefs.theme;
    if (theme === 'dark' || theme === 'light') host.setAttribute?.('data-theme', theme);
    else host.removeAttribute?.('data-theme'); // System: the tokens follow the OS
  }
  // The page cannot style the host: everything is reset with !important (an inline !important
  // beats any page rule), and all the look lives inside the closed Shadow DOM.
  const HOST_CSS = 'all:initial !important;position:fixed !important;z-index:2147483647 !important;pointer-events:auto !important;display:none !important';
  // `all:initial !important` on the host also beats plain inline values, so these are important too.
  function hostStyle(host, prop, value) {
    host.style[prop] = value;
    host.style.setProperty?.(prop, value, 'important');
  }
  function showHost(host, on) { hostStyle(host, 'display', on ? 'block' : 'none'); }
  const ICON_DOWNLOAD = '<svg class="icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11M7 11l5 5 5-5M5 20h14"/></svg>';
  // Boards "Browser" and "BrowserStates", drawn from the design tokens (theme-tokens.js).
  const BUTTON_CSS = ':host{all:initial;font-family:var(--df-font-text);color:var(--df-text)}*{box-sizing:border-box}'
    + '.bar{display:flex;align-items:center;justify-content:flex-end;gap:6px;filter:drop-shadow(0 6px 18px rgba(0,0,0,.35))}'
    + '.download{all:unset;box-sizing:border-box;cursor:pointer;height:44px;padding:0 18px 0 12px;border-radius:16px;display:inline-flex;align-items:center;gap:10px;font:600 14px var(--df-font-text);white-space:nowrap;background:var(--df-primary);color:var(--df-on-primary);border:1px solid var(--df-primary)}'
    + '.download:focus-visible,.dismiss:focus-visible,.row:focus-visible{outline:2px solid var(--df-active);outline-offset:2px}'
    + '.download[data-state="finding"]{background:var(--df-raised);color:var(--df-text);border-color:var(--df-border);cursor:progress}'
    + '.download[data-state="sent"]{background:var(--df-success-bg);color:var(--df-success-text);border-color:var(--df-success-text)}'
    + '.download[data-state="error"]{background:var(--df-warning-bg);color:var(--df-warning-text);border-color:var(--df-warning-text)}'
    + '.icon{width:20px;height:20px;flex:none}'
    + '.dismiss{all:unset;box-sizing:border-box;cursor:pointer;width:32px;height:32px;border-radius:12px;display:inline-flex;align-items:center;justify-content:center;background:var(--df-surface);color:var(--df-muted);border:1px solid var(--df-border);font:16px/1 var(--df-font-text)}'
    + '.dismiss:hover{color:var(--df-danger-text);border-color:var(--df-danger-text)}'
    + '.chooser{position:fixed;width:min(340px,calc(100vw - 12px));max-height:min(380px,60vh);overflow:auto;padding:8px;border-radius:16px;background:var(--df-surface);border:1px solid var(--df-border);box-shadow:0 18px 50px rgba(0,0,0,.45);color:var(--df-text)}'
    + '.caption{margin:0;padding:8px 10px 6px;font:500 11px var(--df-font-mono);letter-spacing:.08em;text-transform:uppercase;color:var(--df-muted)}'
    + '.message{margin:0;padding:8px 10px;font:13px/1.45 var(--df-font-text);color:var(--df-muted)}.message:empty{display:none}'
    + '.row{all:unset;box-sizing:border-box;cursor:pointer;width:100%;min-height:48px;padding:6px 10px;border-radius:12px;display:flex;align-items:center;gap:10px;color:var(--df-text);font:14px var(--df-font-text)}'
    + '.row:hover:not(:disabled){background:var(--df-raised)}.row:disabled{color:var(--df-muted);cursor:not-allowed}'
    + '.q{min-width:56px;font-weight:600}.note{flex:1;min-width:0;color:var(--df-muted);font-size:12px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.size{font:500 12px var(--df-font-mono)}'
    + '.row.playlist{color:var(--df-active);font-weight:600}.row.hide{color:var(--df-muted);font-size:13px;min-height:40px;margin-top:6px;border-top:1px solid var(--df-border);border-radius:0 0 12px 12px}';
  const shadowStyle = () => `<style>${BUTTON_CSS}${globalThis.DF_THEME_CSS || ''}</style>`;
  const BUTTON_TEXT = {finding: 'Finding qualities…', sent: 'Added to DownloadForge', error: 'Open DownloadForge first'};
  const appMissing = message => /native messaging host not found|not running|disconnected|could not establish connection|not installed/i.test(message || '');
  function sizeText(bytes) {
    if (!bytes) return '';
    if (bytes >= 1073741824) return `${(bytes / 1073741824).toFixed(1)} GB`;
    if (bytes >= 1048576) return `${Math.round(bytes / 1048576)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }
  try {
    api.storage.onChanged?.addListener((changes, area) => {
      if (area !== 'local' || !changes.prefs) return;
      prefs = changes.prefs.newValue && typeof changes.prefs.newValue === 'object' ? changes.prefs.newValue : {};
      for (const record of records) applyTheme(record.host);
      if (playlistHost) applyTheme(playlistHost);
      if (!buttonsOn() && playlistHost) { playlistHost.remove(); playlistHost = null; }
      if (buttonsOn()) scan();
      position();
    });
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
      }, 7000); // the page helper may load a photo post's music from the post info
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
      // Author/caption come from the page helper (facebook-page.js), which drops generic tab titles.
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
    if (!pl || siteDisabled || !buttonsOn()) {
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
    playlistHost.style.cssText = HOST_CSS.replace('display:none !important', 'top:60px !important;right:20px !important;display:block !important');
    applyTheme(playlistHost);
    const shadow = playlistHost.attachShadow({mode:'closed'});
    const label = 'Download playlist' + (pl.count ? ' (' + pl.count + ')' : '');
    shadow.innerHTML = shadowStyle() + '<div class="bar"><button class="download" type="button" data-state="ready">' + ICON_DOWNLOAD + '<span class="label">' + label + '</span></button></div>';
    const btn = shadow.querySelector('.download');
    const btnLabel = shadow.querySelector('.label') || {};
    btn.onclick = async (e) => {
      e.preventDefault(); e.stopPropagation();
      btn.disabled = true;
      if (btn.dataset) btn.dataset.state = 'finding';
      btnLabel.textContent = 'Opening DownloadForge…';
      let ok = false;
      try { ok = !!(await send({action: 'playlist', url: pl.url}))?.ok; } catch (err) {}
      btn.disabled = false;
      if (btn.dataset) btn.dataset.state = ok ? 'sent' : 'ready';
      btnLabel.textContent = ok ? BUTTON_TEXT.sent : label;
      if (ok) setTimeout(() => { if (btn.dataset) btn.dataset.state = 'ready'; btnLabel.textContent = label; }, 3000);
    };
    document.documentElement.appendChild(playlistHost);
  }

  function attachMedia(video, isImage = false) {
    if (seen.has(video) || !buttonsOn()) return;
    const initialSrc = video.currentSrc || video.src || '';
    if (!isImage && /tiktok_web_login_static/i.test(initialSrc)) return;
    seen.add(video);
    const host = document.createElement('div');
    host.style.cssText = HOST_CSS;
    applyTheme(host);
    const shadow = host.attachShadow({mode:'closed'});
    shadow.innerHTML = shadowStyle() + '<div class="bar"><button class="download" type="button" data-state="ready">' + ICON_DOWNLOAD
      + '<span class="label"></span></button><button class="dismiss" type="button" title="Hide this button" aria-label="Hide this button">×</button></div>';
    const button = shadow.querySelector('.download');
    const buttonLabel = shadow.querySelector('.label');
    const dismiss = shadow.querySelector('.dismiss');
    // ready | finding | sent | error (board "BrowserStates"); sent and error go back to ready.
    let stateTimer;
    const setState = state => {
      clearTimeout(stateTimer);
      if (button.dataset) button.dataset.state = state;
      if (buttonLabel) buttonLabel.textContent = BUTTON_TEXT[state] || (isImage ? 'Download this media' : 'Download this video');
      button.disabled = state === 'finding';
      if (state === 'sent' || state === 'error') stateTimer = setTimeout(() => setState('ready'), 3000);
    };
    setState('ready');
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
      showHost(host, false);
    });
    button.addEventListener('click', async event => {
      event.preventDefault(); event.stopPropagation();
      const url = direct(video.currentSrc || video.src || (!isImage ? video.querySelector('source')?.src : ''));
      {
        const old = shadow.querySelector('.chooser'); if(old) { old.remove(); position(); return; }
        closeChoosers(record);
        const chooser=document.createElement('div'); chooser.className='chooser';
        const caption=document.createElement('p'); caption.className='caption';
        const hint=document.createElement('p'); hint.className='message'; hint.textContent=BUTTON_TEXT.finding;
        chooser.append(caption, hint); shadow.append(chooser); position();
        setState('finding');
        try {
          const result=await send({action:'listForFrame'});
          if(!result?.ok)throw new Error(result?.error||'Could not list media formats.');
          setState('ready');
          caption.textContent=isImage ? 'Choose an item' : 'Choose quality';
          hint.textContent='';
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
            plRow.className = 'row playlist';
            plRow.type = 'button';
            plRow.textContent = pl.count ? `Download playlist (${pl.count})` : 'Download playlist';
            plRow.onclick = async event => {
              event.preventDefault(); event.stopPropagation(); plRow.disabled = true;
              hint.textContent = 'Opening playlist in DownloadForge…';
              try {
                const response = await send({action: 'playlist', url: pl.url});
                globalThis.awesomeMenuResult(response, {
                  accepted: () => { chooser.remove(); setState('sent'); position(); },
                  rejected: message => { hint.textContent = friendlyError(message); if (appMissing(message)) setState('error'); }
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
            // Board "Browser": quality | what it is | size; the title in the tooltip.
            const q=document.createElement('span'); q.className='q'; q.textContent=item.quality || format;
            const note=document.createElement('span'); note.className='note';
            note.textContent=[format, item.audioState, item.bitrate ? Math.round(item.bitrate/1000)+' kbps' : ''].filter(Boolean).join(' · ');
            const size=document.createElement('span'); size.className='size'; size.textContent=sizeText(item.size);
            row.append(q, note, size);
            row.title=[`${index+1}. ${title}`, item.reason].filter(Boolean).join(' — ');
            row.onclick=async event=>{
              event.preventDefault();event.stopPropagation();row.disabled=true;
              hint.textContent='Opening download options…';
              try{
                const filename = item.filename || `${(item.title || 'media').replace(/[\\/:*?"<>|]/g, ' ').replace(/\s+/g, ' ').trim()}.${item.outputFormat || (item.audioState === 'Audio only' ? 'm4a' : 'mp4')}`;
                const response=await send({action:'download',item:{...item,filename,referer:location.href,startNow:false}});
                globalThis.awesomeMenuResult(response,{
                  accepted:()=>{chooser.remove();setState('sent');position();},
                  rejected:message=>{hint.textContent=friendlyError(message);if(appMissing(message))setState('error');}
                });
              }catch(error){hint.textContent=friendlyError(error.message);if(appMissing(error.message))setState('error');}
              row.disabled=!!item.unsupported;
            };chooser.append(row);
          });
          const hideRow=document.createElement('button');
          hideRow.className='row hide';hideRow.type='button';
          hideRow.textContent='Hide the button on this site';
          hideRow.onclick=event=>{
            event.preventDefault();event.stopPropagation();
            siteDisabled=true;
            try {
              Promise.resolve(api.storage.local.get('hidden_sites')).then(data=>{
                const current = Array.isArray(data?.hidden_sites) ? data.hidden_sites : [];
                return api.storage.local.set({hidden_sites: Array.from(new Set([...current, location.hostname]))});
              }).catch(()=>{});
            } catch {}
            for(const rec of records){showHost(rec.host,false);}
          };
          chooser.append(hideRow);
          position();
        } catch(error) {
          hint.textContent=friendlyError(error.message);
          setState(appMissing(error.message) ? 'error' : 'ready');
        }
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
      const visible = buttonsOn() && !siteDisabled && !scrolling && !record.dismissed && !/tiktok_web_login_static/i.test(record.video.currentSrc || record.video.src || '') && rect.width > 100 && rect.height > 60 && rect.top >= 0 && rect.top < innerHeight-30 && rect.right > 0 && rect.left < innerWidth;
      showHost(record.host, visible);
      if(!visible)continue;
      const width = record.host.offsetWidth || 180, height = record.host.offsetHeight || 27;
      const above = rect.top >= height + 6;
      hostStyle(record.host, 'top', `${Math.max(5, Math.min(innerHeight - height - 5,above ? rect.top-height-4 : rect.top+4))}px`);
      hostStyle(record.host, 'left', `${Math.max(5, Math.min(innerWidth - width - 5, rect.right - width - 8))}px`);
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
      const url = event.target?.closest?.('a[href]')?.href?.split('#')[0];
      send({action: 'bypassNext', url}).catch(() => {});
    }
  }, {capture: true, signal: listeners.signal});
  scan();
  // The stored switches arrive a moment later: theme the buttons and hide them if turned off.
  prefsLoaded.then(() => {
    for (const record of records) applyTheme(record.host);
    if (playlistHost) applyTheme(playlistHost);
    if (!buttonsOn() && playlistHost) { playlistHost.remove(); playlistHost = null; }
    position();
  });
})();
