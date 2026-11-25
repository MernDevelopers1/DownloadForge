// Phase 13 (P13-0 extension): the pages use theme.css; the floating button lives in a closed
// Shadow DOM, where :root does not apply, so the generator also writes theme-tokens.js with the
// same tokens on :host. Both come from design/tokens.json.
const test = require('node:test');
const assert = require('node:assert/strict');
const vm = require('node:vm');
const fs = require('node:fs');
const path = require('node:path');

const read = name => fs.readFileSync(path.join(__dirname, name), 'utf8');
// Variables of the first block whose selector list contains `selector`.
function vars(css, selector) {
  const re = /([^{}]+)\{([^{}]*)\}/g;
  let m;
  while ((m = re.exec(css))) {
    if (m[1].split(',').map(s => s.trim()).includes(selector)) {
      return Object.fromEntries([...m[2].matchAll(/(--df-[\w-]+):\s*([^;]+);/g)].map(x => [x[1], x[2].trim()]));
    }
  }
  return null;
}

test('theme-tokens.js gives the Shadow DOM the same tokens as theme.css, on :host', () => {
  const context = {};
  vm.runInNewContext(read('theme-tokens.js'), context);
  const shadow = context.DF_THEME_CSS;
  assert.equal(typeof shadow, 'string');
  const page = read('theme.css');
  for (const [pageSel, hostSel] of [[':root[data-theme="dark"]', ':host([data-theme="dark"])'],
                                    [':root[data-theme="light"]', ':host([data-theme="light"])']]) {
    const a = vars(page, pageSel), b = vars(shadow, hostSel);
    assert.ok(a && Object.keys(a).length >= 18, pageSel);
    assert.deepEqual(b, a, hostSel);
  }
  // System: no attribute follows the OS (dark by default, light when the OS asks for it).
  assert.match(shadow, /@media \(prefers-color-scheme: light\)\s*\{\s*:host\(:not\(\[data-theme="dark"\]\)\)/);
  assert.ok(vars(shadow, ':host'), 'base :host block');
});

test('the content script loads theme-tokens.js before content.js', () => {
  for (const file of ['manifest.json', 'manifest.firefox.json']) {
    const scripts = JSON.parse(read(file)).content_scripts.find(c => c.js.includes('content.js')).js;
    assert.ok(scripts.includes('theme-tokens.js'), file);
    assert.ok(scripts.indexOf('theme-tokens.js') < scripts.indexOf('content.js'), file);
  }
});
