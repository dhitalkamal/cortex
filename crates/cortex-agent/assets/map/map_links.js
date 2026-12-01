// Turns the model plus the current filters into the visible links: edges are
// lifted to the file when it is collapsed, attached to the symbol when
// expanded, and edges between the same endpoints with the same kind and
// confidence are merged into one link that keeps all their evidence.
var EDGE_KINDS = ['imports', 'calls', 'references', 'inherits', 'http'];

function visibleEnd(model, id) {
  var gn = model.nodes.get(id);
  if (!gn) { return null; }
  var file = gn.isFile ? gn : model.nodes.get(gn.file);
  if (!file) { return null; }
  if (file.gnode && !file.gnode.expanded) { return file.gnode; }
  if (gn.isFile) { return gn; }
  return file.expanded ? gn : file;
}

function confidenceOf(e) {
  return e.confidence === 'possible' ? 'possible' : 'exact';
}

function edgeShown(x, state) {
  if (state.kinds[x.kind] === false) { return false; }
  return confidenceOf(x.e) === 'exact' || state.possible;
}

function buildLinks(model, state) {
  var merged = new Map();
  var links = [];
  model.edges.forEach(function (x) {
    if (!edgeShown(x, state)) { return; }
    var a = visibleEnd(model, x.e.from);
    var b = visibleEnd(model, x.e.to);
    if (!a || !b || a === b) { return; }
    var conf = confidenceOf(x.e);
    var key = a.id + '\u0000' + b.id + '\u0000' + x.kind + '\u0000' + conf;
    var link = merged.get(key);
    if (!link) {
      link = {
        source: a.id, target: b.id, kind: x.kind, confidence: conf, evidence: [],
        grouped: !!(a.isGroup || b.isGroup)
      };
      merged.set(key, link);
      links.push(link);
    }
    link.evidence.push(x.ev);
  });
  model.files.forEach(function (f) {
    if (!f.expanded || (f.gnode && !f.gnode.expanded)) { return; }
    f.symbols.forEach(function (s) {
      links.push({ source: f.id, target: s.id, kind: 'contains', confidence: 'exact', evidence: [] });
    });
  });
  return links;
}

function visibleFile(f, out) {
  out.push(f);
  if (f.expanded) { f.symbols.forEach(function (s) { out.push(s); }); }
}

// in group mode: a node per collapsed group, the files of expanded ones
function visibleNodes(model) {
  var out = [];
  if (model.mode !== 'groups') {
    model.files.forEach(function (f) { visibleFile(f, out); });
    return out;
  }
  model.groupNodes.forEach(function (g) {
    if (g.expanded) { g.files.forEach(function (f) { visibleFile(f, out); }); } else { out.push(g); }
  });
  return out;
}

// files appear on a spiral around their group node so the graph does not jump
function placeGroupFiles(g) {
  g.anchor = { x: g.x || 0, y: g.y || 0, z: g.z || 0 };
  g.files.forEach(function (f, i) {
    var r = 10 + 5 * Math.sqrt(i);
    var a = i * 2.4;
    f.x = (g.x || 0) + r * Math.cos(a);
    f.y = (g.y || 0) + r * Math.sin(a);
    f.z = (g.z || 0) + ((i % 3) - 1) * 4;
    f.vx = 0; f.vy = 0; f.vz = 0;
  });
}

// a collapsing group node takes the middle of its files
function settleGroupNode(g) {
  g.anchor = null;
  var sum = [0, 0, 0];
  var k = 0;
  g.files.forEach(function (f) {
    if (isFinite(f.x) && isFinite(f.y) && isFinite(f.z)) {
      sum[0] += f.x; sum[1] += f.y; sum[2] += f.z; k += 1;
    }
  });
  if (k === 0) { return; }
  g.x = sum[0] / k; g.y = sum[1] / k; g.z = sum[2] / k;
  g.vx = 0; g.vy = 0; g.vz = 0;
}
