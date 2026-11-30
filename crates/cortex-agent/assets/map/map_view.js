// Renders the file graph with ForceGraph3D. Labels are built as DOM text
// nodes so paths from the data can never inject markup.
(function () {
  var host = document.getElementById('graph');
  var dark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
  var graph = fileGraph(readMapData());
  ForceGraph3D()(host)
    .backgroundColor(dark ? '#101114' : '#f7f7f9')
    .nodeId('id')
    .nodeLabel(function (n) {
      var tip = document.createElement('div');
      tip.textContent = n.path;
      return tip;
    })
    .nodeColor(function () { return dark ? '#8ab4f8' : '#2a6fdb'; })
    .linkColor(function () { return dark ? '#5f6368' : '#9aa0a6'; })
    .graphData(graph);
})();
