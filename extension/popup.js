// The toolbar popup (P0-G3, P6-3, P6-5; Phase 13 P13-4, boards ExtPopup / CookiePrompt): whether
// the desktop app answers, the media found on this page, the capture switch, cookies, the theme.
const api = globalThis.browser || globalThis.chrome;
const $ = id => document.getElementById(id);

async function readPrefs() {
  try { const {prefs} = await api.storage.local.get('prefs'); return prefs && typeof prefs === 'object' ? {...prefs} : {}; }
  catch { return {}; }
}
async function writePrefs(patch) {
  const prefs = {...(await readPrefs()), ...patch};
  await api.storage.local.set({prefs});
  return prefs;
}
function applyTheme(prefs) {
  const theme = prefs.theme;
  if (theme === 'dark' || theme === 'light') document.documentElement.dataset.theme = theme;
  else delete document.documentElement.dataset.theme; // System: theme.css follows the OS
}

// Status: is the native host installed and the desktop app reachable?
const status = $('status');
let appRunning = false;
const statusReady = Promise.resolve(api.runtime.sendMessage({action: 'status'})).then(r => {
  appRunning = !!r?.ok;
  if (r?.ok) {
    status.textContent = 'Connected to desktop app';
    status.title = `DownloadForge ${r.version || ''}`.trim();
    status.className = 'ok';
  } else if (/protocol version mismatch/i.test(r?.error || '')) {
    status.textContent = 'Versions do not match: update DownloadForge';
    status.title = r.error;
    status.className = 'error';
  } else {
    status.textContent = 'DownloadForge is not running on this computer';
    status.title = 'Start DownloadForge. If it is installed, run bridge/register-linux-hosts.sh (Linux) or the installer (Windows). ' + (r?.error || '');
    status.className = 'error';
  }
}).catch(err => {
  status.textContent = 'DownloadForge is not running on this computer';
  status.title = err.message;
  status.className = 'error';
});

// Capture switch, also as the pause button in the header.
const capture = $('capture'), pause = $('pauseCapture');
function showCapture(on) {
  capture.checked = on;
  pause.setAttribute('aria-pressed', on ? 'false' : 'true');
  pause.title = on ? 'Pause capturing' : 'Resume capturing';
  pause.setAttribute('aria-label', pause.title);
}
readPrefs().then(prefs => { applyTheme(prefs); showCapture(prefs.capture_enabled !== false); });
capture.addEventListener('change', async () => { showCapture((await writePrefs({capture_enabled: capture.checked})).capture_enabled); });
pause.addEventListener('click', async () => {
  const on = (await readPrefs()).capture_enabled === false; // paused -> resume
  showCapture((await writePrefs({capture_enabled: on})).capture_enabled);
});

// The current tab: its site (cookies, hide button) and the media remembered for it.
let currentHost = '', tabId;
const found = $('found'), foundEmpty = $('foundEmpty');
function fileName(url) {
  try { return decodeURIComponent(new URL(url).pathname.split('/').filter(Boolean).pop() || '') || url; } catch { return url; }
}
function extension(url) {
  const ext = /\.([a-z0-9]{2,4})$/i.exec(fileName(url))?.[1];
  return ext ? ext.toUpperCase() : 'LINK';
}
function renderFound(items) {
  const rows = items.slice(0, 6).map(item => {
    const row = document.createElement('div'); row.className = 'item';
    const ext = document.createElement('span'); ext.className = 'ext'; ext.textContent = extension(item.url);
    const info = document.createElement('div'); info.className = 'info';
    const name = document.createElement('span'); name.className = 'name'; name.textContent = item.title || fileName(item.url);
    const meta = document.createElement('span'); meta.className = 'meta';
    try { meta.textContent = new URL(item.url).hostname; } catch { meta.textContent = ''; }
    info.append(name, meta);
    const get = document.createElement('button'); get.className = 'get'; get.type = 'button'; get.textContent = '↓';
    get.title = `Download ${name.textContent} with DownloadForge`;
    get.setAttribute('aria-label', get.title);
    get.addEventListener('click', async () => {
      get.disabled = true;
      try {
        const r = await api.runtime.sendMessage({action: 'download', tabId, item: {...item, title: name.textContent, startNow: false}});
        get.textContent = r?.ok ? '✓' : '!';
        get.title = r?.ok ? 'Added to DownloadForge' : (r?.error || 'Not added');
        if (!r?.ok) get.disabled = false;
      } catch (error) { get.textContent = '!'; get.title = error.message; get.disabled = false; }
    });
    row.append(ext, info, get);
    return row;
  });
  found.replaceChildren(...rows);
  foundEmpty.hidden = rows.length > 0;
}
Promise.resolve(api.tabs.query({active: true, currentWindow: true})).then(async ([tab]) => {
  tabId = tab?.id;
  currentHost = new URL(tab?.url || 'about:blank').hostname;
  await showHideButton();
  await statusReady;
  if (!appRunning || tabId === undefined) { renderFound([]); return; }
  const r = await api.runtime.sendMessage({action: 'list', tabId});
  renderFound(Array.isArray(r?.items) ? r.items.filter(i => typeof i?.url === 'string') : []);
}).catch(() => renderFound([]));

// P6-3: cookies are an optional permission; the prompt explains it first (board CookiePrompt),
// and only its Allow click (a user gesture) asks the browser. Kept in memory only, never stored.
const cookies = $('cookies'), prompt = $('cookiePrompt');
Promise.resolve(api.permissions.contains({permissions: ['cookies']}))
  .then(has => { cookies.checked = !!has; }).catch(() => {});
cookies.addEventListener('change', async () => {
  if (cookies.checked) {
    cookies.checked = false; // on only once the browser grants it
    $('cookieSite').textContent = currentHost || 'this site';
    prompt.hidden = false;
    return;
  }
  try { await api.permissions.remove({permissions: ['cookies']}); } catch {}
  cookies.checked = false;
});
$('cookieAllow').addEventListener('click', async () => {
  prompt.hidden = true;
  try { cookies.checked = !!(await api.permissions.request({permissions: ['cookies']})); }
  catch { cookies.checked = false; }
});
$('cookieNotNow').addEventListener('click', () => { prompt.hidden = true; cookies.checked = false; });

// P6-5: hide or show the floating button on this site.
const hideButton = $('hideButton');
async function hiddenSites() {
  const {hidden_sites: sites} = await api.storage.local.get('hidden_sites');
  return Array.isArray(sites) ? sites : [];
}
async function showHideButton() {
  const hidden = currentHost && (await hiddenSites()).includes(currentHost);
  hideButton.textContent = hidden ? 'Show button' : 'Hide button';
  hideButton.title = hidden ? `Show the Download this video button on ${currentHost} again (reload the page)`
                            : `Hide the Download this video button on ${currentHost}`;
  hideButton.disabled = !currentHost;
}
hideButton.addEventListener('click', async () => {
  if (!currentHost) return;
  const sites = await hiddenSites();
  const next = sites.includes(currentHost) ? sites.filter(h => h !== currentHost) : [...sites, currentHost];
  await api.storage.local.set({hidden_sites: next});
  await showHideButton();
});

$('openOptions').addEventListener('click', () => { api.runtime.openOptionsPage(); });
