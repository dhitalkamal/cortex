// Harness for map_view_logic.rs: loads the page's plain browser scripts (all
// but map_view.js) into one vm context and checks map_select.js helpers, the
// folder palette and placeLabels. Runs every case, prints one line each,
// exits 1 if any failed.
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const assert = require('assert');

const dir = process.argv[2];
const ORDER = ['map_data.js', 'map_model.js', 'map_links.js', 'map_flow.js', 'map_groups.js', 'map_focus.js', 'map_ui.js', 'map_select.js', 'map_labels.js'];
const stub = { getElementById: () => null, querySelectorAll: () => [], createElement: () => ({}) };
const ctx = vm.createContext({ document: stub, window: {}, ForceGraph3D: () => ({}), console });
for (const f of ORDER) {
  const p = path.join(dir, f);
  if (fs.existsSync(p)) vm.runInContext(fs.readFileSync(p, 'utf8'), ctx, { filename: f });
}
const lookup = (name) => vm.runInContext('typeof ' + name + ' !== "undefined" ? ' + name + ' : undefined', ctx);
// results come from another realm; round-trip for strict compares.
const norm = (out) => (out === undefined ? undefined : JSON.parse(JSON.stringify(out)));
const raw = (name, ...args) => {
  const fn = lookup(name);
  assert.strictEqual(typeof fn, 'function', 'function ' + name + ' is not defined');
  return fn(...args);
};
const call = (name, ...args) => norm(raw(name, ...args));

const L = (source, target, kind, weight) => ({
  source, target, kind: kind || 'imports',
  evidence: Array.from({ length: weight === undefined ? 1 : weight }, (_, i) => ({ line: i }))
});
const N = (id, val, gnode) => ({ id, val, gnode });
const pad = (i) => String(i).padStart(2, '0');

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const dist = (a, b) => Math.sqrt(rgb(a).reduce((s, v, i) => s + (v - rgb(b)[i]) ** 2, 0));
const palette = () => Array.from(lookup('PALETTE') || []);

const P = (id, x, w, pinned, y) => ({ id, x, y: y === undefined ? 100 : y, w, pinned: !!pinned });
const place = (items) => call('placeLabels', items, 800, 600);

const cases = [
  ['brightSet holds the focus and its neighbours, string or object ends', () => {
    const links = [L('a', 'b'), { source: { id: 'c' }, target: { id: 'a' }, kind: 'imports', evidence: [] }, L('x', 'y')];
    const out = raw('brightSet', links, new Set(['a']));
    assert.deepStrictEqual(Array.from(out).sort(), ['a', 'b', 'c']);
  }],
  ['brightSet with an empty focus is empty', () => {
    assert.strictEqual(raw('brightSet', [L('a', 'b')], new Set()).size, 0);
  }],
  ['drawnLinks in groups mode caps at 60 by strength', () => {
    const links = Array.from({ length: 70 }, (_, i) => L('s' + pad(i), 't' + pad(i), 'imports', i + 1));
    const set = raw('drawnLinks', links, 'groups');
    assert.strictEqual(set.size, 60);
    assert.deepStrictEqual(links.filter((l) => set.has(l)).map((l) => l.source), links.slice(10).map((l) => l.source));
  }],
  ['drawnLinks in files mode caps at 150', () => {
    const links = Array.from({ length: 200 }, (_, i) => L('s' + i, 't' + i, 'imports', 1));
    assert.strictEqual(raw('drawnLinks', links, 'files').size, 150);
    assert.strictEqual(raw('drawnLinks', links, 'other').size, 150);
  }],
  ['drawnLinks always keeps contains links on top of the cap', () => {
    const real = Array.from({ length: 70 }, (_, i) => L('s' + i, 't' + i, 'imports', 1));
    const contains = [L('f', 'f::x', 'contains', 0), L('g', 'g::y', 'contains', 0)];
    const set = raw('drawnLinks', [...real, ...contains], 'groups');
    assert.strictEqual(set.size, 62);
    assert.ok(contains.every((l) => set.has(l)));
  }],
  ['labelIdsFor with a selection gives its 14 biggest neighbours', () => {
    const shown = [N('sel', 99, 'g')];
    const links = [];
    for (let i = 0; i < 16; i++) {
      shown.push(N('n' + pad(i), i, 'g'));
      links.push(L('sel', 'n' + pad(i)));
    }
    shown.push(N('far', 500, 'g'));
    const out = call('labelIdsFor', shown, links, 'sel', 'files', null);
    assert.deepStrictEqual(out, Array.from({ length: 14 }, (_, i) => 'n' + pad(15 - i)));
  }],
  ['labelIdsFor with a focus group gives its 14 biggest nodes', () => {
    const shown = [N('out', 900, 'other')];
    for (let i = 0; i < 16; i++) shown.push(N('m' + pad(i), i, 'grp'));
    const out = call('labelIdsFor', shown, [], null, 'files', 'grp');
    assert.deepStrictEqual(out, Array.from({ length: 14 }, (_, i) => 'm' + pad(15 - i)));
  }],
  ['labelIdsFor otherwise gives 25 in groups mode and 20 in files mode, val desc then id', () => {
    const shown = Array.from({ length: 30 }, (_, i) => N('k' + pad(i), i % 3, 'g'));
    const want = shown.slice().sort((a, b) => b.val - a.val || (a.id < b.id ? -1 : 1)).map((n) => n.id);
    assert.deepStrictEqual(call('labelIdsFor', shown, [], null, 'groups', null), want.slice(0, 25));
    assert.deepStrictEqual(call('labelIdsFor', shown, [], null, 'files', null), want.slice(0, 20));
  }],

  ['PALETTE has at least 10 #rrggbb colors', () => {
    const p = palette();
    assert.ok(p.length >= 10, 'only ' + p.length + ' colors');
    p.forEach((c) => assert.match(c, /^#[0-9a-f]{6}$/i));
  }],
  ['PALETTE colors are pairwise at least 30 apart', () => {
    const p = palette();
    assert.ok(p.length > 0, 'PALETTE is empty');
    const bad = [];
    for (let i = 0; i < p.length; i++) for (let j = i + 1; j < p.length; j++) if (dist(p[i], p[j]) < 30) bad.push(p[i] + '/' + p[j]);
    assert.deepStrictEqual(bad, []);
  }],
  ['PALETTE keeps 90 away from the cycle, hot_spot and entry marks', () => {
    const marks = lookup('MARK_COLORS');
    const p = palette();
    assert.ok(p.length > 0, 'PALETTE is empty');
    const bad = [];
    for (const m of ['cycle', 'hot_spot', 'entry']) {
      for (const c of p) if (dist(c, marks[m]) < 90) bad.push(c + ' near ' + m + ' (' + Math.round(dist(c, marks[m])) + ')');
    }
    assert.deepStrictEqual(bad, []);
  }],

  ['placeLabels on empty input draws nothing', () => {
    assert.deepStrictEqual(place([]), []);
  }],
  ['placeLabels keeps labels that do not overlap', () => {
    assert.deepStrictEqual(place([P('a', 100, 40), P('b', 300, 40), P('c', 500, 40)]), ['a', 'b', 'c']);
  }],
  ['placeLabels drops an overlapping lower priority label', () => {
    assert.deepStrictEqual(place([P('a', 100, 60), P('b', 120, 60), P('c', 400, 60)]), ['a', 'c']);
  }],
  ['placeLabels drops a label adjacent within the padding', () => {
    // boxes span x +- 34 (w 60 plus 4 padding); centers 100 and 160 leave a 8 px gap
    // for the unpadded text, so any center distance under 68 overlaps
    assert.deepStrictEqual(place([P('a', 100, 60), P('b', 167, 60)]), ['a']);
    assert.deepStrictEqual(place([P('a', 100, 60), P('b', 170, 60)]), ['a', 'b']);
  }],
  ['placeLabels drops a label close below within the vertical padding', () => {
    assert.deepStrictEqual(place([P('a', 100, 60, false, 100), P('b', 100, 60, false, 120)]), ['a']);
    assert.deepStrictEqual(place([P('a', 100, 60, false, 100), P('b', 100, 60, false, 130)]), ['a', 'b']);
  }],
  ['placeLabels drops labels entirely offscreen but keeps partly visible ones', () => {
    const out = place([P('left', -100, 40), P('right', 1000, 40), P('edge', 5, 40), P('below', 300, 40, false, 700)]);
    assert.deepStrictEqual(out, ['edge']);
  }],
  ['placeLabels keeps a pinned label even when it overlaps, and it blocks later ones', () => {
    assert.deepStrictEqual(place([P('a', 100, 60), P('p', 110, 60, true), P('c', 130, 60), P('d', 500, 60)]), ['a', 'p', 'd']);
  }],
  ['placeLabels returns ids in input order', () => {
    assert.deepStrictEqual(place([P('z', 600, 40), P('m', 100, 40), P('a', 350, 40)]), ['z', 'm', 'a']);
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
