// TurboWarp boot: execute the export's scripts in document order, then signal
// DOM ready. The shim's frame loop auto-clicks the launch screen once the
// project has finished loading. Construct 2's boot.js is unrelated/untouched.
(function (G) {
  'use strict';
  var N = G.__n, tw = G.__tw;
  var scripts = tw.scripts || [];
  for (var i = 0; i < scripts.length; i++) {
    var s = scripts[i];
    var code = s.code != null ? s.code : N.readText(G.__resolve(s.src));
    if (code == null) { N.error('tw_boot: missing script ' + s.src); continue; }
    // Browsers expose the executing <script> via document.currentScript; the
    // single-file export reads its base85 payload from that element's data attr.
    if (G.document) G.document.currentScript = s.el || null;
    try { N.evalScript(code, s.src || ('inline#' + i)); }
    catch (e) { N.error(e && e.stack ? e.stack : String(e)); }
    if (G.document) G.document.currentScript = null;
  }
  tw.start();
})(this);