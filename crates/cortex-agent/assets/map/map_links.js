// Turns the model plus the current filters into the visible links: edges are
// lifted to the file when it is collapsed, attached to the symbol when
// expanded, and edges between the same endpoints with the same kind and
// confidence are merged into one link that keeps all their evidence.
var EDGE_KINDS = ['imports', 'calls', 'references', 'inherits', 'http'];

function visibleEnd(model, id) {
  var gn = model.nodes.get(id);
  if (!gn) { return null; }
  if (gn.isFile) { return gn; }
  var file = model.nodes.get(gn.file);
  return file && file.expanded ? gn : file;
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
    var key = JSON.stringify([a.id, b.id, x.kind, conf]);
    var link = merged.get(key);
    if (!link) {
      link = { source: a.id, target: b.id, kind: x.kind, confidence: conf, evidence: [] };
      merged.set(key, link);
      links.push(link);
    }
    link.evidence.push(x.ev);
  });
  model.files.forEach(function (f) {
    if (!f.expanded) { return; }
    f.symbols.forEach(function (s) {
      links.push({ source: f.id, target: s.id, kind: 'contains', confidence: 'exact', evidence: [] });
    });
  });
  return links;
}

function visibleNodes(model) {
  var out = [];
  model.files.forEach(function (f) {
    out.push(f);
    if (f.expanded) { f.symbols.forEach(function (s) { out.push(s); }); }
  });
  return out;
}
