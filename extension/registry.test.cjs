// P7-8: site adapter registry with health checks; generic sniffing is always the fallback.
const test = require('node:test');
const assert = require('node:assert/strict');

function fresh() {
  delete require.cache[require.resolve('./siteAdapters/registry.js')];
  return require('./siteAdapters/registry.js');
}

test('an adapter runs for its hosts only and a success keeps it healthy', () => {
  const r = fresh();
  r.register({name: 'demo', hosts: ['video.example'], run: (x) => [{url: 'https://cdn/' + x}]});
  assert.deepEqual(r.forHost('www.video.example').map(a => a.name), ['demo']);
  assert.deepEqual(r.forHost('other.example'), []);
  assert.deepEqual(r.forHost('evilvideo.example'), [], 'suffix match must be on a dot boundary');
  assert.equal(r.run('demo', 'a')[0].url, 'https://cdn/a');
  assert.equal(r.status().demo.ok, 1);
});

test('repeated failures switch an adapter off; callers fall back to generic sniffing', () => {
  const r = fresh();
  let calls = 0;
  r.register({name: 'flaky', hosts: ['x.example'], run: () => { calls++; if (calls === 1) throw new Error('layout changed'); return []; }});
  assert.equal(r.run('flaky'), null, 'an exception is contained');
  assert.equal(r.run('flaky'), null, 'no media counts as a failure');
  assert.equal(r.status().flaky.lastError, 'no media found');
  assert.equal(r.run('flaky'), null);
  assert.equal(r.status().flaky.disabled, true);
  assert.deepEqual(r.forHost('x.example'), []);
  assert.equal(r.run('flaky'), null);
  assert.equal(calls, 3, 'a disabled adapter is not called again');
});

test('a success resets the failure count', () => {
  const r = fresh();
  let ok = false;
  r.register({name: 'mixed', hosts: ['m.example'], run: () => (ok ? [{url: 'u'}] : [])});
  r.run('mixed'); r.run('mixed');
  ok = true; r.run('mixed');
  ok = false; r.run('mixed'); r.run('mixed');
  assert.equal(r.status().mixed.disabled, false);
});

test('a failing self-test disables the adapter at load', () => {
  const r = fresh();
  r.register({name: 'broken', hosts: ['b.example'], run: () => [{url: 'u'}], selfTest: () => false});
  r.register({name: 'good', hosts: ['g.example'], run: () => [{url: 'u'}], selfTest: () => true});
  r.selfTest();
  assert.equal(r.status().broken.disabled, true);
  assert.equal(r.status().good.disabled, false);
  assert.throws(() => r.register({name: 'bad'}), /hosts/);
});

test('the Instagram adapter registers itself and passes its self-test', () => {
  const r = fresh();
  globalThis.siteAdapters = r;
  delete require.cache[require.resolve('./siteAdapters/instagram.js')];
  require('./siteAdapters/instagram.js');
  r.selfTest();
  assert.equal(r.status().instagram.disabled, false);
  assert.deepEqual(r.forHost('www.instagram.com').map(a => a.name), ['instagram']);
  delete globalThis.siteAdapters;
});
