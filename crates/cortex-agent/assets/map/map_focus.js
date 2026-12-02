// Pure helpers for focusing the map on one node: which ids touch it, which
// links to draw under a cap (all links of the focus plus the strongest rest),
// and which nodes get a label. Link ends may be ids or node objects, because
// the graph library replaces ids with objects after layout.
function endId(end) { return end !== null && typeof end === 'object' ? end.id : end; }

function neighborIds(links, id) {
  var set = new Set();
  listOf(links).forEach(function (l) {
    var a = endId(l.source);
    var b = endId(l.target);
    if (a === id && b !== id) { set.add(b); }
    if (b === id && a !== id) { set.add(a); }
  });
  return Array.from(set).sort(cmpStr);
}

function linkWeight(l) { return Array.isArray(l.evidence) ? l.evidence.length : 0; }

// links touching focus always stay; the cap fills the rest by weight, ties by
// source, target, kind. Result keeps the input order.
function pickLinks(links, focus, cap) {
  var all = listOf(links);
  var chosen = new Set();
  all.forEach(function (l) {
    if (focus != null && (endId(l.source) === focus || endId(l.target) === focus)) { chosen.add(l); }
  });
  var room = cap - chosen.size;
  if (room > 0) {
    all.filter(function (l) { return !chosen.has(l); })
      .sort(function (x, y) {
        return linkWeight(y) - linkWeight(x) || cmpStr(String(endId(x.source)), String(endId(y.source))) ||
          cmpStr(String(endId(x.target)), String(endId(y.target))) || cmpStr(String(x.kind), String(y.kind));
      })
      .slice(0, room)
      .forEach(function (l) { chosen.add(l); });
  }
  return all.filter(function (l) { return chosen.has(l); });
}

// ids of the n biggest nodes (by val), ties by id
function labelNodes(nodes, n) {
  return listOf(nodes).slice()
    .sort(function (a, b) { return (b.val - a.val) || cmpStr(a.id, b.id); })
    .slice(0, Math.max(0, n))
    .map(function (x) { return x.id; });
}
