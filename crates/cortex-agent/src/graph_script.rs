//! Static page pieces for graph_html: stylesheet and the inline script.
//! The script only reads the json block through textContent + JSON.parse.
//! It must not spell the attribute names the page tests scan for.

pub const STYLE: &str = "body{margin:0;font:13px sans-serif;background:#fafafa}\
#bar{padding:8px}#search{width:260px;padding:4px}\
#tip{position:fixed;pointer-events:none;background:#222;color:#fff;padding:2px 6px;border-radius:3px;display:none}\
svg{width:100%;height:calc(100vh - 44px)}\
.c{fill:#6a9fd8;fill-opacity:.75;stroke:#245;cursor:pointer}\
.c.open{fill-opacity:.15}.c.dim,.f.dim{opacity:.15}\
.c.hit,.f.hit{stroke:#d33;stroke-width:3}\
.f{fill:#e8a33d;stroke:#642}.fl{stroke:#c77;stroke-opacity:.5}\
.fl.hl,.cl.hl{stroke:#d33;stroke-opacity:1}\
.cl{stroke:#888;stroke-opacity:.6}text{font-size:12px;text-anchor:middle;pointer-events:none}";

pub const SCRIPT: &str = r##"(function () {
  var D = JSON.parse(document.getElementById('graph-data').textContent);
  var svg = document.getElementById('g');
  var layer = document.getElementById('files');
  var tip = document.getElementById('tip');
  var box = document.getElementById('search');
  var byName = {}, fileOf = {}, open = {}, hover = '';
  D.clusters.forEach(function (c) {
    byName[c.name] = c;
    c.files.forEach(function (f) { f.c = c; fileOf[f.path] = f; });
  });
  function esc(s) {
    return String(s).replace(/[&<>"']/g, function (ch) { return '&#' + ch.charCodeAt(0) + ';'; });
  }
  // files sit inside their cluster: the layout box (0..1000) is mapped around
  // the cluster center; a closed cluster collapses its files onto the center
  function pos(f) {
    var c = f.c;
    if (!open[c.name]) return [c.x, c.y];
    var k = c.r * 1.8 / 1000;
    return [c.x + (f.x - 500) * k, c.y + (f.y - 500) * k];
  }
  function fileHit(f, q) {
    return f.path.toLowerCase().indexOf(q) >= 0;
  }
  function clusterHit(c, q) {
    return c.name.toLowerCase().indexOf(q) >= 0 || c.files.some(function (f) { return fileHit(f, q); });
  }
  function draw() {
    var q = box.value.trim().toLowerCase();
    var h = '';
    D.file_links.forEach(function (l) {
      var a = fileOf[l.from], b = fileOf[l.to];
      if (!a || !b || !(open[a.c.name] || open[b.c.name])) return;
      var p = pos(a), r = pos(b);
      var hl = hover && (hover === l.from || hover === l.to) ? ' hl' : '';
      h += '<line class="fl' + hl + '" x1="' + p[0].toFixed(1) + '" y1="' + p[1].toFixed(1) +
        '" x2="' + r[0].toFixed(1) + '" y2="' + r[1].toFixed(1) + '"></line>';
    });
    D.clusters.forEach(function (c) {
      if (!open[c.name]) return;
      c.files.forEach(function (f) {
        var p = pos(f);
        var cls = q ? (fileHit(f, q) ? ' hit' : ' dim') : '';
        h += '<circle class="f' + cls + '" cx="' + p[0].toFixed(1) + '" cy="' + p[1].toFixed(1) +
          '" r="4" data-file="' + esc(f.path) + '"></circle>';
      });
    });
    layer.innerHTML = h;
    var circles = svg.querySelectorAll('circle.c');
    for (var i = 0; i < circles.length; i++) {
      var el = circles[i], c = byName[el.dataset.cluster];
      var cls = 'c' + (open[c.name] ? ' open' : '');
      if (q) cls += clusterHit(c, q) ? ' hit' : ' dim';
      el.setAttribute('class', cls);
      el.setAttribute('r', (open[c.name] ? c.r * 1.3 : c.r).toFixed(1));
    }
    var lines = svg.querySelectorAll('line.cl');
    for (var j = 0; j < lines.length; j++) {
      var on = hover && (lines[j].dataset.from === hover || lines[j].dataset.to === hover);
      lines[j].setAttribute('class', 'cl' + (on ? ' hl' : ''));
    }
  }
  svg.addEventListener('click', function (e) {
    var n = e.target.dataset && e.target.dataset.cluster;
    if (!n) return;
    open[n] = !open[n];
    draw();
  });
  svg.addEventListener('mouseover', function (e) {
    var d = e.target.dataset || {};
    var next = d.cluster || d.file || '';
    if (d.cluster) tip.textContent = d.cluster + ' (' + byName[d.cluster].files.length + ' files)';
    else if (d.file) tip.textContent = d.file;
    tip.style.display = next ? 'block' : 'none';
    if (next !== hover) { hover = next; draw(); }
  });
  svg.addEventListener('mousemove', function (e) {
    tip.style.left = (e.clientX + 12) + 'px';
    tip.style.top = (e.clientY + 12) + 'px';
  });
  svg.addEventListener('mouseout', function () {
    tip.style.display = 'none';
    if (hover) { hover = ''; draw(); }
  });
  box.addEventListener('input', draw);
  draw();
})();"##;
