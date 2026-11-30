// Renders the graph with ForceGraph3D and wires the controls. The library's
// own HTML tooltips are switched off (nodeLabel and linkLabel are empty).
(function () {
  var host = document.getElementById('graph');
  var dark = !!(window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
  var model = buildModel(readMapData());
  var state = { kinds: {}, possible: true, query: '' };
  var shown = [];
  var matches = null;
  var fitted = false;

  // possible edges: the bundled library has no dash option, so they are
  // thinner and fainter instead
  function linkAlpha(l) {
    if (l.kind === 'contains') { return 0.3; }
    return l.confidence === 'possible' ? 0.3 : 0.85;
  }

  function linkWidth(l) {
    if (l.kind === 'contains') { return 0.15; }
    return l.confidence === 'possible' ? 0.25 : 0.7;
  }

  function nodeColor(n) {
    return matches && !matches.has(n.id) ? rgba(n.color, 0.15) : n.color;
  }

  function resetCamera() {
    if (shown.length > 0) { graph.zoomToFit(600); }
  }

  function toggle(n) {
    if (!n || !n.isFile) { return; }
    n.expanded = !n.expanded;
    if (n.expanded) {
      n.symbols.forEach(function (s, i) {
        var a = (2 * Math.PI * i) / n.symbols.length;
        s.x = (n.x || 0) + 12 * Math.cos(a);
        s.y = (n.y || 0) + 12 * Math.sin(a);
        s.z = (n.z || 0) + (i % 2 ? 4 : -4);
        s.vx = 0; s.vy = 0; s.vz = 0;
      });
    }
    render();
  }

  var graph = ForceGraph3D()(host)
    .backgroundColor(dark ? '#101114' : '#f7f7f9')
    .nodeId('id')
    .nodeLabel('')
    .linkLabel('')
    .nodeVal(function (n) { return n.val; })
    .nodeColor(nodeColor)
    .linkColor(function (l) { return rgba(EDGE_COLORS[l.kind] || '#888888', linkAlpha(l)); })
    .linkWidth(linkWidth)
    .linkDirectionalArrowLength(function (l) { return l.kind === 'contains' ? 0 : 3; })
    .linkDirectionalArrowRelPos(1)
    .onNodeHover(function (n) { setTip(n ? describeNode(n) : ''); })
    .onLinkHover(function (l) { setTip(l ? describeLink(l) : ''); })
    .onNodeClick(toggle)
    .onEngineStop(function () { if (!fitted) { fitted = true; resetCamera(); } });

  function render() {
    shown = visibleNodes(model);
    var links = buildLinks(model, state);
    graph.graphData({ nodes: shown, links: links });
    document.body.dataset.mode = 'files';
    document.body.dataset.nodes = String(shown.length);
    document.body.dataset.links = String(links.length);
  }

  function applyQuery(q) {
    state.query = q.trim().toLowerCase();
    matches = null;
    if (state.query) {
      matches = new Set();
      model.nodes.forEach(function (n, id) {
        if ((n.name + '\n' + n.path).toLowerCase().indexOf(state.query) >= 0) { matches.add(id); }
      });
    }
    graph.nodeColor(nodeColor);
  }

  function flyToFirstMatch() {
    var n = matches && shown.filter(function (x) { return matches.has(x.id); })[0];
    if (!n || !isFinite(n.x) || !isFinite(n.y) || !isFinite(n.z)) { return; }
    var len = Math.hypot(n.x, n.y, n.z);
    var k = len > 0 ? 1 + 80 / len : 1;
    var pos = len > 0 ? { x: n.x * k, y: n.y * k, z: n.z * k } : { x: 0, y: 0, z: 80 };
    graph.cameraPosition(pos, n, 800);
  }

  function bindControls() {
    var search = document.getElementById('map-search');
    search.addEventListener('input', function () { applyQuery(search.value); });
    search.addEventListener('keydown', function (ev) {
      if (ev.key === 'Enter') { flyToFirstMatch(); }
      if (ev.key === 'Escape') { search.value = ''; applyQuery(''); }
    });
    EDGE_KINDS.forEach(function (k) {
      var box = document.getElementById('kind-' + k);
      state.kinds[k] = !box || box.checked;
      if (box) { box.addEventListener('change', function () { state.kinds[k] = box.checked; render(); }); }
    });
    var poss = document.getElementById('conf-possible');
    state.possible = !poss || poss.checked;
    if (poss) { poss.addEventListener('change', function () { state.possible = poss.checked; render(); }); }
    document.getElementById('map-reset').addEventListener('click', resetCamera);
  }

  paintSwatches();
  fillGroups(model);
  bindControls();
  render();
})();
