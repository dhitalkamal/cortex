// Harness for map_overlay_logic.rs: loads the page's plain browser scripts
// (all but map_view.js, which runs an IIFE on the DOM) into one vm context and
// checks the pure overlay functions. Prints one line per case; exits 1 on the
// first mismatch.
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const assert = require('assert');

const dir = process.argv[2];
const ORDER = ['map_data.js', 'map_model.js', 'map_links.js', 'map_flow.js', 'map_ui.js'];
const stub = { getElementById: () => null, querySelectorAll: () => [], createElement: () => ({}) };
const ctx = vm.createContext({ document: stub, window: {}, ForceGraph3D: () => ({}), console });
for (const f of ORDER) {
  const p = path.join(dir, f);
  if (fs.existsSync(p)) vm.runInContext(fs.readFileSync(p, 'utf8'), ctx, { filename: f });
}
const call = (name, ...args) => {
  const fn = vm.runInContext('typeof ' + name + ' === "function" ? ' + name + ' : null', ctx);
  assert.ok(fn, 'function ' + name + ' is not defined (expected in assets/map/map_flow.js)');
  // Results are built inside the vm context, so their Array/Object prototypes
  // differ from this realm's; round-trip into the main realm for strict compares.
  const out = fn(...args);
  return out === undefined ? undefined : JSON.parse(JSON.stringify(out));
};

const id = (x) => x;
const owner = (m) => (x) => (m[x] !== undefined ? m[x] : x);
const E = (from, to, kind, confidence) => ({ from, to, kind, confidence: confidence || 'exact' });
const N = (i, kind, name, p) => ({ id: i, kind, name, path: p || i, line: 1, public: true });

const cases = [
  ['empty data gives empty results', () => {
    assert.deepStrictEqual(call('problemMarks', {}, id), {});
    assert.deepStrictEqual(call('problemMarks', { nodes: [], edges: [] }, id), {});
    assert.deepStrictEqual(call('liftMarks', {}, id), {});
    assert.deepStrictEqual(call('cycleLinkKeys', {}), []);
    assert.deepStrictEqual(call('cycleLinkKeys', { nodes: [], edges: [] }), []);
    assert.deepStrictEqual(call('entryOptions', {}), []);
    assert.deepStrictEqual(call('entryOptions', { nodes: [], edges: [] }), []);
    assert.deepStrictEqual(call('reachableFrom', 'a.py', [], id), ['a.py']);
  }],
  ['problemMarks maps node ids to sorted unique kinds', () => {
    const data = {
      nodes: [N('a.py', 'file', 'a.py'), N('b.py', 'file', 'b.py'), N('a.py::f', 'function', 'f', 'a.py')],
      edges: [],
      problems: [
        { kind: 'hot_spot', nodes: ['b.py'] },
        { kind: 'cycle', nodes: ['a.py', 'b.py'] },
        { kind: 'cycle', nodes: ['b.py', 'a.py'] },
        { kind: 'dead_code', nodes: ['a.py::f'] }
      ],
      dead_code: ['a.py::f']
    };
    assert.deepStrictEqual(call('problemMarks', data, id), {
      'a.py': ['cycle'], 'b.py': ['cycle', 'hot_spot'], 'a.py::f': ['dead_code']
    });
  }],
  ['problemMarks ignores unknown ids and unknown kinds', () => {
    const data = {
      nodes: [N('a.py', 'file', 'a.py')], edges: [],
      problems: [{ kind: 'cycle', nodes: ['a.py', 'ghost'] }, { kind: 'weird', nodes: ['a.py'] }],
      dead_code: ['nope']
    };
    assert.deepStrictEqual(call('problemMarks', data, id), { 'a.py': ['cycle'] });
  }],
  ['liftMarks merges a symbol cycle with its file dead code', () => {
    const marks = { 'a.py': ['dead_code'], 'a.py::f': ['cycle'], 'b.py': ['hot_spot'] };
    const lifted = call('liftMarks', marks, owner({ 'a.py::f': 'a.py' }));
    assert.deepStrictEqual(lifted, { 'a.py': ['cycle', 'dead_code'], 'b.py': ['hot_spot'] });
  }],
  ['cycleLinkKeys keeps only non-contains edges inside one cycle, sorted', () => {
    const data = {
      nodes: [N('a', 'file', 'a'), N('b', 'file', 'b'), N('c', 'file', 'c'), N('d', 'file', 'd')],
      edges: [
        E('b', 'c', 'calls'), E('a', 'b', 'imports'), E('a', 'b', 'references'),
        E('c', 'a', 'contains'), E('a', 'd', 'imports'), E('d', 'a', 'imports', 'possible')
      ],
      problems: [{ kind: 'cycle', nodes: ['a', 'b', 'c'] }, { kind: 'hot_spot', nodes: ['a', 'd'] }]
    };
    assert.deepStrictEqual(call('cycleLinkKeys', data), ['a->b', 'b->c']);
  }],
  ['reachableFrom walks a diamond', () => {
    const edges = [E('a', 'b', 'imports'), E('a', 'c', 'calls'), E('b', 'd', 'references'), E('c', 'd', 'inherits'), E('x', 'a', 'imports')];
    assert.deepStrictEqual(call('reachableFrom', 'a', edges, id), ['a', 'b', 'c', 'd']);
  }],
  ['reachableFrom terminates on a cycle', () => {
    const edges = [E('a', 'b', 'imports'), E('b', 'c', 'imports'), E('c', 'a', 'imports')];
    assert.deepStrictEqual(call('reachableFrom', 'b', edges, id), ['a', 'b', 'c']);
  }],
  ['reachableFrom follows possible edges', () => {
    assert.deepStrictEqual(call('reachableFrom', 'a', [E('a', 'b', 'calls', 'possible')], id), ['a', 'b']);
  }],
  ['reachableFrom does not follow contains or unknown kinds', () => {
    const edges = [E('a', 'b', 'contains'), E('a', 'c', 'mystery')];
    assert.deepStrictEqual(call('reachableFrom', 'a', edges, id), ['a']);
  }],
  ['reachableFrom follows http edges', () => {
    assert.deepStrictEqual(call('reachableFrom', 'a', [{ from: 'a', to: 'b', kind: 'http' }], id), ['a', 'b']);
  }],
  ['reachableFrom lifts symbols to files', () => {
    const own = owner({ 'a.py::f': 'a.py', 'b.py::g': 'b.py' });
    const edges = [E('a.py::f', 'b.py::g', 'calls'), E('b.py::g', 'c.py', 'imports'), E('a.py::f', 'a.py', 'references')];
    assert.deepStrictEqual(call('reachableFrom', 'a.py::f', edges, own), ['a.py', 'b.py', 'c.py']);
  }],
  ['entryOptions sorts, dedupes, drops unknown ids and labels by kind', () => {
    const data = {
      nodes: [N('b.py::f', 'function', 'f', 'b.py'), N('a.py', 'file', 'a.py', 'src/a.py')],
      edges: [],
      entry_points: ['b.py::f', 'ghost', 'a.py', 'b.py::f']
    };
    assert.deepStrictEqual(call('entryOptions', data), [
      { id: 'a.py', label: 'src/a.py' }, { id: 'b.py::f', label: 'f' }
    ]);
  }]
];

for (const [name, fn] of cases) {
  try {
    fn();
    console.log('ok   ' + name);
  } catch (e) {
    console.log('FAIL ' + name + ': ' + String(e.message).split('\n')[0]);
    process.exit(1);
  }
}
