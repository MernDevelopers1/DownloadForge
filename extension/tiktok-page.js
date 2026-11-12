// Runs in TikTok's page (MAIN world). Feed videos are not in the page HTML: TikTok loads them from
// its own API (item_list, recommend, related). This keeps the item records those responses carry,
// so the content script can list the real video in every quality for any player in the feed.
(() => {
  if (window.__df_tt_installed) return;
  window.__df_tt_installed = true;
  const items = new Map();
  const MAX = 300;

  function keep(item) {
    if (!item || typeof item !== 'object' || !item.id || !item.video) return;
    items.set(String(item.id), item);
    if (items.size > MAX) items.delete(items.keys().next().value);
  }
  function collect(json, depth = 0) {
    if (!json || typeof json !== 'object' || depth > 6) return;
    if (Array.isArray(json)) { for (const x of json) collect(x, depth + 1); return; }
    if (json.itemStruct) keep(json.itemStruct);
    if (Array.isArray(json.itemList)) json.itemList.forEach(keep);
    if (Array.isArray(json.items)) json.items.forEach(keep);
    if (json.id && json.video && json.author) keep(json);
    for (const k of ['__DEFAULT_SCOPE__', 'webapp.video-detail', 'itemInfo', 'data']) if (json[k]) collect(json[k], depth + 1);
  }
  const isApi = url => /tiktok\.com\/api\//.test(String(url || '')) || /^\/api\//.test(String(url || ''));

  const origFetch = window.fetch;
  if (typeof origFetch === 'function') {
    window.fetch = function (...args) {
      const p = origFetch.apply(this, args);
      try {
        const url = typeof args[0] === 'string' ? args[0] : args[0]?.url;
        if (isApi(url)) p.then(r => r.clone().json()).then(collect).catch(() => {});
      } catch {}
      return p;
    };
  }
  const XHR = window.XMLHttpRequest;
  if (XHR) {
    const open = XHR.prototype.open;
    XHR.prototype.open = function (method, url, ...rest) {
      if (isApi(url)) {
        this.addEventListener('load', () => {
          try {
            const body = this.responseType === 'json' ? this.response : (this.responseType === '' || this.responseType === 'text') ? JSON.parse(this.responseText) : null;
            collect(body);
          } catch {}
        });
      }
      return open.call(this, method, url, ...rest);
    };
  }
  function seed() {
    try {
      const s = document.getElementById('__UNIVERSAL_DATA_FOR_REHYDRATION__');
      if (s) collect(JSON.parse(s.textContent));
    } catch {}
  }
  seed();
  document.addEventListener('DOMContentLoaded', seed, {once: true});

  window.addEventListener('df-query-tiktok', event => {
    const requestId = event.detail?.requestId, id = String(event.detail?.id || '');
    if (!items.has(id)) seed();
    window.dispatchEvent(new CustomEvent('df-response-tiktok', {detail: {requestId, item: items.get(id) || null}}));
  });
  if (typeof module !== 'undefined') module.exports = {collect, items};
})();
