// Reads the embedded JSON into plain lists. Anything malformed is dropped so
// later code never has to check types.
function onlyObjects(v) {
  return Array.isArray(v) ? v.filter(function (x) { return x && typeof x === 'object'; }) : [];
}

function readMapData() {
  var raw = {};
  try { raw = JSON.parse(document.getElementById('map-data').textContent); } catch (e) { raw = {}; }
  if (!raw || typeof raw !== 'object') { raw = {}; }
  return {
    nodes: onlyObjects(raw.nodes),
    edges: onlyObjects(raw.edges),
    http: onlyObjects(raw.http_links),
    clusters: onlyObjects(raw.clusters),
    problems: onlyObjects(raw.problems),
    entry_points: Array.isArray(raw.entry_points) ? raw.entry_points : [],
    dead_code: Array.isArray(raw.dead_code) ? raw.dead_code : []
  };
}

function evidenceOf(e) {
  return {
    path: String(e.path == null ? '' : e.path),
    line: e.line,
    column: e.column,
    snippet: typeof e.snippet === 'string' ? e.snippet : ''
  };
}
