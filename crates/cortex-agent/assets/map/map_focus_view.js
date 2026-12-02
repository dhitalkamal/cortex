// Group focus and selection look: what dims, how big nodes draw, the camera
// frame for an opened group. Pure over the nodes it is given, so the view
// stays small.
var DIM_OTHER = 0.25;
var DIM_FAR = 0.12;
var FILE_SCALE = 0.6;
var FILE_VAL_CAP = 8;
var FAR_SCALE = 0.15;

// files of an opened group draw small next to group nodes so a cloud of them
// never fills the screen; with a selection the far nodes shrink too
function sizedVal(n, base, focusGroup, far) {
  var v = base;
  if (n.isFile && focusGroup) { v = Math.min(base, FILE_VAL_CAP) * FILE_SCALE; }
  if (n.isGroup && focusGroup) { v = base * 0.5; }
  return far ? v * FAR_SCALE : v;
}

// true for the nodes that stay bright while a group is the focus
function inFocusGroup(n, g) { return !g || n.gnode === g || n === g; }

// {center, radius} of the nodes with finite positions, radius at least minR
function cloudOf(nodes, minR) {
  var ok = nodes.filter(function (n) { return isFinite(n.x) && isFinite(n.y) && isFinite(n.z); });
  if (ok.length === 0) { return null; }
  var c = { x: 0, y: 0, z: 0 };
  ok.forEach(function (n) { c.x += n.x; c.y += n.y; c.z += n.z; });
  c.x /= ok.length; c.y /= ok.length; c.z /= ok.length;
  var r = minR;
  ok.forEach(function (n) { r = Math.max(r, Math.hypot(n.x - c.x, n.y - c.y, n.z - c.z)); });
  return { center: c, radius: r };
}

// flies the camera to look at the cloud of an opened group from the current
// direction, far enough that the cloud fills about half the view
function frameGroup(graph, g) {
  var cloud = cloudOf(g.files, 40);
  if (!cloud) { return; }
  var c = cloud.center;
  var cam = graph.cameraPosition();
  var d = { x: cam.x - c.x, y: cam.y - c.y, z: cam.z - c.z };
  var len = Math.hypot(d.x, d.y, d.z);
  if (len < 1) { d = { x: 0, y: 0, z: 1 }; len = 1; }
  var dist = cloud.radius * 3.8 + 30;
  graph.cameraPosition({ x: c.x + d.x / len * dist, y: c.y + d.y / len * dist, z: c.z + d.z / len * dist }, c, 900);
}

// "2 imports, 1 calls" style counts of the non-contains links touching id
function kindCounts(links, id) {
  var counts = {};
  links.forEach(function (l) {
    if (l.kind === 'contains' || (endId(l.source) !== id && endId(l.target) !== id)) { return; }
    counts[l.kind] = (counts[l.kind] || 0) + 1;
  });
  var parts = Object.keys(counts).sort().map(function (k) { return counts[k] + ' ' + k; });
  return parts.length ? 'links: ' + parts.join(', ') : 'no visible links';
}

// ids of the group nodes holding at least one reached file
function groupsReaching(model, reached) {
  var out = new Set();
  if (!reached) { return out; }
  model.groupNodes.forEach(function (g) {
    if (g.files.some(function (f) { return reached.has(f.id); })) { out.add(g.id); }
  });
  return out;
}

// a checkbox that may be missing from the markup: returns its state (true
// when absent) and calls onChange(checked) on every change
function bindBox(id, onChange) {
  var box = document.getElementById(id);
  if (box) { box.addEventListener('change', function () { onChange(box.checked); }); }
  return !box || box.checked;
}
