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
