// Big-repo group mode (T5.4): above GROUP_LIMIT files the page starts with one
// node per group and expands groups on demand. These are pure helpers over the
// raw data lists ({nodes, edges, clusters, http_links}); the DOM never appears.
var GROUP_LIMIT = 150;

function chooseMode(fileCount) {
  return fileCount > GROUP_LIMIT ? 'groups' : 'files';
}

// first two folder segments of the file's directory; files at the top are (root)
function folderGroup(path) {
  var parts = String(path).split('/');
  parts.pop();
  return parts.length ? parts.slice(0, 2).join('/') : '(root)';
}

function byIdFirst(data) {
  var by = new Map();
  listOf(data.nodes).forEach(function (n) {
    if (n && n.id != null && !by.has(n.id)) { by.set(n.id, n); }
  });
  return by;
}

function cmpStr(a, b) { return a < b ? -1 : a > b ? 1 : 0; }

// [{name, files: [sorted ids], count}] sorted by name. Clusters win; files no
// cluster claims go to a dir:<folder> group so they stay apart from them.
function buildGroups(data) {
  var byId = byIdFirst(data);
  var of = new Map();
  var named = false;
  listOf(data.clusters)
    .filter(function (c) { return c && typeof c.name === 'string' && Array.isArray(c.files); })
    .sort(function (a, b) { return cmpStr(a.name, b.name); })
    .forEach(function (c) {
      c.files.forEach(function (id) {
        var n = byId.get(id);
        if (n && n.kind === 'file' && !of.has(id)) { of.set(id, c.name); named = true; }
      });
    });
  byId.forEach(function (n, id) {
    if (n.kind !== 'file' || of.has(id)) { return; }
    of.set(id, (named ? 'dir:' : '') + folderGroup(n.path == null ? id : n.path));
  });
  var files = new Map();
  of.forEach(function (name, id) {
    if (!files.has(name)) { files.set(name, []); }
    files.get(name).push(id);
  });
  return Array.from(files.keys()).sort(cmpStr).map(function (name) {
    var ids = files.get(name).sort(cmpStr);
    return { name: name, files: ids, count: ids.length };
  });
}

// folder groups that each hold at most maxFiles files where folders allow:
// start at the first folder segment and split an oversized group by the next
// segment, recursively. Files sitting directly in a split folder keep that
// folder's name; the root group and single-folder groups stay whole. Clusters
// are ignored.
function adaptiveGroups(data, maxFiles) {
  var out = [];
  function emit(name, items) {
    out.push({ name: name, files: items.map(function (i) { return i.id; }).sort(cmpStr), count: items.length });
  }
  function split(name, depth, items) {
    if (items.length <= maxFiles) { emit(name, items); return; }
    var parts = new Map();
    items.forEach(function (i) {
      var key = i.dir.length > depth ? i.dir.slice(0, depth + 1).join('/') : name;
      if (!parts.has(key)) { parts.set(key, []); }
      parts.get(key).push(i);
    });
    if (parts.size === 1) { emit(name, items); return; }
    parts.forEach(function (sub, key) {
      if (key === name) { emit(name, sub); } else { split(key, depth + 1, sub); }
    });
  }
  var top = new Map();
  byIdFirst(data).forEach(function (n, id) {
    if (n.kind !== 'file') { return; }
    var dir = String(n.path == null ? id : n.path).split('/');
    dir.pop();
    var key = dir.length ? dir[0] : '(root)';
    if (!top.has(key)) { top.set(key, []); }
    top.get(key).push({ id: id, dir: dir });
  });
  top.forEach(function (items, key) {
    if (key === '(root)') { emit(key, items); } else { split(key, 1, items); }
  });
  return out.sort(function (a, b) { return cmpStr(a.name, b.name); });
}

// file id -> group name, undefined for ids that are not grouped files
function groupOf(groups) {
  var of = new Map();
  listOf(groups).forEach(function (g) {
    listOf(g.files).forEach(function (id) { of.set(id, g.name); });
  });
  return function (id) { return of.get(id); };
}

// the file owning id: itself, or up through contains edges, container, path
function liftToFile(byId, parent, id) {
  var cur = id;
  for (var i = 0; i < 100; i++) {
    var n = byId.get(cur);
    if (!n) { return null; }
    if (n.kind === 'file') { return cur; }
    var up = parent.get(cur);
    if (up == null) { up = n.container != null ? n.container : n.path; }
    if (up == null || up === cur) { return null; }
    cur = up;
  }
  return null;
}

// [{from, to, kind, count}] between groups, sorted; same-group, contains and
// unknown-end edges are dropped
function groupLinks(data, groupFn) {
  var byId = byIdFirst(data);
  var parent = new Map();
  listOf(data.edges).forEach(function (e) {
    if (e && e.kind === 'contains' && !parent.has(e.to)) { parent.set(e.to, e.from); }
  });
  var agg = new Map();
  function add(from, to, kind) {
    var fa = liftToFile(byId, parent, from);
    var fb = liftToFile(byId, parent, to);
    var a = fa == null ? undefined : groupFn(fa);
    var b = fb == null ? undefined : groupFn(fb);
    if (a === undefined || b === undefined || a === b) { return; }
    var key = JSON.stringify([a, b, kind]);
    var l = agg.get(key);
    if (!l) { l = { from: a, to: b, kind: kind, count: 0 }; agg.set(key, l); }
    l.count += 1;
  }
  listOf(data.edges).forEach(function (e) {
    if (e && e.kind !== 'contains') { add(e.from, e.to, String(e.kind)); }
  });
  listOf(data.http_links || data.http).forEach(function (h) { if (h) { add(h.from, h.to, 'http'); } });
  return Array.from(agg.values()).sort(function (x, y) {
    return cmpStr(x.from, y.from) || cmpStr(x.to, y.to) || cmpStr(x.kind, y.kind);
  });
}

function expandGroup(state, name) {
  var set = new Set(listOf(state && state.expanded));
  set.add(name);
  return { expanded: Array.from(set).sort(cmpStr) };
}

function collapseGroup(state, name) {
  var set = new Set(listOf(state && state.expanded));
  set.delete(name);
  return { expanded: Array.from(set).sort(cmpStr) };
}
