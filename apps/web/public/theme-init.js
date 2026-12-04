// Applies the stored theme before the first paint. It is a file of its own, not an inline script, because the editor is
// served with a Content-Security-Policy whose script-src is 'self' (ADR-0022, slice 13b): an inline script would not run.
(function () {
  try {
    var stored = localStorage.getItem('meldframe.theme');
    if (stored === 'light' || stored === 'dark') document.documentElement.dataset.theme = stored;
  } catch {
    /* storage blocked: keep the dark default */
  }
})();
