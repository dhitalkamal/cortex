// Renders the graph with ForceGraph3D and wires the controls. The library's
// own HTML tooltips are switched off (nodeLabel and linkLabel are empty).
(function () {
  var host = document.getElementById('graph');
  var dark = !!(window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
  var data = readMapData();
  var model = buildModel(data);
  var state = { kinds: {}, possible: true, query: '', problems: true, entry: '' };
  var shown = [];
  var matches = null;
  var reached = null;
  var reachedGroups = new Set();
  var gstate = { expanded: [] };
  var groupById = new Map();
  model.groupNodes.forEach(function (g) { groupById.set(g.id, g); });
  var fitted = false;
  var ownMarks = problemMarks(data);
  var liftedMarks = liftMarks(ownMarks, fileOf);
  // computed once: a group node shows the marks of all its files
  var groupMarks = liftMarks(liftedMarks, function (id) {
    var f = model.nodes.get(id);
    return f && f.gnode ? f.gnode.id : id;
  });
  var entrySet = new Set(data.entry_points);
  // keyed by the raw ends (expanded symbols) and by their files (collapsed)
  var cycleKeys = new Set();
  function cycleKey(a, b) { return a + '\u0000' + b; }
  cycleEdgePairs(data).forEach(function (p) {
    cycleKeys.add(cycleKey(p[0], p[1]));
    cycleKeys.add(cycleKey(fileOf(p[0]), fileOf(p[1])));
  });

  function fileOf(id) {
    var gn = model.nodes.get(id);
    return gn ? gn.file : id;
  }

  function endId(x) { return x !== null && typeof x === 'object' ? x.id : x; }

  // a collapsed file shows its symbols' marks, an expanded node only its own
  function markOf(n) {
    if (!state.problems) { return null; }
    if (n.isGroup) { return topMark(groupMarks[n.id]); }
    return topMark((n.isFile && !n.expanded ? liftedMarks : ownMarks)[n.id]);
  }

  function lit(n) { return !reached || (n.isGroup ? reachedGroups.has(n.id) : reached.has(n.file)); }

  function reachedEnd(id) { return groupById.has(id) ? reachedGroups.has(id) : reached.has(fileOf(id)); }

  function linkLit(l) { return !reached || (reachedEnd(endId(l.source)) && reachedEnd(endId(l.target))); }

  function inCycle(l) {
    return state.problems && cycleKeys.size > 0 && l.kind !== 'contains' &&
      cycleKeys.has(cycleKey(endId(l.source), endId(l.target)));
  }

  // possible edges: the bundled library has no dash option, so they are
  // thinner and fainter instead
  function linkAlpha(l) {
    if (l.kind === 'contains') { return 0.3; }
    var base = l.confidence === 'possible' ? 0.3 : 0.6;
    if (!linkLit(l)) { return 0.05; }
    return reached ? Math.max(base, 0.9) : base;
  }

  function linkColor(l) {
    var color = inCycle(l) ? CYCLE_LINK_COLOR : edgeColor(l.kind, dark);
    return rgba(color, linkAlpha(l));
  }

  function linkWidth(l) {
    if (l.kind === 'contains') { return 0.15; }
    var w = l.confidence === 'possible' ? 0.25 : 0.7;
    if (l.grouped) { w = Math.min(4, w + 0.35 * Math.log2(l.evidence.length)); }
    return inCycle(l) ? w + 0.5 : w;
  }

  function nodeVal(n) {
    var mark = markOf(n);
    if (mark === 'hot_spot') { return n.val * 2.5; }
    if (!mark && state.problems && entrySet.has(n.id)) { return n.val * 1.8; }
    return n.val;
  }

  function nodeColor(n) {
    var mark = markOf(n);
    var color = n.color;
    var alpha = 1;
    if (mark) { color = MARK_COLORS[mark]; }
    else if (state.problems && entrySet.has(n.id)) { color = MARK_COLORS.entry; }
    if (mark === 'dead_code') { alpha = 0.5; }
    if ((matches && !matches.has(n.id)) || !lit(n)) { alpha = 0.15; }
    return alpha < 1 ? rgba(color, alpha) : color;
  }

  function restyle() {
    graph.nodeVal(nodeVal).nodeColor(nodeColor).linkColor(linkColor).linkWidth(linkWidth);
  }

  function selectEntry(id) {
    state.entry = id;
    var edges = model.edges.map(function (x) { return { from: x.e.from, to: x.e.to, kind: x.kind }; });
    reached = id ? new Set(reachableFrom(id, edges, fileOf)) : null;
    reachedGroups = new Set();
    if (reached) {
      model.groupNodes.forEach(function (g) {
        if (g.files.some(function (f) { return reached.has(f.id); })) { reachedGroups.add(g.id); }
      });
    }
    render();
  }

  function resetCamera() {
    if (shown.length > 0) { graph.zoomToFit(600); }
  }

  function syncGroups() {
    var open = new Set(gstate.expanded);
    model.groupNodes.forEach(function (g) { g.expanded = open.has(g.name); });
  }

  function expandOne(g) {
    if (g.expanded) { return; }
    placeGroupFiles(g);
    gstate = expandGroup(gstate, g.name);
    g.expanded = true;
  }

  function expandAll() {
    model.groupNodes.forEach(expandOne);
    render();
  }

  function collapseAll() {
    model.groupNodes.forEach(function (g) { if (g.expanded) { settleGroupNode(g); } });
    gstate = { expanded: [] };
    syncGroups();
    render();
  }

  function toggle(n) {
    if (n && n.isGroup) { expandOne(n); render(); return; }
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
    .nodeVal(nodeVal)
    .nodeColor(nodeColor)
    .linkColor(linkColor)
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
    restyle();
    graph.cooldownTicks(shown.length > 1000 ? 150 : Infinity);
    graph.graphData({ nodes: shown, links: links });
    document.body.dataset.problems = String(shown.filter(function (n) { return markOf(n); }).length);
    document.body.dataset.reached = String(reached ? shown.filter(lit).length : 0);
    document.body.dataset.mode = shown.some(function (n) { return n.isGroup; }) ? 'groups' : 'files';
    document.body.dataset.nodes = String(shown.length);
    document.body.dataset.links = String(links.length);
  }

  function applyQuery(q) {
    state.query = q.trim().toLowerCase();
    matches = null;
    if (state.query) {
      matches = new Set();
      model.nodes.forEach(function (n, id) {
        if ((n.name + '\n' + n.path).toLowerCase().indexOf(state.query) >= 0) {
          matches.add(id);
          if (n.gnode) { matches.add(n.gnode.id); }
        }
      });
      model.groupNodes.forEach(function (g) {
        if (g.name.toLowerCase().indexOf(state.query) >= 0) { matches.add(g.id); }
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
    var prob = document.getElementById('overlay-problems');
    state.problems = !prob || prob.checked;
    if (prob) { prob.addEventListener('change', function () { state.problems = prob.checked; render(); }); }
    var entry = document.getElementById('map-entry');
    if (entry) { entry.addEventListener('change', function () { selectEntry(entry.value); }); }
    document.getElementById('map-reset').addEventListener('click', resetCamera);
    var ex = document.getElementById('map-expand-all');
    var co = document.getElementById('map-collapse-all');
    if (ex) { ex.disabled = model.mode !== 'groups'; ex.addEventListener('click', expandAll); }
    if (co) { co.disabled = model.mode !== 'groups'; co.addEventListener('click', collapseAll); }
  }

  paintSwatches(dark);
  fillEntries(entryOptions(data));
  fillGroups(model);
  bindControls();
  render();
})();
