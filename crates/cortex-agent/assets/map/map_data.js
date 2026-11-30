// Turns the embedded JSON into force-graph data: file nodes and the edges
// between them. Pure functions, no DOM writes.
function readMapData() {
  var el = document.getElementById('map-data');
  var raw = {};
  try { raw = JSON.parse(el.textContent); } catch (e) { raw = {}; }
  return {
    nodes: Array.isArray(raw.nodes) ? raw.nodes : [],
    edges: Array.isArray(raw.edges) ? raw.edges : []
  };
}

function fileGraph(raw) {
  var ids = new Set();
  var nodes = [];
  raw.nodes.forEach(function (n) {
    if (n && n.kind === 'file' && !ids.has(n.id)) {
      ids.add(n.id);
      nodes.push({ id: n.id, path: String(n.path || n.id) });
    }
  });
  var links = [];
  raw.edges.forEach(function (e) {
    if (e && ids.has(e.from) && ids.has(e.to)) {
      links.push({ source: e.from, target: e.to, kind: e.kind });
    }
  });
  return { nodes: nodes, links: links };
}
