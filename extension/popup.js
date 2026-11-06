// Shows whether the native host and desktop app are reachable (P0-G3).
const api = globalThis.browser || globalThis.chrome;
const status = document.getElementById('status');
api.runtime.sendMessage({action: 'status'}).then(r => {
  if (r?.ok) {
    status.textContent = `Connected to DownloadForge ${r.version || ''}`.trim();
    status.className = 'ok';
  } else if (r?.error && /protocol version mismatch/i.test(r.error)) {
    status.textContent = `Versions mismatch: ${r.error}`;
    status.title = r.error;
    status.className = 'error';
  } else {
    status.textContent = 'DownloadForge desktop app is not installed or not running. Install it, then run bridge/register-linux-hosts.sh (Linux) or the installer (Windows).';
    status.title = r?.error || '';
    status.className = 'error';
  }
}).catch(err => {
  if (/protocol version mismatch/i.test(err.message)) {
    status.textContent = `Versions mismatch: ${err.message}`;
  } else {
    status.textContent = `Extension error: ${err.message}`;
  }
  status.className = 'error';
});

// P6-3: cookies are an optional permission; only a click here (a user gesture) can grant it.
// Granted cookies are sent for direct links in memory only, never stored.
const cookieToggle = document.getElementById('cookies');
Promise.resolve(api.permissions.contains({permissions: ['cookies']}))
  .then(has => { cookieToggle.checked = !!has; }).catch(() => {});
cookieToggle.addEventListener('change', async () => {
  const want = cookieToggle.checked;
  try {
    if (want) cookieToggle.checked = !!(await api.permissions.request({permissions: ['cookies']}));
    else { await api.permissions.remove({permissions: ['cookies']}); cookieToggle.checked = false; }
  } catch { cookieToggle.checked = !want; }
});

// P6-5: undo "Hide DownloadForge panel on this site" for the current tab's site.
const unhide = document.getElementById('unhide');
unhide.hidden = true;
let currentHost = '';
Promise.resolve(api.tabs.query({active: true, currentWindow: true})).then(async ([tab]) => {
  currentHost = new URL(tab?.url || 'about:blank').hostname;
  const {hidden_sites: sites} = await api.storage.local.get('hidden_sites');
  if (currentHost && Array.isArray(sites) && sites.includes(currentHost)) {
    unhide.textContent = `Show the video panel on ${currentHost} again (reload the page)`;
    unhide.hidden = false;
  }
}).catch(() => {});
unhide.addEventListener('click', async () => {
  const {hidden_sites: sites} = await api.storage.local.get('hidden_sites');
  await api.storage.local.set({hidden_sites: (Array.isArray(sites) ? sites : []).filter(h => h !== currentHost)});
  unhide.hidden = true;
});
