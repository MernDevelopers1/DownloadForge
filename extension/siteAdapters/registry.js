// Site adapter registry (P7-8): site-specific extractors with health checks. A failing adapter
// (exception, or no media where it should find some) is switched off after a few tries and its
// self-test runs at load; the caller then uses generic media sniffing, which always works.
(function (root) {
  const FAIL_LIMIT = 3;
  const adapters = new Map();

  function register(adapter) {
    if (!adapter || typeof adapter.name !== 'string' || !Array.isArray(adapter.hosts) || typeof adapter.run !== 'function') {
      throw new Error('an adapter needs a name, hosts and run()');
    }
    adapters.set(adapter.name, {
      ...adapter,
      health: {ok: 0, failures: 0, disabled: adapter.enabled === false, lastError: ''},
    });
  }

  function matches(host, pattern) {
    const h = String(host || '').toLowerCase().replace(/\.$/, '');
    return h === pattern || h.endsWith('.' + pattern);
  }

  function forHost(host) {
    return [...adapters.values()].filter(a => !a.health.disabled && a.hosts.some(p => matches(host, p)));
  }

  function fail(a, message) {
    a.health.failures++;
    a.health.lastError = String(message || 'failed').slice(0, 200);
    if (a.health.failures >= FAIL_LIMIT) a.health.disabled = true;
  }

  // Runs an adapter. Returns its media list, or null: the caller then falls back to generic
  // sniffing. Exceptions never escape.
  function run(name, ...args) {
    const a = adapters.get(name);
    if (!a || a.health.disabled) return null;
    try {
      const out = a.run(...args);
      if (Array.isArray(out) && out.length > 0) {
        a.health.ok++;
        a.health.failures = 0;
        return out;
      }
      fail(a, 'no media found');
    } catch (e) {
      fail(a, e?.message);
    }
    return null;
  }

  function selfTest() {
    for (const a of adapters.values()) {
      if (typeof a.selfTest !== 'function') continue;
      let ok = false;
      try { ok = a.selfTest() === true; } catch {}
      if (!ok) {
        a.health.disabled = true;
        a.health.lastError = 'self-test failed';
      }
    }
  }

  function status() {
    const out = {};
    for (const [name, a] of adapters) out[name] = {...a.health};
    return out;
  }

  const api = {register, forHost, run, selfTest, status};
  root.siteAdapters = api;
  if (typeof module !== 'undefined') module.exports = api;
})(typeof globalThis !== 'undefined' ? globalThis : this);
