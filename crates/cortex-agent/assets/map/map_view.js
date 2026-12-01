// Renders the graph with ForceGraph3D and wires the controls. The library's
// own HTML tooltips are switched off (nodeLabel and linkLabel are empty).
(function () {
  var host = document.getElementById('graph');
  var dark = !!(window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
  var data = readMapData();
  var model = buildModel(data);
  var state = { kinds: {}, possible: true, query: '', problems: true, entry: '' };
  var shown = [];
  var curLinks = [];
  var drawn = new Set();
  var selected = '', hovered = '', bright = null;
  var capMode = 'groups', pendingFit = null, labels = null;
  var matches = null, reached = null, reachedGroups = new Set();
  var gstate = { expanded: [] }, focusGroup = null;
  var groupById = new Map();
  model.groupNodes.forEach(function (g) { groupById.set(g.id, g); });
  var fitted = false;
  var ownMarks = problemMarks(data);
  var liftedMarks = liftMarks(ownMarks, fileOf);
  var groupMarks = liftMarks(liftedMarks, groupIdOf(model));
  var entrySet = new Set(data.entry_points);
  var cycleKeys = cycleKeySet(data, fileOf);
  function fileOf(id) {
    var gn = model.nodes.get(id);
    return gn ? gn.file : id;
  }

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
      cycleKeys.has(endId(l.source) + '\u0000' + endId(l.target));
  }

  function focusIds() { return new Set([selected, hovered].filter(Boolean)); }

  // the library multiplies linkOpacity into the alpha, so it is kept at 1.
  // Overview links are faint, those of the focus bright, the rest dim.
  function linkAlpha(l) {
    if (l.kind === 'contains') { return 0.3; }
    if (touches(l, focusIds())) { return 0.9; }
    if (selected || focusGroup) { return 0.05; }
    if (!linkLit(l)) { return 0.05; }
    if (reached) { return 0.8; }
    return l.confidence === 'possible' ? 0.25 : 0.4;
  }

  function linkColor(l) {
    var color = inCycle(l) ? CYCLE_LINK_COLOR : edgeColor(l.kind, dark);
    return rgba(color, linkAlpha(l));
  }

  function linkWidth(l) {
    if (l.kind === 'contains') { return 0.15; }
    var w = 0.3 + 0.35 * Math.log2(1 + l.evidence.length);
    if (l.confidence === 'possible') { w *= 0.6; }
    if (touches(l, focusIds())) { w += 0.6; }
    return Math.min(4, inCycle(l) ? w + 0.5 : w);
  }

  function inGroupFocus(l) {
    return inFocusGroup(endOf(l.source), focusGroup) && inFocusGroup(endOf(l.target), focusGroup);
  }

  function linkVisible(l) {
    if (touches(l, focusIds())) { return true; }
    return drawn.has(l) && (!focusGroup || inGroupFocus(l));
  }

  function arrowLength(l) { return l.kind !== 'contains' && touches(l, focusIds()) ? 3.5 : 0; }

  function nodeVal(n) {
    var mark = markOf(n);
    var v = n.val;
    if (mark === 'hot_spot' && !n.isGroup) { v = n.val * 2.5; }
    else if (!mark && state.problems && entrySet.has(n.id)) { v = n.val * 1.8; }
    return sizedVal(n, v, focusGroup, !!bright && !bright.has(n.id));
  }

  function nodeColor(n) {
    // a group of many files would be mostly dead code: it keeps its folder color
    var mark = markOf(n);
    if (n.isGroup && mark === 'dead_code') { mark = null; }
    var color = n.color;
    var alpha = 1;
    if (mark) { color = MARK_COLORS[mark]; }
    else if (state.problems && entrySet.has(n.id)) { color = MARK_COLORS.entry; }
    if (mark === 'dead_code') { alpha = 0.5; }
    if ((matches && !matches.has(n.id)) || !lit(n)) { alpha = 0.15; }
    if (focusGroup && !inFocusGroup(n, focusGroup)) { alpha = Math.min(alpha, DIM_OTHER); }
    if (bright && !bright.has(n.id)) { alpha = DIM_FAR; }
    return alpha < 1 ? rgba(color, alpha) : color;
  }

  // fresh closures so the library re-reads every accessor; no graphData reset
  function restyle() {
    graph.nodeVal(function (n) { return nodeVal(n); }).nodeColor(function (n) { return nodeColor(n); })
      .linkColor(function (l) { return linkColor(l); }).linkWidth(function (l) { return linkWidth(l); })
      .linkVisibility(function (l) { return linkVisible(l); })
      .linkDirectionalArrowLength(function (l) { return arrowLength(l); });
  }

  function nodeById(id) { return shown.filter(function (n) { return n.id === id; })[0]; }

  function selectedFull(n) { return describeNode(n) + '\n' + kindCounts(curLinks, n.id) + '\n' + SELECT_HINT; }

  function tipFor(n) {
    n = n || nodeById(selected);
    if (!n) { return ''; }
    if (n.id === selected) { return selectedFull(n); }
    if (n.isGroup) { return describeNode(n) + '\nclick to expand'; }
    return describeNode(n) + (n.isFile ? '\nclick to select, right-click for symbols' : '');
  }

  // recomputes brightness, labels and styles for the current selection and hover
  function refreshFocus() {
    if (selected && !nodeById(selected)) { selected = ''; }
    bright = selected ? brightSet(curLinks, new Set([selected])) : null;
    var ids = labelIdsFor(shown, curLinks, selected, capMode, focusGroup);
    if (matches) { ids = ids.concat(matchedIds(shown, matches, 8)); }
    labels.set(shown, ids, Array.from(focusIds()));
    restyle();
    setTip(tipFor(hovered ? nodeById(hovered) : null));
  }

  // selecting never moves the camera, so a pending group framing is dropped
  function selectNode(id) {
    selected = id || '';
    if (selected) { pendingFit = null; }
    refreshFocus();
  }

  function selectEntry(id) {
    state.entry = id;
    var edges = model.edges.map(function (x) { return { from: x.e.from, to: x.e.to, kind: x.kind }; });
    reached = id ? new Set(reachableFrom(id, edges, fileOf)) : null;
    reachedGroups = groupsReaching(model, reached);
    render();
  }

  function resetCamera() { if (shown.length > 0) { graph.zoomToFit(600, 40); } }

  function expandOne(g) {
    if (g.expanded) { return; }
    placeGroupFiles(g);
    gstate = expandGroup(gstate, g.name);
    g.expanded = true;
  }

  function expandAll() {
    model.groupNodes.forEach(expandOne);
    focusGroup = null;
    pendingFit = 'all';
    render();
  }

  function collapseAll() {
    model.groupNodes.forEach(function (g) { if (g.expanded) { settleGroupNode(g); } });
    focusGroup = null;
    gstate = { expanded: [] };
    model.groupNodes.forEach(function (g) { g.expanded = false; });
    pendingFit = 'all';
    render();
  }

  function expandNode(g) {
    expandOne(g);
    focusGroup = g;
    selected = '';
    openRoom(g, shown);
    pendingFit = g;
    fitSoon(g);
    render();
  }

  function onClick(n) {
    if (n && n.isGroup) { expandNode(n); } else if (n) { selectNode(n.id); }
  }

  function toggleSymbols(n) {
    if (!n || !n.isFile) { return; }
    n.expanded = !n.expanded;
    if (n.expanded) { placeSymbols(n); }
    render();
  }

  // after a layout settles: fit everything once, then the group just opened;
  // a slow layout would leave the camera behind, so also fit shortly after opening
  function onSettled() {
    var g = pendingFit;
    pendingFit = null;
    if (g && g !== 'all') { frameGroup(graph, g); } else if (!fitted || g) { resetCamera(); }
    fitted = true; // the first layout fits everything once
  }

  function fitSoon(g) {
    [1500, 3500].forEach(function (ms) {
      window.setTimeout(function () { if (pendingFit === g) { frameGroup(graph, g); } }, ms);
    });
  }

  var graph = ForceGraph3D()(host)
    .backgroundColor(dark ? '#101114' : '#f7f7f9')
    .nodeId('id')
    .nodeLabel('')
    .linkLabel('')
    .nodeRelSize(model.mode === 'groups' ? 5 : 4)
    .nodeResolution(12)
    .linkOpacity(1)
    .linkDirectionalArrowRelPos(1)
    .cooldownTime(8000)
    .onNodeHover(function (n) { hovered = n ? n.id : ''; refreshFocus(); })
    .onLinkHover(function (l) { if (l) { setTip(describeLink(l)); } })
    .onNodeClick(onClick)
    .onNodeRightClick(toggleSymbols)
    .onBackgroundClick(function () { selectNode(''); })
    .onEngineStop(onSettled);
  tuneLayout(graph, model.mode);
  labels = createLabels(document.body, function () { return graph; });

  function render() {
    shown = visibleNodes(model);
    var links = layoutLinks(buildLinks(model, state));
    curLinks = links;
    capMode = shown.some(function (n) { return n.isFile; }) ? 'files' : 'groups';
    drawn = drawnLinks(links, capMode);
    graph.cooldownTicks(shown.length > 1000 ? 150 : Infinity);
    graph.graphData({ nodes: shown, links: links });
    refreshFocus();
    document.body.dataset.problems = String(shown.filter(function (n) { return markOf(n); }).length);
    document.body.dataset.reached = String(reached ? shown.filter(lit).length : 0);
    document.body.dataset.mode = shown.some(function (n) { return n.isGroup; }) ? 'groups' : 'files';
    document.body.dataset.nodes = String(shown.length);
    document.body.dataset.links = String(links.length) + '/' + drawn.size;
  }

  function applyQuery(q) {
    state.query = q.trim().toLowerCase();
    matches = null;
    if (state.query) { matches = queryMatches(model, state.query); }
    refreshFocus();
  }

  function flyToFirstMatch() {
    var n = matches && shown.filter(function (x) { return matches.has(x.id); })[0];
    if (n) { flyToNode(graph, n); }
  }

  function bindControls() {
    var search = document.getElementById('map-search');
    search.addEventListener('input', function () { applyQuery(search.value); });
    search.addEventListener('keydown', function (ev) {
      if (ev.key === 'Enter') { flyToFirstMatch(); }
      if (ev.key === 'Escape') { search.value = ''; applyQuery(''); }
    });
    EDGE_KINDS.forEach(function (k) {
      state.kinds[k] = bindBox('kind-' + k, function (on) { state.kinds[k] = on; render(); });
    });
    state.possible = bindBox('conf-possible', function (on) { state.possible = on; render(); });
    state.problems = bindBox('overlay-problems', function (on) { state.problems = on; render(); });
    var entry = document.getElementById('map-entry');
    if (entry) { entry.addEventListener('change', function () { selectEntry(entry.value); }); }
    document.addEventListener('keydown', function (ev) { if (ev.key === 'Escape' && selected) { selectNode(''); } });
    document.getElementById('map-reset').addEventListener('click', resetCamera);
    [['map-expand-all', expandAll], ['map-collapse-all', collapseAll]].forEach(function (p) {
      var el = document.getElementById(p[0]);
      if (el) { el.disabled = model.mode !== 'groups'; el.addEventListener('click', p[1]); }
    });
  }

  paintSwatches(dark);
  fillEntries(entryOptions(data));
  fillGroups(model);
  bindControls();
  render();
  installMapHook({
    groups: model.groupNodes, expand: expandNode, select: selectNode,
    shown: function () { return shown; },
    screen: function (n) { return graph.graph2ScreenCoords(n.x || 0, n.y || 0, n.z || 0); },
    setPossible: function (on) {
      state.possible = !!on;
      var box = document.getElementById('conf-possible');
      if (box) { box.checked = !!on; }
      render();
    }
  });
})();
