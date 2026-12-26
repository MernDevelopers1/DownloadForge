let cachedRules = null;
let lastRulesFetch = 0;
// A trusted Alt-click reported by the page; it exempts only the next download, within 3 s.
const altBypasses = new Map();

function consumeAltClick(item) {
  const now = Date.now();
  const knownTab = Number.isInteger(item.tabId) && item.tabId >= 0;
  for (const [tab, click] of altBypasses) {
    if (click.until <= now) {
      altBypasses.delete(tab);
      continue;
    }
    if (knownTab && tab !== item.tabId) continue;
    // Chromium may omit tabId. In that case require the original link URL.
    if (!knownTab && !click.url) continue;
    if (click.url && click.url !== item.url && click.url !== item.finalUrl) continue;
    altBypasses.delete(tab);
    return true;
  }
  return false;
}

function parseRules(raw) {
  if (!raw || typeof raw !== 'object') {
    return {
      browser_integration: true,
      monitored_extensions: new Set(['3GP','7Z','AAC','ACE','AIF','ARJ','ASF','AVI','BIN','BZ2','EXE','GZ','GZIP','IMG','ISO','LZH','M4A','M4V','MKV','MOV','MP3','MP4','MPA','MPE','MPEG','MPG','MSI','MSU','OGG','OGV','PDF','PLJ','PPS','PPT','PPTX','QT','R0*','R1*','RA','RAR','RM','RMVB','SEA','SIT','SITX','TAR','TIF','TIFF','TS','WAV','WMA','WMV','Z','ZIP']),
      min_size_bytes: 0,
      excluded_sites: []
    };
  }
  const monitored = new Set(
    String(raw.monitored_extensions || '')
      .toUpperCase()
      .split(/\s+/)
      .map(s => s.trim())
      .filter(Boolean)
  );
  const excluded = String(raw.excluded_sites || '')
    .toLowerCase()
    .split(/\s+/)
    .map(s => s.trim())
    .filter(Boolean);

  return {
    browser_integration: raw.browser_integration !== false,
    monitored_extensions: monitored,
    min_size_bytes: Number(raw.min_size_bytes) || 0,
    excluded_sites: excluded
  };
}

// Phase 13 (P13-4): the extension's own switches (storage.local `prefs`, set in the popup and the
// options page) on top of the desktop's rules: capture off, and sites the extension ignores.
async function extensionPrefs() {
  try {
    const {prefs} = await api.storage.local.get('prefs');
    return prefs && typeof prefs === 'object' ? prefs : {};
  } catch { return {}; }
}

function withPrefs(rules, prefs) {
  const ignored = (Array.isArray(prefs.ignored_sites) ? prefs.ignored_sites : [])
    .map(site => String(site).trim().toLowerCase()).filter(Boolean);
  return {...rules, browser_integration: rules.browser_integration && prefs.capture_enabled !== false,
          excluded_sites: [...(rules.excluded_sites || []), ...ignored]};
}

async function desktopRules() {
  const now = Date.now();
  if (cachedRules && now - lastRulesFetch < 10000) {
    return cachedRules;
  }
  try {
    const res = await nativeSend({action: 'rules'});
    if (res?.ok && res.rules) {
      cachedRules = parseRules(res.rules);
      lastRulesFetch = now;
      return cachedRules;
    }
  } catch {}
  if (!cachedRules) {
    cachedRules = parseRules(null);
  }
  return cachedRules;
}

async function getRules() {
  return withPrefs(await desktopRules(), await extensionPrefs());
}

function matchHostPattern(hostname, pattern) {
  const host = hostname.toLowerCase();
  const pat = pattern.toLowerCase();
  if (pat.startsWith('*.')) {
    const root = pat.slice(2);
    return host === root || host.endsWith('.' + root);
  }
  return host === pat;
}

const MIME_TO_EXT = {
  'application/zip': 'ZIP',
  'application/x-zip-compressed': 'ZIP',
  'application/x-rar-compressed': 'RAR',
  'application/vnd.rar': 'RAR',
  'application/x-7z-compressed': '7Z',
  'application/x-tar': 'TAR',
  'application/gzip': 'GZ',
  'application/x-gzip': 'GZ',
  'application/x-bzip2': 'BZ2',
  'application/x-xz': 'XZ',
  'application/x-iso9660-image': 'ISO',
  'application/x-msdownload': 'EXE',
  'application/x-msdos-program': 'EXE',
  'application/vnd.microsoft.portable-executable': 'EXE',
  'application/x-msi': 'MSI',
  'application/pdf': 'PDF',
  'video/mp4': 'MP4',
  'video/x-matroska': 'MKV',
  'video/webm': 'WEBM',
  'video/quicktime': 'MOV',
  'video/x-msvideo': 'AVI',
  'audio/mpeg': 'MP3',
  'audio/mp3': 'MP3',
  'audio/flac': 'FLAC',
  'audio/wav': 'WAV',
  'audio/x-wav': 'WAV',
  'audio/aac': 'AAC',
  'audio/ogg': 'OGG',
};

const GENERIC_MIME = new Set(['', 'application/octet-stream', 'binary/octet-stream',
  'application/force-download', 'application/download', 'application/x-download']);

// P9-0 (P8-3): only a download whose name has no extension and whose type says nothing is
// probed with HEAD (a `/download?id=` link); anything else is decided as it is, with no extra
// request to the site.
function needsTypeProbe(item, url) {
  let pathname = '';
  try { pathname = new URL(url).pathname.toLowerCase(); } catch { return false; }
  const name = (item.filename || pathname.split('/').pop() || '').toLowerCase();
  if (/\.[a-z0-9_]+$/i.test(name)) return false;
  const mime = (item.mime || '').split(';')[0].trim().toLowerCase();
  return GENERIC_MIME.has(mime);
}

function shouldIntercept(item, rules, isAltBypass = false) {
  if (!rules || !rules.browser_integration) return false;
  if (isAltBypass) return false;

  const urlStr = item.finalUrl || item.url || '';
  let urlObj;
  try {
    urlObj = new URL(urlStr);
  } catch {
    return false;
  }

  // Check excluded sites
  if (rules.excluded_sites && rules.excluded_sites.length > 0) {
    for (const site of rules.excluded_sites) {
      if (matchHostPattern(urlObj.hostname, site)) {
        return false;
      }
    }
  }

  // Check minimum file size if known (> 0)
  const size = item.fileSize > 0 ? item.fileSize : item.totalBytes;
  if (size > 0 && rules.min_size_bytes > 0 && size < rules.min_size_bytes) {
    return false;
  }

  // Check monitored extensions (from filename or Content-Type / MIME)
  const pathname = urlObj.pathname.toLowerCase();
  const filename = (item.filename || pathname.split('/').pop() || '').toLowerCase();
  const match = filename.match(/\.([a-z0-9_*]+)(?:[?#]|$)/i);
  let ext = match ? match[1].toUpperCase() : null;
  if (!ext && item.mime) {
    const mimeClean = (item.mime || '').split(';')[0].trim().toLowerCase();
    ext = MIME_TO_EXT[mimeClean] || null;
  }
  if (!ext) return false;

  for (const monitored of rules.monitored_extensions) {
    if (monitored.endsWith('*')) {
      const prefix = monitored.slice(0, -1);
      if (ext.startsWith(prefix)) return true;
    } else if (ext === monitored) {
      return true;
    }
  }

  return false;
}

if (typeof globalThis !== 'undefined') {
  globalThis.parseRules = parseRules;
  globalThis.shouldIntercept = shouldIntercept;
}
if (typeof module !== 'undefined' && module.exports) {
  module.exports = { parseRules, shouldIntercept };
}
if(typeof importScripts==='function') importScripts('hls.js','youtube-media.js','media-choices.js');
const api = globalThis.browser || chrome;
const HOST = 'com.downloadforge.nativehost';
const COMPAT_HOST = 'com.awesome.downloader';
const CACHE_KEY = 'mediaByTab';
const SABR_KEY = 'sabrByTab';
let serial = Promise.resolve();
// Credentials stay in worker memory and are used only for the selected observed URL.
const requestContext = new Map();
const youtubePlayers=new Map(), youtubeObserved=new Map(), youtubeSabrObserved=new Map(), youtubeSabrSeed=new Map();
function rememberSabrCapture(tabId,seed){
  youtubeSabrObserved.set(tabId,seed);
  if(youtubeSabrObserved.size>50)youtubeSabrObserved.delete(youtubeSabrObserved.keys().next().value);
  updateSession(SABR_KEY,map=>{map[tabId]={url:seed.url,requestBody:seed.requestBody};}).catch(()=>{});
}
async function sabrCapture(tabId){
  const live=youtubeSabrObserved.get(tabId);
  if(live)return live;
  await serial;
  try{
    const data=await api.storage.session.get(SABR_KEY),stored=data[SABR_KEY]?.[tabId];
    if(stored&&typeof stored.url==='string'&&typeof stored.requestBody==='string'){
      const capture={...stored,tabId};youtubeSabrObserved.set(tabId,capture);return capture;
    }
  }catch{}
}
function clearSabrCapture(tabId){
  youtubeSabrObserved.delete(tabId);
  for(const [id,seed] of youtubeSabrSeed)if(seed.tabId===tabId)youtubeSabrSeed.delete(id);
  updateSession(SABR_KEY,map=>{delete map[tabId];}).catch(()=>{});
}
function bytesBase64(bytes){let binary='';const view=new Uint8Array(bytes);for(let i=0;i<view.length;i+=8192)binary+=String.fromCharCode(...view.subarray(i,i+8192));return btoa(binary);}
api.webRequest.onBeforeRequest?.addListener(details=>{
  const url=globalThis.youtubeMedia?.sabrUrl(details.url), raw=details.requestBody?.raw;
  if(!url||details.tabId<0||!Array.isArray(raw)||!raw.length)return;
  let size=0;for(const part of raw){if(!part.bytes)return;size+=part.bytes.byteLength;}if(!size||size>262144)return;
  const bytes=new Uint8Array(size);let offset=0;for(const part of raw){bytes.set(new Uint8Array(part.bytes),offset);offset+=part.bytes.byteLength;}
  youtubeSabrSeed.set(details.requestId,{tabId:details.tabId,url,requestBody:bytesBase64(bytes)});
  if(youtubeSabrSeed.size>100)youtubeSabrSeed.delete(youtubeSabrSeed.keys().next().value);
},{urls:['https://*.googlevideo.com/videoplayback*','https://googlevideo.com/videoplayback*']},['requestBody']);
function rememberRequest(details) {
  if(details.tabId<0 || !httpUrl(details.url))return;
  let tab=requestContext.get(details.tabId);
  if(!tab){tab=new Map();requestContext.set(details.tabId,tab);if(requestContext.size>50)requestContext.delete(requestContext.keys().next().value);}
  const headers={};
  for(const h of details.requestHeaders||[]) {
    const name=h.name.toLowerCase();
    if(['cookie','authorization','user-agent','referer','origin'].includes(name)&&typeof h.value==='string'&&h.value.length<=16384&&!/[\r\n]/.test(h.value))headers[name]=h.value;
  }
  tab.set(details.url,headers);if(tab.size>100)tab.delete(tab.keys().next().value);
}
// Chromium (which now also defines `browser`) withholds Cookie and Referer unless extraHeaders is requested; Firefox has no such option.
api.webRequest.onBeforeSendHeaders?.addListener(rememberRequest,{urls:['http://*/*','https://*/*']},['requestHeaders',...(api.webRequest.OnBeforeSendHeadersOptions?.EXTRA_HEADERS?['extraHeaders']:[])]);
function httpUrl(value) {
  try { const u = new URL(value); return ['http:', 'https:'].includes(u.protocol) && !u.username && !u.password ? u.href : null; } catch { return null; }
}
function normalizeMediaUrl(value) {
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
function unsupported(url, mime = '') { return /\.mpd(?:[?#]|$)/i.test(url) || /dash\+xml/i.test(mime); }
function isFragment(url) { return /\.(m4s|ts|aac)(?:[?#]|$)/i.test(url) || /\/init[^/]*\.mp4(?:[?#]|$)/i.test(url) || /\bsidx\b/i.test(url); }
function isIgnoredAsset(url) { return /tiktok_web_login_static/i.test(url) || /\/obj\/tiktok_web_login_static\//i.test(url) || /login.*static.*\.mp4/i.test(url); }
const hlsSeen=new Map(); let hlsActive=0;
async function discoverHls(tabId,url) {
  if(tabId<0 || hlsActive>=8)return;
  let seen=hlsSeen.get(tabId);if(!seen){seen=new Set();hlsSeen.set(tabId,seen);if(hlsSeen.size>50)hlsSeen.delete(hlsSeen.keys().next().value);}
  if(seen.has(url)||seen.size>=20)return;seen.add(url);hlsActive++;
  const controller=new AbortController(),timer=setTimeout(()=>controller.abort(),10000);
  try {
    const response=await fetch(url,{signal:controller.signal,credentials:'omit'});
    if(!response.ok)throw new Error('Manifest fetch failed.');
    const reader=response.body.getReader();let size=0;const chunks=[];
    while(true){const {done,value}=await reader.read();if(done)break;size+=value.length;if(size>1048576){await reader.cancel();throw new Error('Manifest too large.');}chunks.push(value);}
    const bytes=new Uint8Array(size);let offset=0;for(const chunk of chunks){bytes.set(chunk,offset);offset+=chunk.length;}
    const variants=globalThis.parseHlsMaster(new TextDecoder().decode(bytes),response.url||url);
    let title='';try{title=(await api.tabs.get(tabId)).title||'';}catch{}
    if(hlsSeen.get(tabId)===seen)await remember(tabId,variants.map(item=>({...item,title})));
  } catch {} finally {clearTimeout(timer);hlsActive--;}
}
const PROTOCOL_VERSION = 2;

function validateBridgeMessage(payload) {
  if (!payload || typeof payload !== 'object') {
    throw new Error('Bridge message must be an object');
  }
  if (!payload.action || typeof payload.action !== 'string') {
    throw new Error('Bridge message requires a valid action');
  }
  if (payload.action === 'download') {
    // An inline DASH manifest (Facebook height rows) has no url of its own.
    const inlineDash = typeof payload.dashManifest === 'string' && payload.dashManifest.length > 0;
    if (typeof payload.url !== 'string' || (!payload.url && !inlineDash)) {
      throw new Error('Download message requires a string url');
    }
  } else if (payload.action === 'batch_links') {
    if (!Array.isArray(payload.links)) {
      throw new Error('BatchLinks message requires a links array');
    }
  } else if (payload.action === 'playlist') {
    if (!payload.url || typeof payload.url !== 'string') {
      throw new Error('Playlist message requires a string url');
    }
  }
}

function nativeSend(payload) {
  return new Promise((resolve, reject) => {
    try {
      validateBridgeMessage(payload);
    } catch (err) {
      return reject(err);
    }
    const message = { protocolVersion: PROTOCOL_VERSION, ...payload };
    const trySend = (targetHost) => {
      const handleResponse = (result) => {
        if (!result || typeof result !== 'object') {
          return reject(new Error('Invalid response from native host.'));
        }
        // A host that predates the protocol sends no version at all: that is a mismatch too.
        if (result.protocolVersion !== PROTOCOL_VERSION) {
          const host = result.protocolVersion === undefined ? 'older than v1' : `v${result.protocolVersion}`;
          const err = new Error(`Bridge protocol version mismatch: extension is v${PROTOCOL_VERSION}, native host is ${host}. Rebuild and re-register the bridge.`);
          return reject(err);
        }
        if (!result.ok) {
          return reject(new Error(result.error || 'DownloadForge rejected request.'));
        }
        resolve(result);
      };

      if (!globalThis.browser) {
        chrome.runtime.sendNativeMessage(targetHost, message, result => {
          if (chrome.runtime.lastError) {
            if (targetHost === HOST) return trySend(COMPAT_HOST);
            reject(new Error(chrome.runtime.lastError.message));
          } else {
            handleResponse(result);
          }
        });
      } else {
        browser.runtime.sendNativeMessage(targetHost, message)
          .then(handleResponse)
          .catch(err => {
            if (targetHost === HOST) return trySend(COMPAT_HOST);
            reject(err);
          });
      }
    };
    trySend(HOST);
  });
}
async function enqueue(item, tabId) {
  let sabr;
  if(item.sabrSelection){
    const player=youtubePlayers.get(tabId), selection=item.sabrSelection;
    const videoItag=selection.videoItag===undefined?undefined:Number(selection.videoItag), audioItag=Number(selection.audioItag);
    if(!player||!Number.isSafeInteger(audioItag)||audioItag<=0||videoItag!==undefined&&(!Number.isSafeInteger(videoItag)||videoItag<=0))throw new Error('The captured YouTube session expired. Reopen the menu.');
    const audio=player.formats.find(f=>f.itag===audioItag&&/^audio\/mp4/i.test(f.mimeType));
    const video=videoItag===undefined?undefined:player.formats.find(f=>f.itag===videoItag&&/^video\/mp4/i.test(f.mimeType));
    const captured=await sabrCapture(tabId);
    const serverAbrStreamingUrl=captured?.url||player.sabrUrl;
    if(!audio||videoItag!==undefined&&!video||!globalThis.youtubeMedia.sabrUrl(serverAbrStreamingUrl)||!player.ustreamerConfig)throw new Error('The captured YouTube SABR session is incomplete. Play the video briefly and reopen the menu.');
    // Native messaging is limited to 1 MiB. The desktop only needs the two
    // selected tracks, not every format advertised by YouTube's player.
    sabr={videoId:player.videoId,serverAbrStreamingUrl,videoPlaybackUstreamerConfig:player.ustreamerConfig,clientInfo:{clientName:player.clientName,clientVersion:player.clientVersion},formats:[video,audio].filter(Boolean),videoItag,audioItag,requestBody:captured?.requestBody};
  }
  const dashManifest = item.dashManifest || undefined;
  const baseUrl = httpUrl(item.baseUrl) || undefined;
  const rawUrl = sabr?.serverAbrStreamingUrl || item.url || (dashManifest ? (baseUrl || '') : '');
  const url = rawUrl ? httpUrl(normalizeMediaUrl(rawUrl)) : '';
  if (!url && !dashManifest) throw new Error('Only direct HTTP and HTTPS links are supported.');
  let requestHeaders = (tabId !== undefined && tabId !== null && tabId >= 0)
    ? (url ? (requestContext.get(tabId)?.get(url) || requestContext.get(tabId)?.get(rawUrl)) : undefined)
    : undefined;
  if (!requestHeaders && tabId >= 0) {
    const tabContext = requestContext.get(tabId);
    if (tabContext && tabContext.size > 0) {
      for (const [, headers] of tabContext) {
        if (headers && (headers.cookie || headers['user-agent'])) {
          requestHeaders = { ...headers };
          break;
        }
      }
    }
  }
  // Lookup across all tabs when tabId is missing (e.g. Chrome's DownloadItem has no tabId)
  if (!requestHeaders && (tabId === undefined || tabId === null || tabId < 0)) {
    for (const [, tabMap] of requestContext) {
      if (url && tabMap.has(url)) {
        requestHeaders = { ...tabMap.get(url) };
        break;
      }
      if (rawUrl && tabMap.has(rawUrl)) {
        requestHeaders = { ...tabMap.get(rawUrl) };
        break;
      }
    }
  }
  const ua = item.userAgent || (typeof navigator !== 'undefined' ? navigator.userAgent : '');
  if (ua) {
    if (!requestHeaders) requestHeaders = {};
    if (!requestHeaders['user-agent']) requestHeaders['user-agent'] = ua;
  }
  if ((!requestHeaders || !requestHeaders.cookie) && api.cookies?.getAll && url) {
    try {
      const cookies = await api.cookies.getAll({ url });
      if (Array.isArray(cookies) && cookies.length > 0) {
        const cookieHeader = cookies.map(c => `${c.name}=${c.value}`).join('; ');
        if (cookieHeader) {
          if (!requestHeaders) requestHeaders = {};
          requestHeaders.cookie = cookieHeader;
        }
      }
    } catch {}
  }
  let tabUrl = '';
  if (tabId >= 0 && typeof api.tabs?.get === 'function') {
    try {
      const tab = await api.tabs.get(tabId);
      tabUrl = tab?.url || '';
    } catch {}
  }
  const effectiveReferer = httpUrl(requestHeaders?.referer || item.referer || tabUrl) || undefined;
  if (effectiveReferer) {
    if (!requestHeaders) requestHeaders = {};
    if (!requestHeaders.referer) requestHeaders.referer = effectiveReferer;
    if (!requestHeaders.origin) {
      try { requestHeaders.origin = new URL(effectiveReferer).origin; } catch {}
    }
  }
  const dashHeight = dashManifest && Number.isInteger(item.dashHeight) && item.dashHeight >= 144 && item.dashHeight <= 4320 ? item.dashHeight : undefined;
  return nativeSend({action: 'download', url: url || '', dashManifest, dashHeight, baseUrl, youtubeFormat:item.youtubeFormat, sabr, startNow:item.startNow===true, audioUrl:httpUrl(item.audioUrl)||undefined, outputFormat:item.outputFormat, filename: item.filename, referer: effectiveReferer, requestHeaders});
}
function updateSession(key,change) {
  const next = serial.then(async () => {
    const data = await api.storage.session.get(key);
    const map = data[key] || {};
    await change(map);
    // Bound total tracked tabs as well as each tab's results.
    const keys = Object.keys(map);
    keys.slice(0, Math.max(0, keys.length - 50)).forEach(entry => delete map[entry]);
    await api.storage.session.set({[key]: map});
  });
  serial = next.catch(() => {});
  return next;
}
const updateCache=change=>updateSession(CACHE_KEY,change);
async function remember(tabId, items) {
  if (tabId < 0) return;
  await updateCache(map => {
    const prior = map[tabId] || [];
    for (const item of items.slice(0, 100)) {
      const rawUrl = httpUrl(item.url);
      if (!rawUrl) continue;
      const url = normalizeMediaUrl(rawUrl);
      if (isFragment(url) || isIgnoredAsset(url)) continue;
      const value={url, mime: String(item.mime || '').slice(0, 100), title: String(item.title || '').slice(0, 180), quality:String(item.quality||'').slice(0,40),bitrate:Number(item.bitrate)||0,format:String(item.format||'').slice(0,20),separateAudio:!!item.separateAudio,reason:String(item.reason||'').slice(0,180),unsupported: unsupported(url, item.mime)||!!item.unsupported};
      value.audioUrl=httpUrl(item.audioUrl)||undefined;
      value.codecs=String(item.codecs||'').slice(0,200);
      value.masterUrl=httpUrl(item.masterUrl)||undefined;
      const existing=prior.findIndex(v=>v.url===url);
      if(existing>=0){const previous=prior[existing];if(previous.format==='HLS'&&!item.format){if(value.title)previous.title=value.title;continue;}prior[existing]={...previous,...value,audioUrl:value.audioUrl||previous.audioUrl,codecs:value.codecs||previous.codecs,masterUrl:value.masterUrl||previous.masterUrl,title:value.title||previous.title,quality:value.quality||previous.quality,bitrate:value.bitrate||previous.bitrate,format:value.format||previous.format,separateAudio:value.separateAudio||previous.separateAudio,unsupported:value.unsupported||previous.unsupported,reason:value.reason||previous.reason};continue;}
      prior.push(value);
    }
    map[tabId] = prior.slice(-100);
  });
}
api.webRequest.onHeadersReceived.addListener(details => {
  const mime = details.responseHeaders?.find(h => h.name.toLowerCase() === 'content-type')?.value || '';
  const captured=globalThis.youtubeMedia?.mediaUrl(details.url);
  const capturedSabr=globalThis.youtubeMedia?.sabrUrl(details.url);
  if(capturedSabr && details.tabId>=0 && [200,206].includes(details.statusCode)){
    const seed=youtubeSabrSeed.get(details.requestId);
    if(seed?.tabId===details.tabId&&seed.url===capturedSabr)rememberSabrCapture(details.tabId,seed);
    youtubeSabrSeed.delete(details.requestId);
  }
  if(captured && details.tabId>=0 && [200,206].includes(details.statusCode) && /^(video|audio)\//i.test(mime)) {
    const urls=youtubeObserved.get(details.tabId)||[];
    if(!urls.includes(captured))urls.unshift(captured);
    youtubeObserved.set(details.tabId,urls.slice(0,100));
    if(youtubeObserved.size>50)youtubeObserved.delete(youtubeObserved.keys().next().value);
  }
  const isMeta = /(cdninstagram\.com|fbcdn\.net)/i.test(details.url);
  const cleanUrl = normalizeMediaUrl(details.url);
  const metaClass = globalThis.classifyMetaMedia ? globalThis.classifyMetaMedia(cleanUrl) : null;
  if ((details.type === 'media' || /^(video|audio)\//i.test(mime) || metaClass || isMeta || unsupported(details.url, mime)) && !isIgnoredAsset(details.url)) {
    const effectiveMime = metaClass?.type === 'audio' ? 'audio/mp4' : (metaClass?.type === 'video' ? 'video/mp4' : mime);
    const codecs = metaClass?.codecs || '';
    remember(details.tabId, [{url: cleanUrl, mime: effectiveMime, codecs}]).catch(() => {});
  }
  if(/\.m3u8(?:[?#]|$)/i.test(details.url)||/mpegurl/i.test(mime))discoverHls(details.tabId,details.url);
}, {urls: ['http://*/*', 'https://*/*']}, ['responseHeaders']);
api.tabs.onRemoved.addListener(tabId => {youtubePlayers.delete(tabId);youtubeObserved.delete(tabId);clearSabrCapture(tabId);requestContext.delete(tabId);hlsSeen.delete(tabId);updateCache(map => { delete map[tabId]; }).catch(() => {});});
api.tabs.onUpdated.addListener((tabId, change) => { if (change.status === 'loading') {youtubePlayers.delete(tabId);youtubeObserved.delete(tabId);clearSabrCapture(tabId);requestContext.delete(tabId);hlsSeen.delete(tabId);updateCache(map => { delete map[tabId]; }).catch(() => {});} });
api.runtime.onInstalled.addListener(async () => {
  try {
    await api.contextMenus.removeAll();
    api.contextMenus.create({id: 'downloadforge-link', title: 'Download with DownloadForge', contexts: ['link', 'video', 'audio']});
    api.contextMenus.create({id: 'downloadforge-page', title: 'Download all links on page', contexts: ['page']});
  } catch (error) { await api.storage.local.set({lastError: error.message}); }
});
api.contextMenus.onClicked.addListener(async (info, tab) => {
  try {
    if (info.menuItemId === 'downloadforge-page' || info.menuItemId === 'awesome-page') {
      await api.tabs.sendMessage(tab.id, {action: 'collectLinks'});
      await api.action.setBadgeText({tabId: tab.id, text: 'LINK'});
      return;
    }
    await enqueue({url: info.linkUrl || info.srcUrl, referer: tab?.url},tab?.id);
    await api.action.setBadgeText({tabId: tab.id, text: 'OK'});
  } catch (e) {
    await api.storage.local.set({lastError: e.message});
    if (tab?.id) await api.action.setBadgeText({tabId: tab.id, text: '!'});
  }
});
api.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.id !== api.runtime.id) return false;
  const task = async () => {
    if(message.action==='playerResponse' && sender.tab) {
      const page=new URL(sender.url || sender.tab.url || 'https://invalid.local');
      if(!['www.youtube.com','youtube.com','m.youtube.com'].includes(page.hostname))throw new Error('Invalid player source.');
      const data=message.data;
      if(!data || !Array.isArray(data.formats) || data.formats.length>150)throw new Error('Invalid player data.');
      const clean=globalThis.youtubeMedia.sanitizePlayer(data);
      if(clean){
        const previous=youtubePlayers.get(sender.tab.id);
        if(previous&&previous.videoId!==clean.videoId){clearSabrCapture(sender.tab.id);youtubeObserved.delete(sender.tab.id);}
        youtubePlayers.set(sender.tab.id,clean);if(youtubePlayers.size>50)youtubePlayers.delete(youtubePlayers.keys().next().value);
      }
      return {ok:true};
    }
    if (message.action === 'status') {
      // Popup health check: is the native host installed and the desktop app reachable?
      try { const r = await nativeSend({action: 'ping'}); return {ok: true, version: r.version}; }
      catch (e) { const {lastError} = await api.storage.local.get('lastError'); return {ok: false, error: e.message, lastError}; }
    }
    if (message.action === 'remember' && sender.tab) { await remember(sender.tab.id, message.items || []); return {ok: true}; }
    if (message.action === 'download') {
      const tabId=sender.tab?.id ?? message.tabId;
      return enqueue({...message.item, referer: sender.tab?.url || message.item?.referer},tabId);
    }
    if (message.action === 'list' && !sender.tab) {
      await serial;
      const data = await api.storage.session.get(CACHE_KEY);
      return {ok: true, items: data[CACHE_KEY]?.[message.tabId] || []};
    }
    if (message.action === 'listForFrame' && sender.tab) {
      const page=new URL(sender.tab.url||'https://invalid.local');
      if(['www.youtube.com','youtube.com','m.youtube.com'].includes(page.hostname)) {
        const id=page.searchParams.get('v')||/^\/shorts\/([\w-]{11})/.exec(page.pathname)?.[1];
        if(!/^[\w-]{11}$/.test(id||''))return {ok:true,items:[]};
        await api.tabs.sendMessage(sender.tab.id,{action:'refreshPlayer'}).catch(()=>{});
        const player=youtubePlayers.get(sender.tab.id);
        if(player?.videoId!==id)return {ok:true,items:[]};
        const capture=player.sabr?await sabrCapture(sender.tab.id):undefined;
        const active={...player,sabrUrl:capture?.url||player.sabrUrl};
        let items=globalThis.youtubeMedia.choices(active,youtubeObserved.get(sender.tab.id)||[]);
        // No captured streaming request (e.g. after YouTube's in-page navigation): still offer
        // every quality. The desktop uses the player's streaming URL and, if YouTube refuses
        // the stream, falls back to yt-dlp for this video (user report 2026-11-12: the menu
        // showed only a subtitle file).
        return {ok:true,items};
      }
      await serial;
      const data = await api.storage.session.get(CACHE_KEY);
      return {ok:true, items:(data[CACHE_KEY]?.[sender.tab.id] || []).filter(item => item.unsupported || item.format==='HLS' || /^(video|audio)\//i.test(item.mime) || /\.(m3u8|mp4|webm|mov|m4v|mp3|m4a|ogg|wav)(?:[?#]|$)/i.test(item.url) || /(cdninstagram\.com|fbcdn\.net)/i.test(item.url))};
    }
    if (message.action === 'batch_links') {
      const links = Array.isArray(message.links) ? message.links : [];
      return nativeSend({action: 'batch_links', links});
    }
    if (message.action === 'playlist') {
      const url = typeof message.url === 'string' ? message.url : '';
      if (!url) throw new Error('Playlist URL required');
      const tabId = sender?.tab?.id ?? message.tabId;
      let headers = tabId ? (requestContext.get(tabId)?.get(url) || {}) : {};
      if (!headers['user-agent']) {
        for (const [, tabMap] of requestContext) {
          if (tabMap.has(url)) {
            headers = { ...tabMap.get(url) };
            break;
          }
        }
      }
      if (!headers['user-agent']) {
        headers['user-agent'] = message.userAgent || (typeof navigator !== 'undefined' ? navigator.userAgent : '');
      }
      return nativeSend({action: 'playlist', url, headers});
    }
    if (message.action === 'bypassNext') {
      const tab = sender.tab?.id;
      if (!Number.isInteger(tab) || tab < 0) return {ok: false};
      const now = Date.now();
      for (const [id, click] of altBypasses) {
        if (click.until <= now) altBypasses.delete(id);
      }
      altBypasses.set(tab, {until: now + 3000, url: message.url || null});
      return {ok: true};
    }
    throw new Error('Unsupported extension request.');
  };
  task().then(respond, error => respond({ok: false, error: error.message}));
  return true;
});
const pendingHandoffs=new Map();
// An opaque redirect may carry the only usable filename in Content-Disposition.
// Never pass a server-supplied directory to the native host.
function attachmentName(header) {
  const encoded = /(?:^|;)\s*filename\*\s*=\s*UTF-8'[^']*'([^;]+)/i.exec(header || '');
  const plain = /(?:^|;)\s*filename\s*=\s*(?:"([^"]*)"|([^;]+))/i.exec(header || '');
  let name = plain?.[1] || plain?.[2] || '';
  if (encoded) {
    try { name = decodeURIComponent(encoded[1].trim()) || name; } catch {}
  }
  const leaf = name.split(/[\\/]/).pop().trim();
  return /[\x00-\x1f\x7f\u202a-\u202e\u2066-\u2069]/.test(leaf) || /^\.+$/.test(leaf) ? '' : leaf;
}

function sharedHandoff(url,item){
  const key=JSON.stringify([item.tabId,item.referrer||'',url,item.filename||'']);
  let pending=pendingHandoffs.get(key);if(pending)return pending;
  const userAgent = (typeof navigator !== 'undefined' ? navigator.userAgent : '');
  pending=enqueue({url,filename:item.filename?.split(/[\\/]/).pop(),referer:item.referrer,userAgent},item.tabId).finally(()=>pendingHandoffs.delete(key));
  pendingHandoffs.set(key,pending);pending.catch(()=>{});return pending;
}
api.downloads.onCreated.addListener(async item => {
  const url=item.finalUrl||item.url;
  let handoff = item;
  let probeAnswered = false;
  let paused=false,accepted=false;
  try {
    if (!httpUrl(url) || item.state==='complete') return;
    const isAltBypass = consumeAltClick(item);
    const rules = await getRules();
    let should = shouldIntercept(item, rules, isAltBypass);
    if (!should && rules?.browser_integration && !isAltBypass && needsTypeProbe(item, url)) {
      try {
        const urlObj = new URL(url);
        const isExcluded = rules.excluded_sites?.some(site => matchHostPattern(urlObj.hostname, site));
        if (!isExcluded && typeof fetch === 'function') {
          let probeRes = await fetch(url, { method: 'HEAD', credentials: 'omit' }).catch(() => null);
          // Some installer endpoints only publish their filename on GET. Request
          // one byte, then stop the response even if the server ignored Range.
          if (probeRes?.status === 405 || probeRes?.status === 501) {
            probeRes = await fetch(url, {
              method: 'GET', credentials: 'omit', headers: { Range: 'bytes=0-0' }
            }).catch(() => null);
            if (probeRes?.body) await probeRes.body.cancel().catch(() => {});
          }
          if (probeRes && probeRes.ok) {
            probeAnswered = true;
            const ct = probeRes.headers.get('content-type')?.split(';')[0].trim().toLowerCase();
            const cd = probeRes.headers.get('content-disposition');
            const size = probeRes.status === 206
              ? probeRes.headers.get('content-range')?.split('/').pop()
              : probeRes.headers.get('content-length');
            const cl = parseInt(size || '0', 10);
            const probeFilename = attachmentName(cd);
            const probedItem = {
              ...item,
              filename: probeFilename || item.filename,
              mime: ct || item.mime,
              fileSize: cl || item.fileSize || item.totalBytes
            };
            should = shouldIntercept(probedItem, rules, isAltBypass);
            if (should) handoff = probedItem;
          }
        }
      } catch {}
    }
    // Some signed asset links reject HEAD. A redirect from an explicit file URL
    // still carries its original basename. Keep the final URL for the transfer.
    if (!should && !probeAnswered && !isAltBypass && !item.filename && item.url && item.url !== url &&
        needsTypeProbe(item, url) && httpUrl(item.url)) {
      const original = new URL(item.url);
      if (!rules?.excluded_sites?.some(site => matchHostPattern(original.hostname, site))) {
        const leaf = original.pathname.split('/').pop();
        if (/\.[a-z0-9]+$/i.test(leaf)) {
          const named = {...item, filename: leaf};
          if (shouldIntercept(named, rules, false)) {
            handoff = named;
            should = true;
          }
        }
      }
    }
    if (!should) {
      // Bypassed: keep in browser, never touch or cancel it
      return;
    }
    // IDM's observed ownership model: pause during handoff, resume on failure.
    await api.downloads.pause(item.id); paused=true;
    await sharedHandoff(url,handoff);accepted=true;
    await api.downloads.cancel(item.id);
    if (typeof api.downloads.erase === 'function') {
      await api.downloads.erase({ id: item.id }).catch(() => {});
    }
  } catch (e) {
    if(paused&&!accepted)await api.downloads.resume(item.id).catch(()=>{});
    await api.storage.local.set({lastError:accepted?`The browser download could not be canceled; DownloadForge continues the transfer: ${e.message}`:`Browser download was kept: ${e.message}`});
  }
});
