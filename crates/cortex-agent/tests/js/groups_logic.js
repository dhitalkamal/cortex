// Harness for map_groups_logic.rs: loads the page's plain browser scripts
// (all but map_view.js, which runs an IIFE on the DOM) into one vm context and
// checks the pure group functions. Prints one line per case; exits 1 on the
// first mismatch.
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
const MISSING = ' is not defined (expected in assets/map/map_groups.js)';
const lookup = (name) => vm.runInContext('typeof ' + name + ' !== "undefined" ? ' + name + ' : undefined', ctx);
// Results are built inside the vm context, so their Array/Object prototypes
// differ from this realm's; round-trip into the main realm for strict compares.
const norm = (out) => (out === undefined ? undefined : JSON.parse(JSON.stringify(out)));
const call = (name, ...args) => {
  const fn = lookup(name);
  assert.strictEqual(typeof fn, 'function', 'function ' + name + MISSING);
  return norm(fn(...args));
};
// groupOf returns a function; wrap it so its results are normalized too.
const groupOfFn = (groups) => {
  const fn = lookup('groupOf');
  assert.strictEqual(typeof fn, 'function', 'function groupOf' + MISSING);
  const g = fn(groups);
  assert.strictEqual(typeof g, 'function', 'groupOf must return a function');
  return (id) => norm(g(id));
};

const F = (p) => ({ id: p, kind: 'file', name: p.split('/').pop(), path: p, line: 1, public: true });
const S = (file, name) => ({ id: file + '::' + name, kind: 'function', name, path: file, line: 2, public: true });
const E = (from, to, kind) => ({ from, to, kind: kind || 'imports', confidence: 'exact' });
const byFolder = (data) => groupOfFn(call('buildGroups', data));

const cases = [
  ['GROUP_LIMIT is 1500', () => {
    assert.strictEqual(norm(lookup('GROUP_LIMIT')), 1500);
  }],
  ['chooseMode picks files up to the limit and groups above it', () => {
    assert.strictEqual(call('chooseMode', 0), 'files');
    assert.strictEqual(call('chooseMode', 1), 'files');
    assert.strictEqual(call('chooseMode', 1500), 'files');
    assert.strictEqual(call('chooseMode', 1501), 'groups');
    assert.strictEqual(call('chooseMode', 100000), 'groups');
  }],
  ['buildGroups on empty or missing nodes gives an empty list', () => {
    assert.deepStrictEqual(call('buildGroups', {}), []);
    assert.deepStrictEqual(call('buildGroups', { nodes: [] }), []);
    assert.deepStrictEqual(call('buildGroups', { nodes: [], edges: [], clusters: [] }), []);
  }],
  ['buildGroups folder rule: two segments, one segment, root', () => {
    const data = { nodes: [
      F('src/middleware/cors.ts'), F('src/middleware/auth/jwt.ts'), F('src/a.ts'), F('main.ts'), F('src/util/x.ts')
    ] };
    assert.deepStrictEqual(call('buildGroups', data), [
      { name: '(root)', files: ['main.ts'], count: 1 },
      { name: 'src', files: ['src/a.ts'], count: 1 },
      { name: 'src/middleware', files: ['src/middleware/auth/jwt.ts', 'src/middleware/cors.ts'], count: 2 },
      { name: 'src/util', files: ['src/util/x.ts'], count: 1 }
    ]);
  }],
  ['buildGroups counts only file nodes', () => {
    const data = { nodes: [F('src/a/x.ts'), S('src/a/x.ts', 'f'), { id: 'm', kind: 'module', name: 'm', path: 'src/a', line: 1 }] };
    assert.deepStrictEqual(call('buildGroups', data), [{ name: 'src/a', files: ['src/a/x.ts'], count: 1 }]);
  }],
  ['buildGroups prefers clusters over folders, sorted by name', () => {
    const data = {
      nodes: [F('src/a/x.ts'), F('src/b/y.ts'), F('lib/z/w.ts')],
      clusters: [
        { name: 'zeta', files: ['src/a/x.ts', 'lib/z/w.ts'] },
        { name: 'alpha', files: ['src/b/y.ts'] }
      ]
    };
    assert.deepStrictEqual(call('buildGroups', data), [
      { name: 'alpha', files: ['src/b/y.ts'], count: 1 },
      { name: 'zeta', files: ['lib/z/w.ts', 'src/a/x.ts'], count: 2 }
    ]);
  }],
  ['buildGroups ignores cluster ids that are not nodes', () => {
    const data = {
      nodes: [F('a/b/x.ts')],
      clusters: [{ name: 'c', files: ['a/b/x.ts', 'ghost.ts'] }, { name: 'empty', files: ['ghost2.ts'] }]
    };
    assert.deepStrictEqual(call('buildGroups', data), [{ name: 'c', files: ['a/b/x.ts'], count: 1 }]);
  }],
  ['buildGroups puts a file in two clusters into the first by cluster name', () => {
    const data = {
      nodes: [F('a/b/x.ts')],
      clusters: [{ name: 'b', files: ['a/b/x.ts'] }, { name: 'a', files: ['a/b/x.ts'] }]
    };
    assert.deepStrictEqual(call('buildGroups', data), [{ name: 'a', files: ['a/b/x.ts'], count: 1 }]);
  }],
  ['buildGroups gives leftover files a dir: group beside the clusters', () => {
    const data = {
      nodes: [F('src/a/x.ts'), F('src/b/y.ts'), F('src/b/z.ts'), F('top.ts')],
      clusters: [{ name: 'src/b', files: ['src/a/x.ts'] }]
    };
    assert.deepStrictEqual(call('buildGroups', data), [
      { name: 'dir:(root)', files: ['top.ts'], count: 1 },
      { name: 'dir:src/b', files: ['src/b/y.ts', 'src/b/z.ts'], count: 2 },
      { name: 'src/b', files: ['src/a/x.ts'], count: 1 }
    ]);
  }],
  ['buildGroups is deterministic across input order', () => {
    const nodes = [F('a/b/1.ts'), F('c/d/2.ts'), F('a/b/3.ts'), F('e.ts')];
    const one = call('buildGroups', { nodes });
    const two = call('buildGroups', { nodes: nodes.slice().reverse() });
    assert.deepStrictEqual(one, two);
    assert.deepStrictEqual(call('buildGroups', { nodes }), one);
  }],
  ['groupOf maps file ids to group names and unknown to undefined', () => {
    const g = byFolder({ nodes: [F('src/a/x.ts'), F('main.ts')] });
    assert.strictEqual(g('src/a/x.ts'), 'src/a');
    assert.strictEqual(g('main.ts'), '(root)');
    assert.strictEqual(g('nope.ts'), undefined);
  }],
  ['groupLinks aggregates by group pair and kind with counts, sorted', () => {
    const data = {
      nodes: [F('a/x/1.ts'), F('a/x/2.ts'), F('b/y/3.ts'), F('c/z/4.ts')],
      edges: [
        E('a/x/1.ts', 'b/y/3.ts', 'imports'), E('a/x/2.ts', 'b/y/3.ts', 'imports'),
        E('a/x/1.ts', 'b/y/3.ts', 'calls'), E('b/y/3.ts', 'a/x/1.ts', 'imports'),
        E('c/z/4.ts', 'a/x/2.ts', 'references')
      ]
    };
    assert.deepStrictEqual(call('groupLinks', data, byFolder(data)), [
      { from: 'a/x', to: 'b/y', kind: 'calls', count: 1 },
      { from: 'a/x', to: 'b/y', kind: 'imports', count: 2 },
      { from: 'b/y', to: 'a/x', kind: 'imports', count: 1 },
      { from: 'c/z', to: 'a/x', kind: 'references', count: 1 }
    ]);
  }],
  ['groupLinks drops intra-group, contains and unknown-endpoint edges', () => {
    const data = {
      nodes: [F('a/x/1.ts'), F('a/x/2.ts'), F('b/y/3.ts')],
      edges: [
        E('a/x/1.ts', 'a/x/2.ts', 'imports'), E('a/x/1.ts', 'b/y/3.ts', 'contains'),
        E('a/x/1.ts', 'ghost.ts', 'imports'), E('ghost.ts', 'b/y/3.ts', 'imports')
      ]
    };
    assert.deepStrictEqual(call('groupLinks', data, byFolder(data)), []);
  }],
  ['groupLinks lifts symbols to files by contains edges or node path', () => {
    const data = {
      nodes: [F('a/x/1.ts'), F('b/y/2.ts'), F('c/z/3.ts'), S('a/x/1.ts', 'f'), S('b/y/2.ts', 'g'), S('c/z/3.ts', 'h')],
      edges: [
        E('a/x/1.ts', 'a/x/1.ts::f', 'contains'),
        E('a/x/1.ts::f', 'b/y/2.ts::g', 'calls'),
        E('b/y/2.ts::g', 'c/z/3.ts::h', 'calls')
      ]
    };
    assert.deepStrictEqual(call('groupLinks', data, byFolder(data)), [
      { from: 'a/x', to: 'b/y', kind: 'calls', count: 1 },
      { from: 'b/y', to: 'c/z', kind: 'calls', count: 1 }
    ]);
  }],
  ['groupLinks includes http links with kind http', () => {
    const data = {
      nodes: [F('a/x/1.ts'), F('b/y/2.py'), F('c/z/3.py')],
      edges: [],
      http_links: [{ from: 'a/x/1.ts', to: 'b/y/2.py' }, { from: 'a/x/1.ts', to: 'c/z/3.py' }, { from: 'a/x/1.ts', to: 'b/y/2.py' }]
    };
    assert.deepStrictEqual(call('groupLinks', data, byFolder(data)), [
      { from: 'a/x', to: 'b/y', kind: 'http', count: 2 },
      { from: 'a/x', to: 'c/z', kind: 'http', count: 1 }
    ]);
  }],
  ['groupLinks on empty data gives an empty list', () => {
    assert.deepStrictEqual(call('groupLinks', {}, () => undefined), []);
    assert.deepStrictEqual(call('groupLinks', { nodes: [], edges: [] }, () => undefined), []);
  }],
  ['expandGroup and collapseGroup return sorted deduplicated new states', () => {
    const s0 = { expanded: [] };
    const s1 = call('expandGroup', s0, 'b');
    assert.deepStrictEqual(s1, { expanded: ['b'] });
    const s2 = call('expandGroup', s1, 'a');
    assert.deepStrictEqual(s2, { expanded: ['a', 'b'] });
    assert.deepStrictEqual(call('expandGroup', s2, 'a'), { expanded: ['a', 'b'] });
    assert.deepStrictEqual(call('collapseGroup', s2, 'a'), { expanded: ['b'] });
    assert.deepStrictEqual(call('collapseGroup', s2, 'zzz'), { expanded: ['a', 'b'] });
  }],
  ['expandGroup and collapseGroup do not mutate their input', () => {
    const s = { expanded: ['b'] };
    const frozen = Object.freeze({ expanded: Object.freeze(['b']) });
    call('expandGroup', frozen, 'a');
    call('collapseGroup', frozen, 'b');
    call('expandGroup', s, 'a');
    assert.deepStrictEqual(s, { expanded: ['b'] });
  }],
  ['expanding then collapsing the same group returns an equal state', () => {
    const s = { expanded: ['a', 'c'] };
    assert.deepStrictEqual(call('collapseGroup', call('expandGroup', s, 'b'), 'b'), s);
    assert.deepStrictEqual(call('expandGroup', call('collapseGroup', s, 'a'), 'a'), s);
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
