// Harness for map_focus_logic.rs: loads the page's plain browser scripts (all
// but map_view.js) into one vm context and checks adaptiveGroups and the
// map_focus.js helpers. Runs every case, prints one line each, exits 1 if any
// failed.
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const assert = require('assert');

const dir = process.argv[2];
const ORDER = ['map_data.js', 'map_model.js', 'map_links.js', 'map_flow.js', 'map_groups.js', 'map_focus.js', 'map_ui.js'];
const stub = { getElementById: () => null, querySelectorAll: () => [], createElement: () => ({}) };
const ctx = vm.createContext({ document: stub, window: {}, ForceGraph3D: () => ({}), console });
for (const f of ORDER) {
  const p = path.join(dir, f);
  if (fs.existsSync(p)) vm.runInContext(fs.readFileSync(p, 'utf8'), ctx, { filename: f });
}
const lookup = (name) => vm.runInContext('typeof ' + name + ' !== "undefined" ? ' + name + ' : undefined', ctx);
// results come from another realm; round-trip for strict compares.
const norm = (out) => (out === undefined ? undefined : JSON.parse(JSON.stringify(out)));
const call = (name, ...args) => {
  const fn = lookup(name);
  assert.strictEqual(typeof fn, 'function', 'function ' + name + ' is not defined');
  return norm(fn(...args));
};

const F = (p) => ({ id: p, kind: 'file', name: p.split('/').pop(), path: p, line: 1, public: true });
const S = (file, name) => ({ id: file + '::' + name, kind: 'function', name, path: file, line: 2, public: true });
const files = (dirPath, n) => Array.from({ length: n }, (_, i) => F(dirPath + '/f' + i + '.ts'));
const G = (name, ids) => ({ name, files: ids.slice().sort(), count: ids.length });
const ids = (nodes) => nodes.map((n) => n.id);
const L = (source, target, kind, weight) => ({
  source, target, kind: kind || 'imports',
  evidence: Array.from({ length: weight === undefined ? 1 : weight }, (_, i) => ({ line: i }))
});
// deterministic shuffle (lcg) so failures reproduce
const shuffled = (arr, seed) => {
  const a = arr.slice();
  let s = seed;
  for (let i = a.length - 1; i > 0; i--) {
    s = (s * 1103515245 + 12345) % 2147483648;
    const j = s % (i + 1);
    [a[i], a[j]] = [a[j], a[i]];
  }
  return a;
};

const cases = [
  ['adaptiveGroups on empty or missing nodes gives an empty list', () => {
    assert.deepStrictEqual(call('adaptiveGroups', {}, 10), []);
    assert.deepStrictEqual(call('adaptiveGroups', { nodes: [] }, 10), []);
  }],
  ['adaptiveGroups keeps a small repo at the first folder segment', () => {
    const nodes = [F('src/a/x.ts'), F('src/b/y.ts'), F('lib/z/w.ts'), F('main.ts')];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 10), [
      G('(root)', ['main.ts']),
      G('lib', ['lib/z/w.ts']),
      G('src', ['src/a/x.ts', 'src/b/y.ts'])
    ]);
  }],
  ['adaptiveGroups splits a group above maxFiles by the next segment', () => {
    const nodes = [...files('src/a', 3), ...files('src/b', 2), F('lib/q.ts')];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 4), [
      G('lib', ['lib/q.ts']),
      G('src/a', ids(files('src/a', 3))),
      G('src/b', ids(files('src/b', 2)))
    ]);
  }],
  ['adaptiveGroups keeps files directly in the split folder under that folder name', () => {
    const nodes = [F('src/top.ts'), ...files('src/a', 2), ...files('src/b', 2)];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 3), [
      G('src', ['src/top.ts']),
      G('src/a', ids(files('src/a', 2))),
      G('src/b', ids(files('src/b', 2)))
    ]);
  }],
  ['adaptiveGroups recurses two levels until groups fit', () => {
    const nodes = [...files('p/s/a', 3), ...files('p/s/b', 3), ...files('p/t', 2)];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 3), [
      G('p/s/a', ids(files('p/s/a', 3))),
      G('p/s/b', ids(files('p/s/b', 3))),
      G('p/t', ids(files('p/t', 2)))
    ]);
  }],
  ['adaptiveGroups leaves an unsplittable group whole even above maxFiles', () => {
    const nodes = files('solo', 5);
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 2), [G('solo', ids(nodes))]);
  }],
  ['adaptiveGroups never splits the root group', () => {
    const nodes = [F('a.ts'), F('b.ts'), F('c.ts'), F('d/e.ts')];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 1), [
      G('(root)', ['a.ts', 'b.ts', 'c.ts']),
      G('d', ['d/e.ts'])
    ]);
  }],
  ['adaptiveGroups ignores clusters', () => {
    const nodes = [F('src/a/x.ts'), F('lib/y.ts')];
    const clusters = [{ name: 'zeta', files: ['src/a/x.ts', 'lib/y.ts'] }];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes, clusters }, 10), [
      G('lib', ['lib/y.ts']),
      G('src', ['src/a/x.ts'])
    ]);
  }],
  ['adaptiveGroups counts only file nodes', () => {
    const nodes = [F('src/a/x.ts'), S('src/a/x.ts', 'f'), { id: 'm', kind: 'module', name: 'm', path: 'src/a', line: 1 }];
    assert.deepStrictEqual(call('adaptiveGroups', { nodes }, 10), [G('src', ['src/a/x.ts'])]);
  }],
  ['adaptiveGroups is deterministic across input order', () => {
    const nodes = [...files('p/s/a', 3), ...files('p/s/b', 3), ...files('p/t', 2), F('top.ts')];
    const one = call('adaptiveGroups', { nodes }, 3);
    assert.deepStrictEqual(call('adaptiveGroups', { nodes: shuffled(nodes, 7) }, 3), one);
    assert.deepStrictEqual(call('adaptiveGroups', { nodes: nodes.slice().reverse() }, 3), one);
    const names = one.map((g) => g.name);
    assert.deepStrictEqual(names, names.slice().sort());
  }],

  ['neighborIds on empty links gives an empty list', () => {
    assert.deepStrictEqual(call('neighborIds', [], 'a'), []);
  }],
  ['neighborIds returns sorted unique ids for string ends', () => {
    const links = [L('a', 'c'), L('b', 'a'), L('a', 'c', 'calls'), L('x', 'y')];
    assert.deepStrictEqual(call('neighborIds', links, 'a'), ['b', 'c']);
  }],
  ['neighborIds accepts object ends and mixed ends', () => {
    const links = [
      { source: { id: 'a' }, target: { id: 'z' }, kind: 'imports', evidence: [] },
      { source: 'm', target: { id: 'a' }, kind: 'imports', evidence: [] }
    ];
    assert.deepStrictEqual(call('neighborIds', links, 'a'), ['m', 'z']);
  }],
  ['neighborIds excludes the id itself and unrelated links', () => {
    assert.deepStrictEqual(call('neighborIds', [L('a', 'a'), L('b', 'c')], 'a'), []);
  }],

  ['pickLinks on empty input gives an empty list', () => {
    assert.deepStrictEqual(call('pickLinks', [], null, 5), []);
    assert.deepStrictEqual(call('pickLinks', [], 'a', 5), []);
  }],
  ['pickLinks keeps the strongest links up to the cap, in original order', () => {
    const links = [L('a', 'b', 'imports', 1), L('c', 'd', 'imports', 5), L('e', 'f', 'imports', 3), L('g', 'h', 'imports', 4)];
    assert.deepStrictEqual(call('pickLinks', links, null, 2), [links[1], links[3]]);
  }],
  ['pickLinks with cap 0 and no focus gives nothing', () => {
    assert.deepStrictEqual(call('pickLinks', [L('a', 'b', 'imports', 9)], null, 0), []);
  }],
  ['pickLinks with cap 0 still returns every focus link', () => {
    const links = [L('a', 'b'), L('c', 'd', 'imports', 9), L('e', 'a')];
    assert.deepStrictEqual(call('pickLinks', links, 'a', 0), [links[0], links[2]]);
  }],
  ['pickLinks adds focus links first and fills the rest by weight', () => {
    const links = [L('x', 'y', 'imports', 9), L('a', 'b', 'imports', 1), L('p', 'q', 'imports', 5), L('c', 'a', 'imports', 1)];
    assert.deepStrictEqual(call('pickLinks', links, 'a', 3), [links[0], links[1], links[3]]);
  }],
  ['pickLinks returns all focus links even above the cap', () => {
    const links = [L('a', 'b'), L('a', 'c'), L('a', 'd'), L('x', 'y', 'imports', 9)];
    assert.deepStrictEqual(call('pickLinks', links, 'a', 2), [links[0], links[1], links[2]]);
  }],
  ['pickLinks matches focus on object ends', () => {
    const links = [
      { source: { id: 'a' }, target: { id: 'b' }, kind: 'imports', evidence: [] },
      { source: 'x', target: 'y', kind: 'imports', evidence: [{}] }
    ];
    assert.deepStrictEqual(call('pickLinks', links, 'a', 0), [links[0]]);
  }],
  ['pickLinks with a focus that has no links acts like no focus', () => {
    const links = [L('a', 'b', 'imports', 1), L('c', 'd', 'imports', 2)];
    assert.deepStrictEqual(call('pickLinks', links, 'ghost', 1), [links[1]]);
  }],
  ['pickLinks breaks weight ties by source, target, then kind', () => {
    const links = [L('b', 'a'), L('a', 'z'), L('a', 'b', 'refs'), L('a', 'b', 'calls')];
    assert.deepStrictEqual(call('pickLinks', links, null, 2), [links[2], links[3]]);
    assert.deepStrictEqual(call('pickLinks', links, null, 3), [links[1], links[2], links[3]]);
  }],
  ['pickLinks gives the same set for shuffled input', () => {
    const links = [];
    for (let i = 0; i < 20; i++) links.push(L('s' + (i % 5), 't' + i, i % 2 ? 'calls' : 'imports', (i * 7) % 4 + 1));
    const key = (l) => l.source + '>' + l.target + '>' + l.kind;
    const keys = (out) => out.map(key).sort();
    const base = keys(call('pickLinks', links, 's1', 6));
    assert.ok(base.length >= 4, 'expected a real selection');
    for (const seed of [1, 2, 3]) assert.deepStrictEqual(keys(call('pickLinks', shuffled(links, seed), 's1', 6)), base);
  }],
  ['pickLinks does not mutate its input', () => {
    const links = Object.freeze([L('a', 'b', 'imports', 1), L('c', 'd', 'imports', 2)]);
    assert.strictEqual(call('pickLinks', links, null, 1).length, 1);
  }],

  ['labelNodes on empty input or n 0 gives an empty list', () => {
    assert.deepStrictEqual(call('labelNodes', [], 3), []);
    assert.deepStrictEqual(call('labelNodes', [{ id: 'a', val: 1 }], 0), []);
  }],
  ['labelNodes returns the n largest ids ordered by val descending', () => {
    const nodes = [{ id: 'a', val: 1 }, { id: 'b', val: 9 }, { id: 'c', val: 5 }, { id: 'd', val: 7 }];
    assert.deepStrictEqual(call('labelNodes', nodes, 2), ['b', 'd']);
    assert.deepStrictEqual(call('labelNodes', nodes, 10), ['b', 'd', 'c', 'a']);
  }],
  ['labelNodes breaks val ties by id and is stable under shuffling', () => {
    const nodes = [{ id: 'c', val: 4 }, { id: 'a', val: 4 }, { id: 'b', val: 4 }, { id: 'z', val: 9 }];
    assert.deepStrictEqual(call('labelNodes', nodes, 3), ['z', 'a', 'b']);
    for (const seed of [1, 2, 3]) assert.deepStrictEqual(call('labelNodes', shuffled(nodes, seed), 3), ['z', 'a', 'b']);
  }]
];

let failed = 0;
for (const [name, fn] of cases) {
  try {
    fn();
    console.log('ok   ' + name);
  } catch (e) {
    failed++;
    console.log('FAIL ' + name + ': ' + String(e.message).split('\n')[0]);
  }
}
if (failed) process.exit(1);
