/* Interfaz de mdreader.
 *
 * Fase 1: solo el marco. Tema (sistema, claro u oscuro), panel lateral y
 * atajos basicos. La preferencia vive en localStorage hasta que el estado
 * pase al nucleo (state.rs), que es quien la va a guardar de verdad.
 */

(function () {
  "use strict";

  var THEME_KEY = "mdreader.theme";
  var THEME_ORDER = ["system", "dark", "light"];
  var THEME_LABEL = { system: "Sistema", dark: "Oscuro", light: "Claro" };

  var root = document.documentElement;
  var app = document.querySelector(".app");
  var systemDark = window.matchMedia("(prefers-color-scheme: dark)");

  function $(id) {
    return document.getElementById(id);
  }

  /* ===== Tema ============================================================ */

  function themePreference() {
    var saved = localStorage.getItem(THEME_KEY);
    return THEME_ORDER.indexOf(saved) >= 0 ? saved : "system";
  }

  function applyTheme() {
    var pref = themePreference();
    var dark = pref === "dark" || (pref === "system" && systemDark.matches);
    root.setAttribute("data-theme", dark ? "dark" : "light");
    $("st-theme").textContent =
      pref === "system" ? "Sistema · " + (dark ? "oscuro" : "claro") : THEME_LABEL[pref];
    /* El icono muestra a que tema se pasa con el siguiente clic. */
    $("btn-theme").querySelector("use").setAttribute("href", dark ? "#i-sun" : "#i-moon");
  }

  function cycleTheme() {
    var next = THEME_ORDER[(THEME_ORDER.indexOf(themePreference()) + 1) % THEME_ORDER.length];
    localStorage.setItem(THEME_KEY, next);
    applyTheme();
  }

  /* ===== Panel lateral =================================================== */

  function toggleSidebar() {
    var hidden = app.classList.toggle("no-sidebar");
    $("btn-sidebar").classList.toggle("is-on", !hidden);
  }

  /* ===== Atajos ========================================================== */

  function onKey(event) {
    if (!event.ctrlKey || event.altKey) return;
    var key = event.key.toLowerCase();
    if (event.shiftKey && key === "t") {
      cycleTheme();
    } else if (!event.shiftKey && key === "b") {
      toggleSidebar();
    } else {
      return;
    }
    event.preventDefault();
  }

  /* ===== Arranque ======================================================== */

  $("btn-theme").addEventListener("click", cycleTheme);
  $("btn-sidebar").addEventListener("click", toggleSidebar);
  systemDark.addEventListener("change", applyTheme);
  document.addEventListener("keydown", onKey);
  applyTheme();
})();
