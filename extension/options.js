// The options page (Phase 13, P13-4, board ExtOptions). The switches live in storage.local
// `prefs`: capture_enabled and ignored_sites (background.js adds them to the desktop's rules),
// show_button (content.js) and theme (every extension surface).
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
function applyTheme(theme) {
  if (theme === 'dark' || theme === 'light') document.documentElement.dataset.theme = theme;
  else delete document.documentElement.dataset.theme;
}

const capture = $('captureDownloads'), button = $('showButton'), theme = $('theme');
const input = $('ignoreInput'), list = $('ignoredList');

function renderIgnored(sites) {
  list.replaceChildren(...sites.map(site => {
    const chip = document.createElement('span'); chip.className = 'chip';
    const label = document.createElement('span'); label.textContent = site;
    const remove = document.createElement('button'); remove.className = 'remove'; remove.type = 'button'; remove.textContent = '×';
    remove.setAttribute('aria-label', `Stop ignoring ${site}`);
    remove.addEventListener('click', async () => {
      const prefs = await readPrefs();
      renderIgnored((await writePrefs({ignored_sites: (prefs.ignored_sites || []).filter(s => s !== site)})).ignored_sites);
    });
    chip.append(label, remove);
    return chip;
  }));
}

readPrefs().then(prefs => {
  capture.checked = prefs.capture_enabled !== false;
  button.checked = prefs.show_button !== false;
  theme.value = ['dark', 'light'].includes(prefs.theme) ? prefs.theme : 'system';
  applyTheme(prefs.theme);
  renderIgnored(Array.isArray(prefs.ignored_sites) ? prefs.ignored_sites : []);
});
capture.addEventListener('change', () => writePrefs({capture_enabled: capture.checked}));
button.addEventListener('change', () => writePrefs({show_button: button.checked}));
theme.addEventListener('change', async () => { applyTheme((await writePrefs({theme: theme.value})).theme); });

async function addIgnored() {
  const site = String(input.value || '').trim().toLowerCase();
  if (!site) return;
  const prefs = await readPrefs();
  const current = Array.isArray(prefs.ignored_sites) ? prefs.ignored_sites : [];
  const next = current.includes(site) ? current : [...current, site];
  renderIgnored((await writePrefs({ignored_sites: next})).ignored_sites);
  input.value = '';
}
$('ignoreAdd').addEventListener('click', addIgnored);
input.addEventListener('keydown', event => { if (event.key === 'Enter') addIgnored(); });

// Cookies: an optional permission, asked for on this click (a user gesture).
const cookies = $('sendCookies');
Promise.resolve(api.permissions.contains({permissions: ['cookies']})).then(has => { cookies.checked = !!has; }).catch(() => {});
cookies.addEventListener('change', async () => {
  try {
    if (cookies.checked) cookies.checked = !!(await api.permissions.request({permissions: ['cookies']}));
    else { await api.permissions.remove({permissions: ['cookies']}); cookies.checked = false; }
  } catch { cookies.checked = false; }
});

const connection = $('connection');
Promise.resolve(api.runtime.sendMessage({action: 'status'})).then(r => {
  connection.textContent = r?.ok ? 'Connected to DownloadForge on this computer'
                                 : 'DownloadForge is not running on this computer: start it to send downloads.';
  connection.className = r?.ok ? 'note ok' : 'note warn';
}).catch(() => {
  connection.textContent = 'DownloadForge is not running on this computer: start it to send downloads.';
  connection.className = 'note warn';
});
