// Text for the status region and the legend swatches. Everything is set with
// textContent or style properties, never as markup.
var EDGE_COLORS = {
  imports: '#5b8def', calls: '#e8833a', references: '#2fa89a',
  inherits: '#c45bd1', http: '#d4a017', contains: '#8a8f98'
};

function rgba(hex, alpha) {
  var n = parseInt(hex.slice(1), 16);
  return 'rgba(' + ((n >> 16) & 255) + ',' + ((n >> 8) & 255) + ',' + (n & 255) + ',' + alpha + ')';
}

function setTip(text) {
  var el = document.getElementById('map-tip');
  if (el) { el.textContent = text; }
}

function describeLink(l) {
  if (l.kind === 'contains') { return 'contains'; }
  var ev = l.evidence[0];
  if (!ev) { return l.kind + ' ' + l.confidence; }
  var text = l.kind + ' ' + l.confidence + ' ' + ev.path + ':' + ev.line + ':' + ev.column;
  if (ev.snippet) { text += '\n' + ev.snippet; }
  if (l.evidence.length > 1) { text += '\n+' + (l.evidence.length - 1) + ' more'; }
  return text;
}

function describeNode(n) {
  var where = n.isFile ? n.path : n.path + ':' + n.line;
  return n.kind + ' ' + where + '\nfan-in ' + n.fanIn;
}

function paintSwatches() {
  document.querySelectorAll('#map-legend .sw').forEach(function (el) {
    el.style.background = EDGE_COLORS[el.getAttribute('data-kind')] || '#888';
  });
}

function fillGroups(model) {
  var host = document.getElementById('map-groups');
  if (!host) { return; }
  model.groups.forEach(function (g) {
    var row = document.createElement('span');
    row.className = 'item';
    var sw = document.createElement('i');
    sw.className = 'sw';
    sw.style.background = model.colorOf.get(g);
    row.appendChild(sw);
    row.appendChild(document.createTextNode(g));
    host.appendChild(row);
  });
}
