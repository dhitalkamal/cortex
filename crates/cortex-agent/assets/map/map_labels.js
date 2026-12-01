// HTML labels over the canvas for the biggest nodes and the focused one. Each
// label is a div filled with textContent, positioned every frame from the
// node's screen coordinates, and dropped when it is behind the camera,
// offscreen, or would overlap a bigger label already placed.

// ids of the items to draw, in input order. Items are {id, x, y, w, pinned}
// (screen center and estimated text width). Pinned ones always stay and block
// later ones; the others drop when offscreen or when they touch a placed box.
function placeLabels(items, width, height) {
  var placed = [];
  var out = [];
  items.forEach(function (it) {
    var hw = it.w / 2 + 4;
    var box = { l: it.x - hw, r: it.x + hw, t: it.y - 14, b: it.y + 14 };
    if (box.r < 0 || box.l > width || box.b < 0 || box.t > height) { return; }
    var clash = !it.pinned && placed.some(function (o) {
      return box.l < o.r && box.r > o.l && box.t < o.b && box.b > o.t;
    });
    if (clash) { return; }
    placed.push(box);
    out.push(it.id);
  });
  return out;
}

function createLabels(host, getGraph) {
  var layer = document.createElement('div');
  layer.id = 'map-labels';
  host.appendChild(layer);
  var els = new Map();
  var nodes = [];
  var wanted = new Set();
  var pinned = new Set();

  function labelText(n) {
    var parts = n.name.split('/');
    return parts.length > 3 ? '.../' + parts.slice(-3).join('/') : n.name;
  }

  function elFor(n) {
    var el = els.get(n.id);
    if (!el) {
      el = document.createElement('div');
      el.className = 'map-label';
      el.textContent = labelText(n);
      layer.appendChild(el);
      els.set(n.id, el);
    }
    return el;
  }

  // a point is in front when it lies ahead of the camera along its direction
  function inFront(cam, dir, n) {
    var dx = n.x - cam.position.x;
    var dy = n.y - cam.position.y;
    var dz = n.z - cam.position.z;
    return dx * dir.x + dy * dir.y + dz * dir.z > 0;
  }

  function frame() {
    window.requestAnimationFrame(frame);
    var graph = getGraph();
    if (!graph || nodes.length === 0) { return; }
    var cam = graph.camera();
    var dir = cam.getWorldDirection(new cam.position.constructor());
    var w = window.innerWidth;
    var h = window.innerHeight;
    var live = new Set();
    // focused labels first, then bigger nodes, so collisions drop the small ones
    var order = nodes.filter(function (n) { return pinned.has(n.id); })
      .concat(nodes.filter(function (n) { return !pinned.has(n.id) && wanted.has(n.id); }));
    var items = [];
    var byId = new Map();
    order.forEach(function (n) {
      if (!isFinite(n.x) || !isFinite(n.y) || !isFinite(n.z) || !inFront(cam, dir, n)) { return; }
      var p = graph.graph2ScreenCoords(n.x, n.y, n.z);
      items.push({ id: n.id, x: p.x, y: p.y, w: labelText(n).length * 7.5 + 10, pinned: pinned.has(n.id) });
      byId.set(n.id, { n: n, p: p });
    });
    placeLabels(items, w, h).forEach(function (id) {
      var n = byId.get(id).n;
      var p = byId.get(id).p;
      live.add(id);
      var el = elFor(n);
      el.style.display = 'block';
      el.style.transform = 'translate(' + Math.round(p.x) + 'px,' + Math.round(p.y) + 'px) translate(-50%,-50%)';
      el.classList.toggle('pinned', pinned.has(id));
    });
    els.forEach(function (el, id) { if (!live.has(id)) { el.style.display = 'none'; } });
  }

  window.requestAnimationFrame(frame);
  return {
    // shown nodes, ids that get a label when there is room, ids that always do
    set: function (shown, ids, focus) {
      nodes = shown.slice().sort(function (a, b) { return (b.val - a.val) || cmpStr(a.id, b.id); });
      wanted = new Set(ids);
      pinned = new Set(focus);
      els.forEach(function (el, id) {
        if (!wanted.has(id) && !pinned.has(id)) { el.remove(); els.delete(id); }
      });
    }
  };
}
