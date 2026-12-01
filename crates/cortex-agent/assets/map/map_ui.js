// Text for the status region and the legend swatches. Everything is set with
// textContent or style properties, never as markup.
var EDGE_COLORS = {
  imports: '#5b8def', calls: '#e8833a', references: '#2fa89a',
  inherits: '#c45bd1', http: '#d4a017', contains: '#8a8f98'
};

// imports is brighter on the dark background, where the base blue was faint
var EDGE_COLORS_DARK = { imports: '#8fb8ff' };
var MARK_COLORS = { cycle: '#e5484d', hot_spot: '#f5a524', dead_code: '#888888', entry: '#3ddc97' };
var CYCLE_LINK_COLOR = '#e5484d';

function edgeColor(kind, dark) {
  return (dark && EDGE_COLORS_DARK[kind]) || EDGE_COLORS[kind] || '#888888';
}

// the most severe mark wins: cycle, then hot_spot, then dead_code
function topMark(kinds) {
  var order = ['cycle', 'hot_spot', 'dead_code'];
  for (var i = 0; i < order.length; i++) {
    if (kinds && kinds.indexOf(order[i]) >= 0) { return order[i]; }
  }
  return null;
}

function rgba(hex, alpha) {
  var m = typeof hex === 'string' ? /^#([0-9a-fA-F]{3}|[0-9a-fA-F]{6})$/.exec(hex) : null;
  if (!m) { return 'rgba(136,136,136,' + alpha + ')'; }
  var h = m[1];
  if (h.length === 3) { h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2]; }
  var n = parseInt(h, 16);
  return 'rgba(' + ((n >> 16) & 255) + ',' + ((n >> 8) & 255) + ',' + (n & 255) + ',' + alpha + ')';
}

function setTip(text) {
  var el = document.getElementById('map-tip');
  if (el) { el.textContent = text; }
}

function describeLink(l) {
  if (l.kind === 'contains') { return 'contains'; }
  if (l.grouped) { return l.kind + ' ' + l.evidence.length; }
  var ev = l.evidence[0];
  if (!ev) { return l.kind + ' ' + l.confidence; }
  var text = l.kind + ' ' + l.confidence + ' ' + ev.path;
  if (ev.line != null) {
    text += ':' + ev.line;
    if (ev.column != null) { text += ':' + ev.column; }
  }
  if (ev.snippet) { text += '\n' + ev.snippet; }
  if (l.evidence.length > 1) { text += '\n+' + (l.evidence.length - 1) + ' more'; }
  return text;
}

function describeNode(n) {
  if (n.isGroup) { return 'group ' + n.name + '\n' + n.count + ' files, fan-in ' + n.fanIn; }
  var where = n.isFile ? n.path : n.path + ':' + n.line;
  return n.kind + ' ' + where + '\nfan-in ' + n.fanIn;
}

function paintSwatches(dark) {
  document.querySelectorAll('#map-legend .sw').forEach(function (el) {
    el.style.background = edgeColor(el.getAttribute('data-kind'), dark);
  });
  document.querySelectorAll('#map-problems-legend .sw').forEach(function (el) {
    var mark = el.getAttribute('data-mark');
    el.style.background = MARK_COLORS[mark] || '#888';
    if (mark === 'dead_code') { el.style.opacity = '0.5'; }
  });
}

function fillEntries(options) {
  var sel = document.getElementById('map-entry');
  if (!sel) { return; }
  options.forEach(function (o) {
    var opt = document.createElement('option');
    opt.value = o.id;
    opt.text = o.label;
    sel.appendChild(opt);
  });
}

// groups by file count, biggest first; thousands of groups in big mode, so
// list a few and the rest as a count
function fillGroups(model) {
  var host = document.getElementById('map-groups');
  if (!host) { return; }
  var counts = new Map();
  model.files.forEach(function (f) { counts.set(f.group, (counts.get(f.group) || 0) + 1); });
  var sorted = model.groups.slice().sort(function (a, b) {
    return (counts.get(b) || 0) - (counts.get(a) || 0) || cmpStr(a, b);
  });
  var listed = sorted.slice(0, 40).map(function (g) { return { name: g, count: counts.get(g) || 0 }; });
  if (sorted.length > 40) { listed.push({ name: '+' + (sorted.length - 40) + ' more', count: 0 }); }
  listed.forEach(function (g, i) {
    var row = document.createElement('span');
    row.className = 'item';
    if (i < sorted.length && i < 40) {
      var sw = document.createElement('i');
      sw.className = 'sw';
      sw.style.background = model.colorOf.get(g.name) || '#888';
      row.appendChild(sw);
    }
    row.appendChild(document.createTextNode(g.count ? g.name + ' (' + g.count + ')' : g.name));
    host.appendChild(row);
  });
}
