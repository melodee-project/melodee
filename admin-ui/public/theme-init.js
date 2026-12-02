/* global window, document, localStorage */
// Apply the persisted appearance before first paint to prevent a flash.
// Loaded as a separate script so the deployment Content-Security-Policy can stay
// `script-src 'self'` without an inline hash. Only the non-sensitive theme
// preference is read; no credential, token or identity material is stored here.
(function () {
  try {
    var stored = localStorage.getItem("melodee-admin-ui.appearance");
    var mode =
      stored === "light" || stored === "dark" || stored === "system"
        ? stored
        : "system";
    var dark =
      mode === "dark" ||
      (mode === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.dataset.theme = dark ? "dark" : "light";
    document.documentElement.dataset.themeMode = mode;
  } catch {
    document.documentElement.dataset.theme = "light";
    document.documentElement.dataset.themeMode = "system";
  }
})();
