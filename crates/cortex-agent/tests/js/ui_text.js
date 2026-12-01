// Harness for map_ui_text.rs: loads the page's plain browser scripts (all but
// map_view.js, which runs an IIFE on the DOM) into one vm context and checks
// describeLink and rgba. Runs every case and exits 1 if any failed.
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const assert = require('assert');

const dir = process.argv[2];
const ORDER = ['map_data.js', 'map_model.js', 'map_links.js', 'map_flow.js', 'map_groups.js', 'map_ui.js'];
const stub = { getElementById: () => null, querySelectorAll: () => [], createElement: () => ({}) };
const ctx = vm.createContext({ document: stub, window: {}, ForceGraph3D: () => ({}), console });
for (const f of ORDER) {
  const p = path.join(dir, f);
  if (fs.existsSync(p)) vm.runInContext(fs.readFileSync(p, 'utf8'), ctx, { filename: f });
}
const lookup = (name) => vm.runInContext('typeof ' + name + ' !== "undefined" ? ' + name + ' : undefined', ctx);
const call = (name, ...args) => {
  const fn = lookup(name);
  assert.strictEqual(typeof fn, 'function', 'function ' + name + ' is not defined (expected in assets/map/map_ui.js)');
  return fn(...args);
};

const link = (evidence, extra) => Object.assign({ kind: 'calls', confidence: 'exact', evidence }, extra);
const GREY = (a) => 'rgba(136,136,136,' + a + ')';

const cases = [
  ['describeLink with path only has no colon suffix', () => {
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts' }])), 'calls exact a.ts');
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts', line: null, column: null }])), 'calls exact a.ts');
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts', line: undefined, column: undefined }])), 'calls exact a.ts');
  }],
  ['describeLink with line only prints path:line', () => {
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts', line: 12 }])), 'calls exact a.ts:12');
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts', line: 12, column: null }])), 'calls exact a.ts:12');
  }],
  ['describeLink with line and column prints path:line:column', () => {
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts', line: 12, column: 3 }])), 'calls exact a.ts:12:3');
  }],
  ['describeLink keeps snippet and more-count', () => {
    const ev = [{ path: 'a.ts', line: 12, column: 3, snippet: 'foo()' }, { path: 'b.ts', line: 1, column: 1 }];
    assert.strictEqual(call('describeLink', link(ev)), 'calls exact a.ts:12:3\nfoo()\n+1 more');
    const bare = [{ path: 'a.ts', snippet: 'foo()' }, { path: 'b.ts' }, { path: 'c.ts' }];
    assert.strictEqual(call('describeLink', link(bare)), 'calls exact a.ts\nfoo()\n+2 more');
  }],
  ['describeLink contains, grouped and no evidence are unchanged', () => {
    assert.strictEqual(call('describeLink', { kind: 'contains', evidence: [] }), 'contains');
    assert.strictEqual(call('describeLink', link([{ path: 'a.ts' }, { path: 'b.ts' }], { grouped: true })), 'calls 2');
    assert.strictEqual(call('describeLink', link([])), 'calls exact');
  }],
  ['rgba expands 3-digit hex like the 6-digit form', () => {
    assert.strictEqual(call('rgba', '#abc', 0.5), 'rgba(170,187,204,0.5)');
    assert.strictEqual(call('rgba', '#abc', 0.5), call('rgba', '#aabbcc', 0.5));
  }],
  ['rgba keeps 6-digit hex unchanged', () => {
    assert.strictEqual(call('rgba', '#ff8000', 0.25), 'rgba(255,128,0,0.25)');
    assert.strictEqual(call('rgba', '#000000', 1), 'rgba(0,0,0,1)');
  }],
  ['rgba falls back to neutral grey on invalid input', () => {
    for (const bad of ['', '#', '#xyz', '#12', '#12345', '#1234567', 'red', '#gggggg']) {
      assert.strictEqual(call('rgba', bad, 0.4), GREY(0.4), 'input ' + JSON.stringify(bad));
    }
    for (const bad of [undefined, null, 42, {}, ['#abc']]) {
      assert.strictEqual(call('rgba', bad, 0.4), GREY(0.4), 'input ' + String(bad));
    }
  }]
];

let failed = 0;
for (const [name, fn] of cases) {
  try {
    fn();
    console.log('ok   ' + name);
  } catch (e) {
    failed += 1;
    console.log('FAIL ' + name + ': ' + String(e.message).split('\n')[0]);
  }
}
if (failed > 0) process.exit(1);
