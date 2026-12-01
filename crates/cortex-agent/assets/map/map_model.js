// Builds the stable node objects (files and their symbols), folder or cluster
// colors, ownership of symbols by files, and fan-in. Node objects live as long
// as the page so the layout keeps their positions across re-renders.
var PALETTE = ['#4e79a7', '#f28e2b', '#e15759', '#76b7b2', '#59a14f',
  '#edc948', '#b07aa1', '#ff9da7', '#9c755f', '#bab0ac', '#2b8a9e', '#8cb63c'];

function topSegment(name, depth) { return String(name).split('/').slice(0, depth).join('/'); }

// a monorepo has one top folder: go one level deeper until there are a few colors
function colorDepth(names) {
  for (var d = 1; d < 3; d++) {
    var tops = new Set(names.map(function (n) { return topSegment(n, d); }));
    if (tops.size >= 5) { return d; }
  }
  return 3;
}

function groupKey(path) {
  var i = String(path).indexOf('/');
  return i > 0 ? String(path).slice(0, i) : '(root)';
}

function makeNode(n, isFile) {
  var path = String(n.path == null ? n.id : n.path);
  return {
    id: n.id, kind: String(n.kind), name: String(n.name == null ? n.id : n.name),
    path: path, line: n.line, isFile: isFile, file: n.id, group: '', color: '#888',
    fanSet: new Set(), fanIn: 0, val: 1, expanded: false, symbols: [], gnode: null
  };
}

// one node per group in big-repo mode; its size grows with the file count
function makeGroupNodes(defs, nodes, colorOf) {
  return defs.map(function (d) {
    var g = {
      id: 'group:' + d.name, kind: 'group', name: d.name, path: d.name, line: 0,
      isFile: false, isGroup: true, file: '', group: d.name,
      color: colorOf.get(d.name) || '#888', count: d.count, files: [],
      fanSet: new Set(), fanIn: 0, val: 1 + 2 * Math.sqrt(d.count),
      expanded: false, symbols: []
    };
    d.files.forEach(function (id) {
      var f = nodes.get(id);
      if (f) { f.gnode = g; g.files.push(f); }
    });
    return g;
  });
}

function clusterNames(raw) {
  var of = new Map();
  raw.clusters.forEach(function (c) {
    if (typeof c.name !== 'string' || !Array.isArray(c.files)) { return; }
    c.files.forEach(function (id) { if (!of.has(id)) { of.set(id, c.name); } });
  });
  return of;
}

// parent -> child pairs from contains edges and the optional container field
function containPairs(raw) {
  var pairs = [];
  raw.edges.forEach(function (e) {
    if (e.kind === 'contains') { pairs.push([e.from, e.to]); }
  });
  raw.nodes.forEach(function (n) {
    if (n.container != null) { pairs.push([n.container, n.id]); }
  });
  return pairs;
}

function assignOwners(pairs, nodes, owner) {
  var changed = true;
  var passes = 0;
  while (changed && passes <= nodes.size + 1) {
    changed = false;
    passes += 1;
    pairs.forEach(function (p) {
      var child = nodes.get(p[1]);
      if (!child || child.kind === 'file' || owner.has(p[1]) || p[0] === p[1]) { return; }
      var parent = nodes.get(p[0]);
      if (!parent) { return; }
      var file = parent.kind === 'file' ? p[0] : owner.get(p[0]);
      if (file != null) { owner.set(p[1], file); changed = true; }
    });
  }
}

// distinct files reaching a file or one of its symbols; same-file use is not fan-in
function addFanIn(nodes, e) {
  var from = nodes.get(e.from);
  var to = nodes.get(e.to);
  if (!from || !to || from.file === to.file) { return; }
  nodes.get(to.file).fanSet.add(from.file);
  if (!to.isFile) { to.fanSet.add(from.file); }
}

function buildModel(raw) {
  var rawById = new Map();
  raw.nodes.forEach(function (n) {
    if (n.id != null && !rawById.has(n.id)) { rawById.set(n.id, n); }
  });
  var owner = new Map();
  assignOwners(containPairs(raw), rawById, owner);

  var nodes = new Map();
  var files = [];
  var clusterOf = clusterNames(raw);
  rawById.forEach(function (n) {
    if (n.kind !== 'file') { return; }
    var gn = makeNode(n, true);
    gn.group = clusterOf.get(n.id) || groupKey(gn.path);
    nodes.set(n.id, gn);
    files.push(gn);
  });
  var mode = chooseMode(files.length);
  var groupDefs = mode === 'groups' ? adaptiveGroups(raw, 40) : [];
  if (mode === 'groups') {
    var gof = groupOf(groupDefs);
    files.forEach(function (f) { f.group = gof(f.id) || f.group; });
  }
  rawById.forEach(function (n, id) {
    var f = nodes.get(owner.get(id));
    if (n.kind === 'file' || !f) { return; }
    var gn = makeNode(n, false);
    gn.file = f.id;
    gn.group = f.group;
    nodes.set(id, gn);
    f.symbols.push(gn);
  });

  var groups = [];
  files.forEach(function (f) { if (groups.indexOf(f.group) < 0) { groups.push(f.group); } });
  groups.sort();
  // adaptive groups share the color of their top-level folder
  var depth = mode === 'groups' ? colorDepth(groups) : 0;
  var colorKey = depth ? function (g) { return topSegment(g, depth); } : String;
  var tops = [];
  groups.forEach(function (g) { if (tops.indexOf(colorKey(g)) < 0) { tops.push(colorKey(g)); } });
  var colorOf = new Map();
  groups.forEach(function (g) { colorOf.set(g, PALETTE[tops.indexOf(colorKey(g)) % PALETTE.length]); });
  nodes.forEach(function (gn) { gn.color = colorOf.get(gn.group) || '#888'; });
  var groupNodes = makeGroupNodes(groupDefs, nodes, colorOf);

  var edges = [];
  raw.edges.forEach(function (e) {
    if (e.kind !== 'contains') { edges.push({ e: e, kind: String(e.kind), ev: evidenceOf(e) }); }
  });
  raw.http.forEach(function (h) {
    edges.push({ e: h, kind: 'http', ev: evidenceOf(h) });
  });
  edges.forEach(function (x) { addFanIn(nodes, x.e); });
  nodes.forEach(function (gn) {
    gn.fanIn = gn.fanSet.size;
    gn.val = gn.isFile ? 1 + 2 * Math.sqrt(gn.fanIn) : 0.5 + 0.5 * gn.fanIn;
  });
  groupNodes.forEach(function (g) {
    // files of other groups that reach this group: hubs stand out by size
    var fan = new Set();
    g.files.forEach(function (f) { f.fanSet.forEach(function (x) { fan.add(x); }); });
    g.files.forEach(function (f) { fan.delete(f.id); });
    g.fanIn = fan.size;
    g.val = 2 + 1.6 * Math.sqrt(g.count) + 1.2 * Math.sqrt(g.fanIn);
  });
  return {
    nodes: nodes, files: files, groups: groups, colorOf: colorOf, edges: edges,
    mode: mode, groupNodes: groupNodes
  };
}
