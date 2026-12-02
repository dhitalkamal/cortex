// Layout and camera helpers: force tuning (big groups push apart, a weak pull
// keeps islands near the middle), where symbols appear around a file, and the
// fly-to for search. Nothing here keeps state of its own.
function gravity(k) {
  var ns = [];
  function force(alpha) {
    ns.forEach(function (n) {
      if (n.gnode && n.gnode.anchor) { return; }
      n.vx -= n.x * k * alpha; n.vy -= n.y * k * alpha; n.vz -= n.z * k * alpha;
    });
  }
  force.initialize = function (x) { ns = x; };
  return force;
}

// the files of an opened group stay around the spot where the group was, so
// the group reads as one cluster instead of spreading over the whole graph
function cohesion(k) {
  var ns = [];
  function force(alpha) {
    ns.forEach(function (n) {
      var a = n.gnode && n.gnode.anchor;
      if (!a) { return; }
      // scaled by alpha like the charge force, or the pull wins once it cools and the files collapse
      var s = k * alpha;
      n.vx += (a.x - n.x) * s; n.vy += (a.y - n.y) * s; n.vz += (a.z - n.z) * s;
    });
  }
  force.initialize = function (x) { ns = x; };
  return force;
}

function endOf(x) { return x !== null && typeof x === 'object' ? x : {}; }

function tuneLayout(graph, mode) {
  graph.d3Force('charge').strength(function (n) { return n.isGroup ? -50 - 15 * n.val : -90; });
  graph.d3Force('link').distance(function (l) { return l.kind === 'contains' ? 12 : l.grouped ? 70 : 30; });
  graph.d3Force('gravity', gravity(mode === 'groups' ? 0.2 : 0.02));
  // a file linked to an outside group must not be dragged out of its own cluster
  graph.d3Force('link').strength(function (l) {
    return !!endOf(l.source).isGroup !== !!endOf(l.target).isGroup ? 0.03 : 0.15;
  });
  graph.d3Force('cohesion', cohesion(0.5));
}

function placeSymbols(n) {
  n.symbols.forEach(function (s, i) {
    var a = (2 * Math.PI * i) / n.symbols.length;
    s.x = (n.x || 0) + 12 * Math.cos(a);
    s.y = (n.y || 0) + 12 * Math.sin(a);
    s.z = (n.z || 0) + (i % 2 ? 4 : -4);
    s.vx = 0; s.vy = 0; s.vz = 0;
  });
}

function matchedIds(shown, matches, max) {
  return shown.filter(function (n) { return matches.has(n.id); }).slice(0, max).map(function (n) { return n.id; });
}

function flyToNode(graph, n) {
  if (!isFinite(n.x) || !isFinite(n.y) || !isFinite(n.z)) { return; }
  var len = Math.hypot(n.x, n.y, n.z);
  var k = len > 0 ? 1 + 80 / len : 1;
  var pos = len > 0 ? { x: n.x * k, y: n.y * k, z: n.z * k } : { x: 0, y: 0, z: 80 };
  graph.cameraPosition(pos, n, 800);
}

// ids of nodes whose name or path contains the lowercase query, and of their groups
function queryMatches(model, query) {
  var out = new Set();
  model.nodes.forEach(function (n, id) {
    if ((n.name + '\n' + n.path).toLowerCase().indexOf(query) >= 0) {
      out.add(id);
      if (n.gnode) { out.add(n.gnode.id); }
    }
  });
  model.groupNodes.forEach(function (g) {
    if (g.name.toLowerCase().indexOf(query) >= 0) { out.add(g.id); }
  });
  return out;
}

// cycle edges keyed by their raw ends and by their files (collapsed view)
function cycleKeySet(data, fileOf) {
  var keys = new Set();
  cycleEdgePairs(data).forEach(function (p) {
    keys.add(p[0] + '\u0000' + p[1]);
    keys.add(fileOf(p[0]) + '\u0000' + fileOf(p[1]));
  });
  return keys;
}

// computed once: a group node shows the marks of all its files
function groupIdOf(model) {
  return function (id) {
    var f = model.nodes.get(id);
    return f && f.gnode ? f.gnode.id : id;
  };
}

// opening a group pushes every other node away from it, so its files get a
// clear patch of space instead of landing among the neighbours
function openRoom(g, shown) {
  var a = g.anchor;
  if (!a) { return; }
  var push = 60 + 6 * Math.sqrt(g.count);
  shown.forEach(function (n, i) {
    if (n.gnode === g || n === g || !isFinite(n.x)) { return; }
    var dx = n.x - a.x, dy = n.y - a.y, dz = n.z - a.z;
    var d = Math.hypot(dx, dy, dz);
    if (d < 1) { dx = Math.cos(i); dy = Math.sin(i); dz = 0; d = 1; }
    var k = 1 + push / d;
    n.x = a.x + dx * k; n.y = a.y + dy * k; n.z = a.z + dz * k;
  });
}
