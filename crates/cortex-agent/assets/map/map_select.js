// Selection and focus: which links are drawn, which nodes stay bright, which
// nodes get labels, and the tip text. Pure over plain link lists, so hover
// never rebuilds the graph.
var CAP_GROUPS = 60;
var CAP_FILES = 150;
var LAYOUT_MAX = 3000;
var LABELS_GROUPS = 25;
var LABELS_FILES = 20;
var SELECT_HINT = 'click empty space or press Escape to clear; right-click a file for its symbols';

function touches(l, ids) {
  return ids.size > 0 && (ids.has(endId(l.source)) || ids.has(endId(l.target)));
}

// ids kept bright: the focus nodes and their neighbours over these links
function brightSet(links, focus) {
  var out = new Set(focus);
  focus.forEach(function (id) { neighborIds(links, id).forEach(function (x) { out.add(x); }); });
  return out;
}

// the strongest links as a Set; contains links always (they only exist for
// expanded files)
function drawnLinks(links, mode) {
  var real = links.filter(function (l) { return l.kind !== 'contains'; });
  var set = new Set(pickLinks(real, null, mode === 'groups' ? CAP_GROUPS : CAP_FILES));
  links.forEach(function (l) { if (l.kind === 'contains') { set.add(l); } });
  return set;
}

// the layout keeps the strongest links only, so a 133k-edge repo stays fast
function layoutLinks(links) {
  if (links.length <= LAYOUT_MAX) { return links; }
  var real = links.filter(function (l) { return l.kind !== 'contains'; });
  var keep = new Set(pickLinks(real, null, LAYOUT_MAX));
  return links.filter(function (l) { return l.kind === 'contains' || keep.has(l); });
}

function selectedText(n) { return describeNode(n) + '\n' + SELECT_HINT; }

// the big nodes, or with a selection the selected node's biggest neighbours
function labelIdsFor(shown, links, selected, mode, focusGroup) {
  if (selected) {
    var near = new Set(neighborIds(links, selected));
    return labelNodes(shown.filter(function (n) { return near.has(n.id); }), 14);
  }
  if (focusGroup) { return labelNodes(shown.filter(function (n) { return n.gnode === focusGroup; }), 14); }
  return labelNodes(shown, mode === 'groups' ? LABELS_GROUPS : LABELS_FILES);
}

// debug and automation hook: lets a headless driver act without 3D picking.
// It only reads, or calls the same actions the controls call.
function installMapHook(api) {
  window.cortexMap = {
    expandGroup: function (name) {
      var g = api.groups.filter(function (x) { return x.name === name; })[0];
      if (g) { api.expand(g); }
    },
    selectNode: function (id) { api.select(id); },
    setPossible: function (on) { api.setPossible(on); },
    groups: function () { return api.groups.map(function (g) { return g.name; }); },
    nodes: function () {
      return api.shown().map(function (n) {
        var p = api.screen(n);
        return { id: n.id, name: n.name, group: !!n.isGroup, x: Math.round(p.x), y: Math.round(p.y) };
      });
    }
  };
}
