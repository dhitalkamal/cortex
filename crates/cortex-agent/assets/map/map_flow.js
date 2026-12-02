// Pure helpers for the problems and flows overlay: which nodes carry a mark,
// which edges sit in a cycle, what an entry point reaches. They take the
// plain lists from readMapData (or the raw data object) and never touch the DOM.
var MARK_KINDS = ['cycle', 'hot_spot', 'dead_code'];
var FLOW_KINDS = ['imports', 'calls', 'references', 'inherits', 'http'];

function listOf(v) { return Array.isArray(v) ? v : []; }

function knownIds(data) {
  var ids = new Set();
  listOf(data.nodes).forEach(function (n) { if (n && n.id != null) { ids.add(n.id); } });
  return ids;
}

function addMark(marks, id, kind) {
  var kinds = marks[id] || (marks[id] = []);
  if (kinds.indexOf(kind) < 0) { kinds.push(kind); kinds.sort(); }
}

// node id -> sorted unique kinds; unknown ids and unknown kinds are dropped.
// A second argument is accepted for call-site symmetry and not used.
function problemMarks(data) {
  var known = knownIds(data);
  var marks = {};
  listOf(data.problems).forEach(function (p) {
    if (!p || MARK_KINDS.indexOf(p.kind) < 0) { return; }
    listOf(p.nodes).forEach(function (id) { if (known.has(id)) { addMark(marks, id, p.kind); } });
  });
  listOf(data.dead_code).forEach(function (id) { if (known.has(id)) { addMark(marks, id, 'dead_code'); } });
  return marks;
}

// marks moved onto the id owner(id) names, merged with that node's own
function liftMarks(marks, owner) {
  var out = {};
  Object.keys(marks).forEach(function (id) {
    marks[id].forEach(function (kind) { addMark(out, owner(id), kind); });
  });
  return out;
}

// [from, to] pairs of non-contains edges with both ends in one cycle
function cycleEdgePairs(data) {
  var cycles = listOf(data.problems).filter(function (p) { return p && p.kind === 'cycle'; })
    .map(function (p) { return new Set(listOf(p.nodes)); });
  var pairs = [];
  listOf(data.edges).forEach(function (e) {
    if (!e || e.kind === 'contains') { return; }
    var inside = cycles.some(function (c) { return c.has(e.from) && c.has(e.to); });
    if (inside) { pairs.push([e.from, e.to]); }
  });
  return pairs;
}

function cycleLinkKeys(data) {
  var keys = [];
  cycleEdgePairs(data).forEach(function (p) {
    var k = p[0] + '->' + p[1];
    if (keys.indexOf(k) < 0) { keys.push(k); }
  });
  return keys.sort();
}

// sorted ids reachable from start, all ids lifted through owner
function reachableFrom(start, edges, owner) {
  var next = new Map();
  listOf(edges).forEach(function (e) {
    if (!e || FLOW_KINDS.indexOf(e.kind) < 0) { return; }
    var a = owner(e.from);
    if (!next.has(a)) { next.set(a, []); }
    next.get(a).push(owner(e.to));
  });
  var first = owner(start);
  var seen = new Set([first]);
  var queue = [first];
  while (queue.length) {
    (next.get(queue.shift()) || []).forEach(function (t) {
      if (!seen.has(t)) { seen.add(t); queue.push(t); }
    });
  }
  return Array.from(seen).sort();
}

function entryOptions(data) {
  var byId = new Map();
  listOf(data.nodes).forEach(function (n) { if (n && n.id != null) { byId.set(n.id, n); } });
  var seen = new Set();
  var out = [];
  listOf(data.entry_points).forEach(function (id) {
    var n = byId.get(id);
    if (!n || seen.has(id)) { return; }
    seen.add(id);
    var label = n.kind === 'file' ? (n.path == null ? id : n.path) : (n.name == null ? id : n.name);
    out.push({ id: id, label: String(label) });
  });
  return out.sort(function (a, b) { return a.id < b.id ? -1 : a.id > b.id ? 1 : 0; });
}
