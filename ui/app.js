/* Interfaz de mdreader.
 *
 * Pestanas con historial, indice con la seccion actual, documentos de la
 * carpeta, links, imagenes, formulas, diagramas, zoom y tema.
 *
 * Todo lo que toca el disco o el sistema se pide a Rust con invoke(). El HTML
 * del documento llega ya saneado; igual se parsea en un <template> (inerte:
 * no carga imagenes ni corre nada) antes de ponerlo en la pagina.
 *
 * Las preferencias, la posicion de cada documento y las pestanas se guardan
 * del lado de Rust (state.rs); aca solo se reportan los cambios.
 */

(function () {
  "use strict";

  var invoke = window.__TAURI__.core.invoke;
  var listen = window.__TAURI__.event.listen;

  var THEME_ORDER = ["system", "dark", "light"];
  var THEME_LABEL = { system: "Sistema", dark: "Oscuro", light: "Claro" };
  var ZOOM_MIN = 0.6;
  var ZOOM_MAX = 2;
  var REMOTE_PREFIX = "mdremote:";
  var MARKDOWN_EXT = /\.(md|markdown|mdown|mkd|mkdn)$/i;
  var MONTHS = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sep", "oct", "nov", "dic"];

  var root = document.documentElement;
  var app = document.querySelector(".app");
  var canvas = $("canvas");
  var systemDark = window.matchMedia("(prefers-color-scheme: dark)");

  /* Cada pestana: { id, entries: [{path, scroll}], index, doc, view, remoteAllowed } */
  var tabs = [];
  var active = null;
  var nextTabId = 1;
  var folderCache = {};
  var openDirs = {};
  var prefs = { theme: "system", zoom: 1, full_width: false, sidebar: true, edit_split: 0.5, sidebar_width: 272, content_width: 760 };
  var recents = [];
  var search = { open: false, query: "", caseSensitive: false, hits: [], index: 0, view: null };
  var palette = { open: false, items: [], selected: 0, query: "" };
  var exporting = false;
  var pdfToastTimer = null;
  var currentPdfPath = "";
  var liveReload = false;

  function savePrefs() {
    invoke("set_prefs", { prefs: prefs }).catch(function () {});
  }

  function $(id) {
    return document.getElementById(id);
  }

  function el(tag, className, text) {
    var node = document.createElement(tag);
    if (className) node.className = className;
    if (text != null) node.textContent = text;
    return node;
  }

  function icon(name, extra) {
    var svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("class", "icon icon-sm" + (extra ? " " + extra : ""));
    var use = document.createElementNS("http://www.w3.org/2000/svg", "use");
    use.setAttribute("href", "#i-" + name);
    svg.appendChild(use);
    return svg;
  }

  function fmt(n) {
    return n.toLocaleString("es-PE");
  }

  /* ===== Avisos ========================================================== */

  var toastTimer = null;

  function toast(message) {
    var node = $("toast");
    node.textContent = message;
    node.hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () {
      node.hidden = true;
    }, 3200);
  }

  function fail(err) {
    toast(String(err));
  }

  /* ===== Pantalla de inicio y recientes ================================= */

  function shortenHome(path) {
    return String(path || "").replace(/^\/home\/[^/]+/, "~");
  }

  function relativeTime(seconds) {
    var diff = Math.max(0, Date.now() / 1000 - seconds);
    if (diff < 60) return "recién";
    var date = new Date(seconds * 1000);
    var today = new Date();
    var startToday = new Date(today.getFullYear(), today.getMonth(), today.getDate()).getTime();
    var startDate = new Date(date.getFullYear(), date.getMonth(), date.getDate()).getTime();
    var days = Math.round((startToday - startDate) / 86400000);
    if (days <= 0) {
      if (diff < 3600) return "hace " + Math.floor(diff / 60) + " min";
      return "hace " + Math.floor(diff / 3600) + " h";
    }
    if (days === 1) return "ayer";
    if (days < 7) return "hace " + days + " días";
    var label = date.getDate() + " " + MONTHS[date.getMonth()];
    if (date.getFullYear() !== today.getFullYear()) label += " " + date.getFullYear();
    return label;
  }

  function refreshRecents() {
    return invoke("get_state").then(function (state) {
      recents = state.recents || [];
      if (!active) renderRecents();
    }).catch(function () {});
  }

  function renderRecents() {
    var list = $("recents");
    list.textContent = "";
    var empty = recents.length === 0;
    list.hidden = empty;
    $("recents-empty").hidden = !empty;
    $("clear-recents").hidden = empty;
    recents.forEach(function (recent) {
      list.appendChild(recentRow(recent));
    });
  }

  function recentRow(recent) {
    var pct = Math.round(Math.max(0, Math.min(1, recent.progress || 0)) * 100);
    var done = pct >= 100;
    var row = el("div", "recent-row" + (recent.exists ? "" : " is-missing"));
    row.tabIndex = 0;
    row.setAttribute("role", "button");
    row.title = recent.path;
    row.addEventListener("click", function (event) {
      if (event.target.closest(".recent-remove")) return;
      openRecent(recent);
    });
    row.addEventListener("keydown", function (event) {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        openRecent(recent);
      }
    });

    var box = el("span", "recent-icon");
    box.appendChild(icon("file"));
    row.appendChild(box);

    var main = el("span", "recent-main");
    var top = el("span", "recent-top");
    top.appendChild(el("span", "recent-name", recent.name));
    if (!recent.exists) top.appendChild(el("span", "recent-missing", "No existe"));
    main.appendChild(top);
    main.appendChild(el("span", "recent-dir", shortenHome(recent.dir)));
    row.appendChild(main);

    var meter = el("span", "recent-meter");
    var bar = el("span", "recent-bar");
    var fill = el("span", "recent-fill" + (done ? " is-done" : ""));
    fill.style.width = pct + "%";
    bar.appendChild(fill);
    meter.appendChild(bar);
    meter.appendChild(el("span", "recent-pct", done ? "leído" : pct <= 0 ? "nuevo" : pct + "%"));
    row.appendChild(meter);

    row.appendChild(el("span", "recent-time", relativeTime(recent.opened)));
    var remove = el("button", "recent-remove");
    remove.title = "Quitar de recientes";
    remove.setAttribute("aria-label", "Quitar " + recent.name + " de recientes");
    remove.appendChild(icon("x"));
    remove.addEventListener("click", function (event) {
      event.stopPropagation();
      removeRecent(recent.path);
    });
    row.appendChild(remove);
    return row;
  }

  function openRecent(recent) {
    if (!recent.exists) {
      toast("El archivo ya no existe: " + recent.path);
      return;
    }
    openPath(recent.path);
  }

  function removeRecent(path) {
    invoke("forget_recent", { path: path })
      .then(function () {
        recents = recents.filter(function (r) { return r.path !== path; });
        renderRecents();
      })
      .catch(fail);
  }

  function clearRecents() {
    invoke("clear_recents")
      .then(function () {
        recents = [];
        renderRecents();
      })
      .catch(fail);
  }

  function draggedMarkdown(paths) {
    return (paths || []).filter(function (path) {
      return MARKDOWN_EXT.test(path);
    });
  }

  /* ===== Tema ============================================================ */

  function themePreference() {
    return THEME_ORDER.indexOf(prefs.theme) >= 0 ? prefs.theme : "system";
  }

  function isDark() {
    return root.getAttribute("data-theme") === "dark";
  }

  function applyTheme() {
    var pref = themePreference();
    var dark = pref === "dark" || (pref === "system" && systemDark.matches);
    var changed = isDark() !== dark;
    root.setAttribute("data-theme", dark ? "dark" : "light");
    $("st-theme").textContent =
      pref === "system" ? "Sistema · " + (dark ? "oscuro" : "claro") : THEME_LABEL[pref];
    /* El icono muestra a que tema se pasa con el siguiente clic. */
    $("btn-theme").querySelector("use").setAttribute("href", dark ? "#i-sun" : "#i-moon");
    if (changed) redrawDiagrams();
  }

  function cycleTheme() {
    var next = THEME_ORDER[(THEME_ORDER.indexOf(themePreference()) + 1) % THEME_ORDER.length];
    prefs.theme = next;
    savePrefs();
    applyTheme();
  }

  /* ===== Zoom y ancho ==================================================== */

  function zoom() {
    var z = prefs.zoom;
    return z >= ZOOM_MIN && z <= ZOOM_MAX ? z : 1;
  }

  function setZoom(z) {
    z = Math.round(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) * 10) / 10;
    prefs.zoom = z;
    savePrefs();
    applyZoom();
  }

  function applyZoom() {
    /* Mantiene a la vista el mismo punto del documento al cambiar el tamano. */
    var ratio = active ? scrollRatio(active) : 0;
    root.style.setProperty("--doc-zoom", String(zoom()));
    $("st-zoom").textContent = Math.round(zoom() * 100) + "%";
    if (active) {
      var s = active.view;
      s.style.scrollBehavior = "auto";
      s.scrollTop = ratio * (s.scrollHeight - s.clientHeight);
      s.style.scrollBehavior = "";
    }
  }

  function applyWidth() {
    var full = !!prefs.full_width;
    app.classList.toggle("full-width", full);
    $("btn-width").classList.toggle("is-on", full);
    $("btn-width").setAttribute("aria-pressed", String(full));
  }

  function toggleWidth() {
    prefs.full_width = !prefs.full_width;
    savePrefs();
    applyWidth();
  }

  /* ===== Panel lateral =================================================== */

  function applySidebar() {
    app.classList.toggle("no-sidebar", !prefs.sidebar);
    $("btn-sidebar").classList.toggle("is-on", !!prefs.sidebar);
    $("btn-sidebar").setAttribute("aria-pressed", String(!!prefs.sidebar));
  }

  function toggleSidebar() {
    prefs.sidebar = !prefs.sidebar;
    savePrefs();
    applySidebar();
  }

  function applySidebarWidth() {
    var width = prefs.sidebar_width;
    if (!(width >= 200 && width <= 480)) width = 272;
    root.style.setProperty("--sidebar-w", width + "px");
  }

  function setSidebarWidth(width) {
    prefs.sidebar_width = Math.round(Math.min(480, Math.max(200, width)));
    applySidebarWidth();
  }

  function applyEditSplit() {
    var ratio = prefs.edit_split;
    if (!(ratio >= 0.25 && ratio <= 0.75)) ratio = 0.5;
    root.style.setProperty("--edit-split", (ratio * 100).toFixed(2) + "%");
  }

  function setEditSplit(ratio) {
    prefs.edit_split = Math.min(0.75, Math.max(0.25, ratio));
    applyEditSplit();
    document.querySelectorAll(".edit-resizer").forEach(function (node) {
      node.setAttribute("aria-valuenow", String(Math.round(prefs.edit_split * 100)));
    });
  }

  function contentWidth() {
    var width = prefs.content_width;
    return width >= 360 && width <= 2000 ? width : 760;
  }

  function applyContentWidth() {
    root.style.setProperty("--paper-width", contentWidth() + "px");
    document.querySelectorAll(".content-resizer").forEach(function (node) {
      node.setAttribute("aria-valuenow", String(Math.round(contentWidth())));
    });
  }

  function setContentWidth(width) {
    prefs.content_width = Math.round(Math.min(2000, Math.max(360, width)));
    applyContentWidth();
  }

  function initContentResizer(tab, paper, side) {
    var resizer = el("div", "content-resizer content-resizer-" + side);
    resizer.tabIndex = 0;
    resizer.setAttribute("role", "separator");
    resizer.setAttribute("aria-orientation", "vertical");
    resizer.setAttribute("aria-label", "Ajustar ancho del contenido");
    resizer.setAttribute("aria-valuemin", "360");
    resizer.setAttribute("aria-valuemax", "2000");
    resizer.setAttribute("aria-valuenow", String(Math.round(contentWidth())));
    resizer.addEventListener("pointerdown", function (event) {
      if (event.button !== 0) return;
      event.preventDefault();
      resizer.setPointerCapture(event.pointerId);
      resizer.classList.add("is-dragging");
      var scroller = paper.closest(".doc-scroll");
      var box = paper.getBoundingClientRect();
      var center = box.left + box.width / 2;
      var available = Math.max(120, scroller.clientWidth - 64);
      var move = function (moveEvent) {
        var width = side === "right" ? (moveEvent.clientX - center) * 2 : (center - moveEvent.clientX) * 2;
        var min = Math.min(360, available);
        var max = Math.max(min, available);
        setContentWidth(Math.min(max, Math.max(min, width)));
      };
      var end = function () {
        resizer.classList.remove("is-dragging");
        resizer.removeEventListener("pointermove", move);
        resizer.removeEventListener("pointerup", end);
        resizer.removeEventListener("pointercancel", end);
        savePrefs();
      };
      resizer.addEventListener("pointermove", move);
      resizer.addEventListener("pointerup", end);
      resizer.addEventListener("pointercancel", end);
    });
    resizer.addEventListener("dblclick", function () {
      setContentWidth(760);
      savePrefs();
    });
    resizer.addEventListener("keydown", function (event) {
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        setContentWidth(contentWidth() + (event.key === "ArrowRight" ? 24 : -24));
        savePrefs();
      } else if (event.key === "Home") {
        event.preventDefault();
        setContentWidth(760);
        savePrefs();
      }
    });
    return resizer;
  }

  function initSidebarResizer() {
    var resizer = $("sidebar-resizer");
    if (!resizer) return;
    resizer.addEventListener("pointerdown", function (event) {
      if (event.button !== 0) return;
      event.preventDefault();
      resizer.setPointerCapture(event.pointerId);
      resizer.classList.add("is-dragging");
      var bodyBox = document.querySelector(".body").getBoundingClientRect();
      var move = function (moveEvent) {
        setSidebarWidth(moveEvent.clientX - bodyBox.left);
      };
      var end = function () {
        resizer.classList.remove("is-dragging");
        resizer.removeEventListener("pointermove", move);
        resizer.removeEventListener("pointerup", end);
        resizer.removeEventListener("pointercancel", end);
        savePrefs();
      };
      resizer.addEventListener("pointermove", move);
      resizer.addEventListener("pointerup", end);
      resizer.addEventListener("pointercancel", end);
    });
    resizer.addEventListener("dblclick", function () {
      setSidebarWidth(272);
      savePrefs();
    });
    resizer.addEventListener("keydown", function (event) {
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        setSidebarWidth(prefs.sidebar_width + (event.key === "ArrowRight" ? 16 : -16));
        savePrefs();
      } else if (event.key === "Home") {
        event.preventDefault();
        setSidebarWidth(272);
        savePrefs();
      }
    });
  }

  /* ===== Scripts bajo demanda ============================================ */

  var loaded = {};

  function loadScript(src) {
    if (!loaded[src]) {
      loaded[src] = new Promise(function (resolve, reject) {
        var script = document.createElement("script");
        script.src = src;
        script.onload = resolve;
        script.onerror = function () {
          reject(new Error("No se pudo cargar " + src + " (falta correr scripts/fetch-vendor.sh)"));
        };
        document.head.appendChild(script);
      });
    }
    return loaded[src];
  }

  function loadStyle(href) {
    if (loaded[href]) return;
    loaded[href] = true;
    var link = document.createElement("link");
    link.rel = "stylesheet";
    link.href = href;
    document.head.appendChild(link);
  }

  function renderMath(container) {
    var nodes = container.querySelectorAll(".math");
    if (!nodes.length) return;
    loadStyle("vendor/katex.min.css");
    return loadScript("vendor/katex.min.js")
      .then(function () {
        nodes.forEach(function (node) {
          window.katex.render(node.textContent, node, {
            displayMode: node.classList.contains("block"),
            throwOnError: false
          });
        });
      })
      .catch(fail);
  }

  var mermaidReady = null;

  function renderDiagrams(container) {
    var nodes = Array.prototype.slice.call(container.querySelectorAll("pre.mermaid"));
    if (!nodes.length) return;
    nodes.forEach(function (node) {
      if (!node.dataset.source) node.dataset.source = node.textContent;
    });
    mermaidReady = mermaidReady || loadScript("vendor/mermaid.min.js");
    return mermaidReady
      .then(function () {
        window.mermaid.initialize({
          startOnLoad: false,
          securityLevel: "strict",
          theme: isDark() ? "dark" : "default",
          fontFamily: getComputedStyle(root).getPropertyValue("--font-ui")
        });
        return window.mermaid.run({ nodes: nodes, suppressErrors: true });
      })
      .catch(fail);
  }

  /* Mermaid hornea los colores en el SVG: con otro tema hay que redibujar. */
  function redrawDiagramsIn(tab) {
    if (!tab || !tab.view) return Promise.resolve();
    tab.view.querySelectorAll("pre.mermaid[data-source]").forEach(function (node) {
      node.removeAttribute("data-processed");
      node.textContent = node.dataset.source;
    });
    tab.diagramsReady = renderDiagrams(tab.view) || Promise.resolve();
    return tab.diagramsReady;
  }

  function redrawDiagrams() {
    return Promise.all(tabs.map(redrawDiagramsIn));
  }

  /* ===== Vista de un documento =========================================== */

  function buildView(tab) {
    var doc = tab.doc;
    var scroller = el("div", "doc-scroll");
    var wrap = el("div", "doc-wrap");
    var paper = el("article", "paper");

    var template = document.createElement("template");
    template.innerHTML = doc.render.html;
    var body = template.content;

    prepareImages(body, tab);
    prepareCode(body);
    prepareTables(body);
    prepareLinks(body);

    if (doc.render.remote_images > 0 && !tab.remoteAllowed) {
      paper.appendChild(remoteNotice(tab, doc.render.remote_images));
    }
    paper.appendChild(body);
    paper.appendChild(initContentResizer(tab, paper, "left"));
    paper.appendChild(initContentResizer(tab, paper, "right"));
    wrap.appendChild(paper);
    scroller.appendChild(wrap);

    scroller.addEventListener("scroll", onScroll, { passive: true });
    paper.addEventListener("click", onDocClick);
    return scroller;
  }

  function prepareImages(body, tab) {
    body.querySelectorAll("img").forEach(function (img) {
      var src = img.getAttribute("src") || "";
      if (src.indexOf(REMOTE_PREFIX) !== 0) return;
      var url = src.slice(REMOTE_PREFIX.length);
      img.dataset.remote = url;
      if (tab.remoteAllowed) {
        img.src = url;
        return;
      }
      img.removeAttribute("src");
      img.hidden = true;
      var holder = el("span", "remote-blocked");
      holder.title = url;
      holder.appendChild(icon("image"));
      holder.appendChild(el("span", null, img.getAttribute("alt") || hostOf(url)));
      img.parentNode.insertBefore(holder, img);
    });
    body.querySelectorAll("source[srcset]").forEach(function (source) {
      var srcset = source.getAttribute("srcset");
      if (srcset.indexOf(REMOTE_PREFIX) < 0) return;
      source.dataset.remote = srcset.split(REMOTE_PREFIX).join("");
      if (tab.remoteAllowed) source.srcset = source.dataset.remote;
      else source.removeAttribute("srcset");
    });
  }

  function hostOf(url) {
    var match = /^[a-z]+:\/\/([^/]+)/i.exec(url);
    return match ? match[1] : url;
  }

  function remoteNotice(tab, count) {
    var notice = el("div", "remote-notice");
    notice.appendChild(icon("image"));
    notice.appendChild(
      el(
        "span",
        null,
        count === 1
          ? "Se bloqueó 1 imagen remota para que el documento no haga peticiones a internet."
          : "Se bloquearon " + count + " imágenes remotas para que el documento no haga peticiones a internet."
      )
    );
    var button = el("button", null, "Mostrar en este documento");
    button.addEventListener("click", function () {
      allowRemote(tab);
    });
    notice.appendChild(button);
    return notice;
  }

  function allowRemote(tab) {
    tab.remoteAllowed = true;
    tab.doc.remote_allowed = true;
    invoke("set_remote_allowed", { path: tab.doc.path, allowed: true }).catch(function () {});
    var view = tab.mode === "edit" && tab.editor ? tab.editor.paper : tab.view;
    var notice = view.querySelector(".remote-notice");
    if (notice) notice.remove();
    view.querySelectorAll(".remote-blocked").forEach(function (holder) {
      holder.remove();
    });
    view.querySelectorAll("img[data-remote]").forEach(function (img) {
      img.hidden = false;
      img.src = img.dataset.remote;
    });
    view.querySelectorAll("source[data-remote]").forEach(function (source) {
      source.srcset = source.dataset.remote;
    });
  }

  function prepareCode(body) {
    body.querySelectorAll(".code-block").forEach(function (block) {
      var tools = el("div", "code-tools");
      var lang = block.getAttribute("data-lang");
      if (lang) tools.appendChild(el("span", "code-lang", lang));
      var copy = el("button", "code-copy", "Copiar");
      copy.type = "button";
      tools.appendChild(copy);
      block.insertBefore(tools, block.firstChild);
    });
  }

  /* Las tablas anchas scrollean solas en vez de ensanchar la hoja. */
  function prepareTables(body) {
    body.querySelectorAll("table").forEach(function (table) {
      var wrap = el("div", "table-scroll");
      table.parentNode.insertBefore(wrap, table);
      wrap.appendChild(table);
    });
  }

  function prepareLinks(body) {
    body.querySelectorAll("a[href]").forEach(function (a) {
      var href = a.getAttribute("href");
      if (!/^[a-z][a-z0-9+.-]+:/i.test(href) && href.charAt(0) !== "#" && href.indexOf("//") !== 0) {
        a.classList.add("is-internal");
      }
      a.title = a.title || href;
    });
  }

  /* ===== Clics dentro del documento ====================================== */

  function onDocClick(event) {
    var copy = event.target.closest(".code-copy");
    if (copy) {
      copyCode(copy);
      return;
    }
    var link = event.target.closest("a[href]");
    if (!link) return;
    event.preventDefault();
    followLink(link.getAttribute("href"), event.ctrlKey || event.button === 1);
  }

  function copyCode(button) {
    var code = button.closest(".code-block").querySelector("pre").innerText.replace(/\n$/, "");
    var done = function () {
      button.textContent = "Copiado";
      button.classList.add("is-done");
      setTimeout(function () {
        button.textContent = "Copiar";
        button.classList.remove("is-done");
      }, 1400);
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(code).then(done, function () {
        legacyCopy(code) ? done() : toast("No se pudo copiar");
      });
    } else if (legacyCopy(code)) {
      done();
    }
  }

  function legacyCopy(text) {
    var area = el("textarea");
    area.value = text;
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    var ok = false;
    try {
      ok = document.execCommand("copy");
    } catch (e) {
      ok = false;
    }
    area.remove();
    return ok;
  }

  function followLink(href, inNewTab) {
    if (!active) return;
    invoke("resolve_link", { from: active.doc.path, href: href })
      .then(function (target) {
        switch (target.kind) {
          case "anchor":
            scrollToAnchor(active, target.fragment);
            break;
          case "external":
            return invoke("open_external", { url: target.url });
          case "markdown":
            if (inNewTab) return openInNewTab(target.path, target.fragment);
            return navigate(active, target.path, target.fragment);
          case "file":
            return invoke("open_path", { path: target.path });
          case "missing":
            toast("No existe: " + target.path);
            break;
          default:
            toast("Ese tipo de link no se abre desde un documento");
        }
      })
      .catch(fail);
  }

  function scrollToAnchor(tab, fragment) {
    var editing = tab.mode === "edit" && tab.editor;
    var root = editing ? tab.editor.paper : tab.view;
    var view = editing ? tab.editor.previewScroll : tab.view;
    var target = fragment && root.querySelector('[id="' + CSS.escape(fragment) + '"]');
    if (!target) {
      if (fragment) toast("No hay una sección «" + fragment + "» en este documento");
      return;
    }
    view.scrollTop += target.getBoundingClientRect().top - view.getBoundingClientRect().top - 20;
    target.classList.remove("is-target");
    void target.offsetWidth;
    target.classList.add("is-target");
  }

  /* ===== Busqueda en el documento ======================================== */

  /* Separa cada letra original de su forma sin tildes (y sin mayusculas si
   * no se distingue), para poder resaltar el rango exacto en el texto. */
  function foldText(text, caseSensitive) {
    var out = "";
    var starts = [];
    var ends = [];
    for (var i = 0; i < text.length;) {
      var cp = text.codePointAt(i);
      var step = cp > 0xffff ? 2 : 1;
      var j = i + step;
      while (j < text.length && /[\u0300-\u036f]/.test(text[j])) j++;
      var folded = text.slice(i, j).normalize("NFD").replace(/[\u0300-\u036f]/g, "");
      if (!caseSensitive) folded = folded.toLowerCase();
      for (var k = 0; k < folded.length; k++) {
        out += folded[k];
        starts.push(i);
        ends.push(j);
      }
      i = j;
    }
    return { text: out, starts: starts, ends: ends };
  }

  function wrapSearchRanges(node, ranges) {
    var text = node.nodeValue;
    var frag = document.createDocumentFragment();
    var spans = [];
    var pos = 0;
    ranges.forEach(function (range) {
      if (range.start > pos) frag.appendChild(document.createTextNode(text.slice(pos, range.start)));
      var span = document.createElement("span");
      span.className = "search-hit";
      span.textContent = text.slice(range.start, range.end);
      spans.push(span);
      frag.appendChild(span);
      pos = range.end;
    });
    if (pos < text.length) frag.appendChild(document.createTextNode(text.slice(pos)));
    node.parentNode.replaceChild(frag, node);
    return spans;
  }

  function collectSearchHits(root, query, caseSensitive) {
    var needle = foldText(query, caseSensitive).text;
    if (!needle) return [];
    var walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, {
      acceptNode: function (node) {
        if (node.nodeType === Node.TEXT_NODE) return NodeFilter.FILTER_ACCEPT;
        if (node.nodeType !== Node.ELEMENT_NODE) return NodeFilter.FILTER_SKIP;
        if (node.matches("script, style, noscript, svg, .code-tools, .remote-notice, .math")) {
          return NodeFilter.FILTER_REJECT;
        }
        return NodeFilter.FILTER_SKIP;
      }
    });
    var nodes = [];
    while (walker.nextNode()) nodes.push(walker.currentNode);
    var hits = [];
    nodes.forEach(function (node) {
      var text = node.nodeValue;
      if (!text) return;
      var folded = foldText(text, caseSensitive);
      var ranges = [];
      var pos = 0;
      while (pos <= folded.text.length) {
        var found = folded.text.indexOf(needle, pos);
        if (found < 0) break;
        ranges.push({
          start: folded.starts[found],
          end: folded.ends[found + needle.length - 1]
        });
        pos = found + needle.length;
      }
      if (ranges.length) hits = hits.concat(wrapSearchRanges(node, ranges));
    });
    return hits;
  }

  function clearSearchIn(view) {
    if (!view) return;
    var spans = view.querySelectorAll(".search-hit");
    if (!spans.length) return;
    var parents = [];
    spans.forEach(function (span) {
      var parent = span.parentNode;
      parent.replaceChild(document.createTextNode(span.textContent), span);
      if (parents.indexOf(parent) < 0) parents.push(parent);
    });
    parents.forEach(function (parent) { parent.normalize(); });
  }

  function clearSearchHighlights() {
    if (search.view) clearSearchIn(search.view);
    search.view = null;
    search.hits = [];
    search.index = 0;
    updateSearchCount();
  }

  function runSearch(query) {
    if (!active || !active.view) return;
    if (search.view && search.view !== active.view) clearSearchIn(search.view);
    search.view = active.view;
    clearSearchIn(active.view);
    search.query = query;
    search.hits = [];
    search.index = 0;
    if (!query) {
      updateSearchCount();
      return;
    }
    search.hits = collectSearchHits(active.view, query, search.caseSensitive);
    highlightCurrent(true);
  }

  function updateSearchCount() {
    var total = search.hits.length;
    $("search-count").textContent = total ? (search.index + 1) + " de " + total : "0 de 0";
    $("search-prev").disabled = total === 0;
    $("search-next").disabled = total === 0;
  }

  function highlightCurrent(scroll) {
    search.hits.forEach(function (hit, i) {
      hit.classList.toggle("is-current", i === search.index);
    });
    updateSearchCount();
    if (!scroll || !search.hits.length || !active || search.view !== active.view) return;
    centerHit(active, search.hits[search.index]);
  }

  function centerHit(tab, hit) {
    var view = tab.view;
    var box = view.getBoundingClientRect();
    var rect = hit.getBoundingClientRect();
    view.style.scrollBehavior = "auto";
    view.scrollTop += rect.top + rect.height / 2 - (box.top + box.height / 2);
    view.style.scrollBehavior = "";
  }

  function openSearch() {
    if (!active || active.mode === "edit") return;
    search.open = true;
    $("search-bar").hidden = false;
    var input = $("search-input");
    input.focus();
    input.select();
    if (input.value) runSearch(input.value);
    else clearSearchHighlights();
  }

  function closeSearch() {
    clearSearchHighlights();
    search.open = false;
    $("search-bar").hidden = true;
  }

  function stepSearch(delta) {
    if (!search.hits.length) return;
    search.index = (search.index + delta + search.hits.length) % search.hits.length;
    highlightCurrent(true);
  }

  function toggleSearchCase() {
    search.caseSensitive = !search.caseSensitive;
    $("search-case").classList.toggle("is-on", search.caseSensitive);
    $("search-case").setAttribute("aria-pressed", String(search.caseSensitive));
    runSearch($("search-input").value);
  }

  /* Si la pestana activa cambio, la busqueda se aplica a su documento. */
  function syncSearchToActive() {
    if (!search.open) return;
    if (!active || !active.view || active.mode === "edit") {
      closeSearch();
      return;
    }
    runSearch($("search-input").value);
  }

  /* ===== Paleta de comandos ============================================== */

  function nextThemeValue() {
    return THEME_ORDER[(THEME_ORDER.indexOf(themePreference()) + 1) % THEME_ORDER.length];
  }

  function nextThemeName() {
    var next = nextThemeValue();
    if (next === "dark") return "Cambiar a tema oscuro";
    if (next === "light") return "Cambiar a tema claro";
    return "Cambiar al tema del sistema";
  }

  function nextThemeIcon() {
    var next = nextThemeValue();
    if (next === "dark") return "moon";
    if (next === "light") return "sun";
    return "sliders";
  }

  /* Todo lo que hacen un boton o un atajo vive aca, y la paleta, los botones
   * y los atajos llaman al mismo comando por id. */
  var commands = [
    { id: "open-file", name: "Abrir archivo…", shortcut: "Ctrl O", icon: "file", frequent: true, run: pickAndOpen },
    { id: "open-folder", name: "Abrir carpeta…", shortcut: "Ctrl Shift O", icon: "folder", frequent: true, run: pickFolderAndOpen },
    { id: "search-doc", name: "Buscar en el documento", shortcut: "Ctrl F", icon: "search", frequent: true, when: function () { return !!active && active.mode !== "edit"; }, run: openSearch },
    { id: "export-pdf", name: "Exportar a PDF…", shortcut: "Ctrl P", icon: "pdf", frequent: true, when: function () { return !!active && active.mode !== "edit"; }, run: exportPdf },
    { id: "toggle-mode", name: function () { return active && active.mode === "edit" ? "Volver a lectura" : "Editar documento"; }, shortcut: "Ctrl E", icon: function () { return active && active.mode === "edit" ? "book" : "pen"; }, frequent: true, when: function () { return !!active; }, run: toggleEditMode },
    { id: "save-document", name: "Guardar documento", shortcut: "Ctrl S", icon: "check", when: function () { return !!active && active.dirty; }, run: saveActiveTab },
    { id: "theme", name: nextThemeName, shortcut: "Ctrl Shift T", icon: nextThemeIcon, frequent: true, run: cycleTheme },
    { id: "sidebar", name: "Mostrar u ocultar el índice", shortcut: "Ctrl B", icon: "panel", frequent: true, run: toggleSidebar },
    { id: "width", name: "Ancho completo", shortcut: "Ctrl Shift W", icon: "width", frequent: true, run: toggleWidth },
    { id: "zoom-in", name: "Acercar", shortcut: "Ctrl +", icon: "plus", run: function () { setZoom(zoom() + 0.1); } },
    { id: "zoom-out", name: "Alejar", shortcut: "Ctrl -", icon: "minus", run: function () { setZoom(zoom() - 0.1); } },
    { id: "zoom-reset", name: "Zoom al 100%", shortcut: "Ctrl 0", icon: "reset", run: function () { setZoom(1); } },
    { id: "back", name: "Atrás", shortcut: "Alt ←", icon: "back", when: function () { return !!active && active.index > 0; }, run: function () { go(-1); } },
    { id: "forward", name: "Adelante", shortcut: "Alt →", icon: "forward", when: function () { return !!active && active.index < active.entries.length - 1; }, run: function () { go(1); } },
    { id: "close-tab", name: "Cerrar pestaña", shortcut: "Ctrl W", icon: "x", when: function () { return !!active; }, run: function () { if (active) closeTab(active); } },
    { id: "next-tab", name: "Pestaña siguiente", shortcut: "Ctrl Tab", icon: "forward", when: function () { return tabs.length > 1; }, run: function () { cycleTab(1); } },
    { id: "prev-tab", name: "Pestaña anterior", shortcut: "Ctrl Shift Tab", icon: "back", when: function () { return tabs.length > 1; }, run: function () { cycleTab(-1); } },
    { id: "clear-recents", name: "Limpiar lista de recientes", icon: "x", when: function () { return !active && recents.length > 0; }, run: clearRecents }
  ];

  function commandName(cmd) {
    return typeof cmd.name === "function" ? cmd.name() : cmd.name;
  }

  function commandIcon(cmd) {
    return typeof cmd.icon === "function" ? cmd.icon() : cmd.icon;
  }

  function runCommand(id) {
    for (var i = 0; i < commands.length; i++) {
      if (commands[i].id !== id) continue;
      var cmd = commands[i];
      if (cmd.when && !cmd.when()) return false;
      cmd.run();
      return true;
    }
    return false;
  }

  function fuzzyScore(text, query) {
    var hay = foldText(String(text), false).text;
    var needle = foldText(query, false).text;
    if (!needle) return 0;
    var direct = hay.indexOf(needle);
    if (direct >= 0) {
      return 1000 - direct * 4 - Math.max(0, hay.length - needle.length) * 0.5 + (direct === 0 ? 120 : 0);
    }
    var ti = 0;
    var qi = 0;
    var score = 0;
    var last = -2;
    var streak = 0;
    while (ti < hay.length && qi < needle.length) {
      if (hay[ti] === needle[qi]) {
        var bonus = 1;
        if (last === ti - 1) {
          streak++;
          bonus += streak * 4;
        } else {
          streak = 0;
        }
        if (ti === 0 || /[\s/._-]/.test(hay[ti - 1])) bonus += 8;
        score += bonus;
        last = ti;
        qi++;
      }
      ti++;
    }
    if (qi < needle.length) return -1;
    return score - hay.length * 0.05;
  }

  function dirOfPath(path) {
    var slash = path.lastIndexOf("/");
    return slash > 0 ? path.slice(0, slash) : "/";
  }

  function flattenFolderFiles(entries, out) {
    (entries || []).forEach(function (entry) {
      if (entry.is_dir) flattenFolderFiles(entry.children, out);
      else out.push(entry);
    });
  }

  function allPaletteFiles() {
    var files = [];
    var seen = {};
    function add(path) {
      if (!path || seen[path]) return;
      seen[path] = true;
      var parts = path.split("/");
      files.push({ path: path, name: parts[parts.length - 1] || path, dir: dirOfPath(path) });
    }
    recents.forEach(function (recent) {
      if (recent.exists) add(recent.path);
    });
    if (active) {
      var entries = [];
      flattenFolderFiles(folderCache[active.doc.dir] || [], entries);
      entries.forEach(function (entry) { add(entry.path); });
    }
    return files;
  }

  function filePaletteItem(file, group) {
    return {
      kind: "file",
      group: group,
      icon: "file",
      label: file.name,
      sub: shortenHome(file.dir),
      path: file.path
    };
  }

  function headingPaletteItem(heading, group) {
    return {
      kind: "heading",
      group: group,
      label: heading.text,
      level: heading.level,
      anchor: heading.anchor
    };
  }

  function commandPaletteItem(cmd, group) {
    return {
      kind: "command",
      group: group,
      icon: commandIcon(cmd),
      label: commandName(cmd),
      shortcut: cmd.shortcut,
      id: cmd.id
    };
  }

  function buildPaletteItems() {
    var raw = $("palette-input").value;
    palette.query = raw;
    var filter = null;
    var needle = raw.trim();
    if (raw.charAt(0) === "#") {
      filter = "headings";
      needle = raw.slice(1).trim();
    } else if (raw.charAt(0) === "@") {
      filter = "files";
      needle = raw.slice(1).trim();
    } else if (raw.charAt(0) === ">") {
      filter = "commands";
      needle = raw.slice(1).trim();
    }
    var items = [];
    var headings = active ? active.doc.render.headings : [];
    var files = allPaletteFiles();
    var available = commands.filter(function (cmd) {
      return !cmd.when || cmd.when();
    });

    if (!needle) {
      if (filter === "headings") {
        headings.forEach(function (h) { items.push(headingPaletteItem(h, "EN ESTE DOCUMENTO")); });
      } else if (filter === "files") {
        files.forEach(function (f) { items.push(filePaletteItem(f, "ARCHIVOS")); });
      } else if (filter === "commands") {
        available.forEach(function (c) { items.push(commandPaletteItem(c, "COMANDOS")); });
      } else {
        recents.filter(function (r) { return r.exists; }).slice(0, 3).forEach(function (r) {
          items.push(filePaletteItem({ path: r.path, name: r.name, dir: r.dir }, "RECIENTES"));
        });
        headings.slice(0, 4).forEach(function (h) { items.push(headingPaletteItem(h, "EN ESTE DOCUMENTO")); });
        available.filter(function (c) { return c.frequent; }).forEach(function (c) {
          items.push(commandPaletteItem(c, "COMANDOS"));
        });
      }
      return items;
    }

    function matched(list, textOf, limit) {
      var scored = [];
      list.forEach(function (entry, order) {
        var score = fuzzyScore(textOf(entry), needle);
        if (score >= 0) scored.push({ entry: entry, score: score, order: order });
      });
      scored.sort(function (a, b) { return b.score - a.score || a.order - b.order; });
      return scored.slice(0, limit).map(function (s) { return s.entry; });
    }

    if (!filter || filter === "files") {
      matched(files, function (f) { return f.name + " " + f.dir; }, 12).forEach(function (f) {
        items.push(filePaletteItem(f, "ARCHIVOS"));
      });
    }
    if (!filter || filter === "headings") {
      matched(headings, function (h) { return h.text; }, 8).forEach(function (h) {
        items.push(headingPaletteItem(h, "EN ESTE DOCUMENTO"));
      });
    }
    if (!filter || filter === "commands") {
      matched(available, commandName, 12).forEach(function (c) {
        items.push(commandPaletteItem(c, "COMANDOS"));
      });
    }
    return items;
  }

  function revealPaletteRow(row) {
    if (!row) return;
    var box = $("palette-list");
    var top = row.getBoundingClientRect().top - box.getBoundingClientRect().top;
    var bottom = top + row.offsetHeight;
    var margin = 32;
    if (top < margin) box.scrollTop += top - margin;
    else if (bottom > box.clientHeight - margin) box.scrollTop += bottom - box.clientHeight + margin;
  }

  function setPaletteSelected(index, scroll) {
    var total = palette.items.length;
    if (!total) return;
    palette.selected = (index + total) % total;
    var rows = $("palette-list").querySelectorAll(".palette-item");
    rows.forEach(function (row, i) {
      row.classList.toggle("is-selected", i === palette.selected);
    });
    if (scroll !== false) revealPaletteRow(rows[palette.selected]);
  }

  function stepPalette(delta) {
    if (!palette.items.length) return;
    setPaletteSelected(palette.selected + delta, true);
  }

  function renderPalette() {
    var list = $("palette-list");
    list.textContent = "";
    if (!palette.items.length) {
      list.appendChild(el("p", "palette-empty", palette.query.trim() ? "Sin resultados" : "No hay nada para mostrar"));
      return;
    }
    if (palette.selected >= palette.items.length) palette.selected = palette.items.length - 1;
    if (palette.selected < 0) palette.selected = 0;
    var lastGroup = null;
    palette.items.forEach(function (item, index) {
      if (item.group && item.group !== lastGroup) {
        list.appendChild(el("div", "palette-group", item.group));
        lastGroup = item.group;
      }
      var row = el("button", "palette-item" + (index === palette.selected ? " is-selected" : ""));
      row.type = "button";
      row.addEventListener("mousedown", function (event) { event.preventDefault(); });
      row.addEventListener("mousemove", function () {
        if (palette.selected !== index) setPaletteSelected(index, false);
      });
      row.addEventListener("click", function () {
        palette.selected = index;
        activatePaletteItem(item, false);
      });
      if (item.kind === "heading") {
        row.appendChild(el("span", "palette-hash", "#"));
      } else {
        var ic = icon(item.icon || "file");
        ic.classList.add("palette-icon");
        row.appendChild(ic);
      }
      var text = el("span", "palette-text");
      text.appendChild(el("span", "palette-label", item.label));
      if (item.sub) text.appendChild(el("span", "palette-sub", item.sub));
      row.appendChild(text);
      if (item.kind === "heading" && item.level) {
        row.appendChild(el("span", "palette-meta", "H" + item.level));
      } else if (item.shortcut) {
        row.appendChild(el("kbd", "palette-key", item.shortcut));
      }
      list.appendChild(row);
    });
    revealPaletteRow(list.querySelector(".palette-item.is-selected"));
  }

  function refreshPalette(resetSelection) {
    palette.items = buildPaletteItems();
    if (resetSelection || palette.selected >= palette.items.length) palette.selected = 0;
    renderPalette();
  }

  function openPalette(query) {
    if (palette.open) {
      $("palette-input").focus();
      return;
    }
    palette.open = true;
    palette.selected = 0;
    $("palette-backdrop").hidden = false;
    var input = $("palette-input");
    input.value = typeof query === "string" ? query : "";
    refreshPalette(true);
    input.focus();
    if (active) {
      var dir = active.doc.dir;
      if (!folderCache[dir]) {
        invoke("list_folder", { dir: dir }).then(function (entries) {
          folderCache[dir] = entries;
          if (palette.open) refreshPalette(false);
        }).catch(function () {});
      }
    }
  }

  function closePalette() {
    if (!palette.open) return;
    palette.open = false;
    $("palette-backdrop").hidden = true;
    $("palette-input").blur();
  }

  function activatePaletteItem(item, newTab) {
    closePalette();
    if (item.kind === "heading") {
      if (active) scrollToAnchor(active, item.anchor);
      return;
    }
    if (item.kind === "file") {
      if (newTab) openFileInNewTab(item.path);
      else openPath(item.path);
      return;
    }
    if (item.kind === "command") runCommand(item.id);
  }

  function openFileInNewTab(path, fragment) {
    var existing = findTab(path);
    if (existing) {
      activate(existing);
      if (fragment) scrollToAnchor(existing, fragment);
      return Promise.resolve();
    }
    return openInNewTab(path, fragment);
  }

  function runSelectedPalette(newTab) {
    var item = palette.items[palette.selected];
    if (item) activatePaletteItem(item, newTab);
  }

  /* ===== Modo edicion ==================================================== */

  var pendingCloseTabs = [];
  var pendingWindow = null;

  function escapeHtml(text) {
    return String(text)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;");
  }

  function highlightInline(text) {
    var out = "";
    var re = /(`[^`\n]*`)|(\*\*[^*\n]+\*\*)|(\*[^*\n]+\*)|(_[^_\n]+_)|(\[[^\]]+\]\([^)]+\))|(\$[^$\n]+\$)/g;
    var last = 0;
    var match;
    while ((match = re.exec(text))) {
      out += escapeHtml(text.slice(last, match.index));
      var cls = "hl-code-inline";
      if (match[2]) cls = "hl-strong";
      else if (match[3] || match[4]) cls = "hl-em";
      else if (match[5]) cls = "hl-link";
      else if (match[6]) cls = "hl-math";
      out += '<span class="' + cls + '">' + escapeHtml(match[0]) + "</span>";
      last = re.lastIndex;
    }
    out += escapeHtml(text.slice(last));
    return out;
  }

  function highlightMarkdownText(source) {
    var lines = source.split("\n");
    var inFence = false;
    var out = [];
    lines.forEach(function (line) {
      if (/^\s*(```+|~~~+)/.test(line)) {
        out.push('<span class="hl-fence">' + escapeHtml(line) + "</span>");
        inFence = !inFence;
        return;
      }
      if (inFence) {
        out.push('<span class="hl-code">' + escapeHtml(line) + "</span>");
        return;
      }
      if (/^\s*#{1,6}\s/.test(line)) {
        out.push('<span class="hl-heading">' + escapeHtml(line) + "</span>");
        return;
      }
      if (/^\s*([-*_])(\s*\1){2,}\s*$/.test(line)) {
        out.push('<span class="hl-fence">' + escapeHtml(line) + "</span>");
        return;
      }
      var quote = /^(\s*>\s?)(.*)$/.exec(line);
      if (quote) {
        out.push('<span class="hl-fence">' + escapeHtml(quote[1]) + "</span>" + highlightInline(quote[2]));
        return;
      }
      var list = /^(\s*(?:[-*+]|\d+\.)\s+)(.*)$/.exec(line);
      if (list) {
        out.push('<span class="hl-marker">' + escapeHtml(list[1]) + "</span>" + highlightInline(list[2]));
        return;
      }
      out.push(highlightInline(line));
    });
    return out.join("\n");
  }

  function updateEditorHighlight(tab) {
    if (!tab.editor) return;
    var input = tab.editor.input;
    var source = input.value;
    tab.editor.highlight.innerHTML = highlightMarkdownText(source);
    var count = source.split("\n").length;
    var nums = [];
    for (var i = 1; i <= count; i++) nums.push(String(i));
    tab.editor.lines.textContent = nums.join("\n");
    syncEditorScroll(tab);
  }

  function syncEditorScroll(tab) {
    var ed = tab.editor;
    if (!ed) return;
    ed.highlight.scrollTop = ed.input.scrollTop;
    ed.highlight.scrollLeft = ed.input.scrollLeft;
    ed.gutter.scrollTop = ed.input.scrollTop;
  }

  function scrollRatioOf(node) {
    var max = node.scrollHeight - node.clientHeight;
    return max > 0 ? Math.min(1, Math.max(0, node.scrollTop / max)) : 0;
  }

  function onEditorScroll(tab) {
    var ed = tab.editor;
    if (!ed) return;
    syncEditorScroll(tab);
    if (ed.lock === "preview") return;
    ed.lock = "input";
    var ratio = scrollRatioOf(ed.input);
    ed.previewScroll.style.scrollBehavior = "auto";
    ed.previewScroll.scrollTop = ratio * (ed.previewScroll.scrollHeight - ed.previewScroll.clientHeight);
    requestAnimationFrame(function () {
      requestAnimationFrame(function () {
        if (ed.lock === "input") ed.lock = null;
      });
    });
  }

  function onPreviewScroll(tab) {
    var ed = tab.editor;
    if (!ed) return;
    if (ed.lock === "input") return;
    ed.lock = "preview";
    var ratio = scrollRatioOf(ed.previewScroll);
    ed.input.style.scrollBehavior = "auto";
    ed.input.scrollTop = ratio * (ed.input.scrollHeight - ed.input.clientHeight);
    syncEditorScroll(tab);
    requestAnimationFrame(function () {
      requestAnimationFrame(function () {
        if (ed.lock === "preview") ed.lock = null;
      });
    });
  }

  function updateCursorStatus(tab) {
    if (!tab || !tab.editor || tab !== active || tab.mode !== "edit") return;
    var input = tab.editor.input;
    var before = input.value.slice(0, input.selectionStart || 0);
    var lines = before.split("\n");
    var line = lines.length;
    var col = lines[lines.length - 1].length + 1;
    $("st-cursor").textContent = "Ln " + line + ", Col " + col;
  }

  function updateDirty(tab) {
    var dirty = tab.source !== tab.savedSource;
    var changed = tab.dirty !== dirty;
    tab.dirty = dirty;
    if (changed) renderTabs();
    if (tab === active) updateStatus();
  }

  function renderPreviewContent(tab, result) {
    if (!tab.editor) return;
    var ed = tab.editor;
    var ratio = scrollRatioOf(ed.previewScroll);
    var template = document.createElement("template");
    template.innerHTML = result.html;
    var body = template.content;
    prepareImages(body, tab);
    prepareCode(body);
    prepareTables(body);
    prepareLinks(body);
    ed.paper.textContent = "";
    if (result.remote_images > 0 && !tab.remoteAllowed) ed.paper.appendChild(remoteNotice(tab, result.remote_images));
    ed.paper.appendChild(body);
    Promise.all([renderMath(ed.paper), renderDiagrams(ed.paper)]).then(function () {
      ed.previewScroll.scrollTop = ratio * Math.max(0, ed.previewScroll.scrollHeight - ed.previewScroll.clientHeight);
    });
  }

  function schedulePreview(tab) {
    clearTimeout(tab.previewTimer);
    tab.previewTimer = setTimeout(function () { renderPreviewNow(tab); }, 180);
  }

  function renderPreviewNow(tab) {
    if (!tab || !tab.editor) return;
    clearTimeout(tab.previewTimer);
    var source = tab.source;
    var seq = ++tab.previewSeq;
    invoke("render_source", { path: tab.doc.path, source: source }).then(function (result) {
      if (tab.previewSeq !== seq || tab.source !== source) return;
      tab.doc.render = result;
      tab.readStale = true;
      renderPreviewContent(tab, result);
      if (tab === active) {
        renderToc();
        updateStatus();
      }
    }).catch(fail);
  }

  function buildEditView(tab) {
    var split = el("div", "edit-split");
    var sourcePane = el("div", "edit-source");
    var gutter = el("div", "edit-gutter");
    var lines = el("div", "edit-lines");
    gutter.appendChild(lines);
    var code = el("div", "edit-code");
    var highlight = el("pre", "edit-highlight");
    highlight.setAttribute("aria-hidden", "true");
    var input = document.createElement("textarea");
    input.className = "edit-input";
    input.spellcheck = false;
    input.setAttribute("wrap", "off");
    input.setAttribute("autocomplete", "off");
    input.setAttribute("autocapitalize", "off");
    input.setAttribute("aria-label", "Fuente Markdown");
    code.appendChild(highlight);
    code.appendChild(input);
    sourcePane.appendChild(gutter);
    sourcePane.appendChild(code);

    var resizer = el("div", "edit-resizer");
    resizer.tabIndex = 0;
    resizer.setAttribute("role", "separator");
    resizer.setAttribute("aria-orientation", "vertical");
    resizer.setAttribute("aria-label", "Ajustar columnas de edición");
    resizer.setAttribute("aria-valuemin", "25");
    resizer.setAttribute("aria-valuemax", "75");
    resizer.setAttribute("aria-valuenow", String(Math.round(extractSplitRatio() * 100)));
    resizer.addEventListener("pointerdown", function (event) {
      if (event.button !== 0) return;
      event.preventDefault();
      resizer.setPointerCapture(event.pointerId);
      resizer.classList.add("is-dragging");
      var box = split.getBoundingClientRect();
      var move = function (moveEvent) {
        setEditSplit((moveEvent.clientX - box.left) / box.width);
      };
      var end = function () {
        resizer.classList.remove("is-dragging");
        resizer.removeEventListener("pointermove", move);
        resizer.removeEventListener("pointerup", end);
        resizer.removeEventListener("pointercancel", end);
        savePrefs();
      };
      resizer.addEventListener("pointermove", move);
      resizer.addEventListener("pointerup", end);
      resizer.addEventListener("pointercancel", end);
    });
    resizer.addEventListener("dblclick", function () {
      setEditSplit(0.5);
      savePrefs();
    });
    resizer.addEventListener("keydown", function (event) {
      if (event.key === "ArrowLeft" || event.key === "ArrowRight") {
        event.preventDefault();
        setEditSplit(prefs.edit_split + (event.key === "ArrowRight" ? 0.03 : -0.03));
        savePrefs();
      } else if (event.key === "Home") {
        event.preventDefault();
        setEditSplit(0.5);
        savePrefs();
      }
    });

    var previewPane = el("div", "edit-preview-pane");
    var previewScroll = el("div", "edit-preview-scroll");
    var paper = el("article", "paper");
    paper.addEventListener("click", onDocClick);
    previewScroll.appendChild(paper);
    previewPane.appendChild(previewScroll);

    var conflict = el("div", "conflict-bar");
    conflict.hidden = true;
    conflict.appendChild(el("span", "conflict-text", "El archivo cambió en disco mientras lo editabas."));
    var reloadBtn = el("button", "conflict-reload", "Recargar del disco");
    var keepBtn = el("button", "conflict-keep", "Conservar mis cambios");
    conflict.appendChild(reloadBtn);
    conflict.appendChild(keepBtn);

    split.appendChild(sourcePane);
    split.appendChild(resizer);
    split.appendChild(previewPane);
    split.appendChild(conflict);
    split.hidden = true;
    canvas.insertBefore(split, $("toast"));
    tab.editView = split;
    tab.editor = { input: input, highlight: highlight, lines: lines, gutter: gutter, previewScroll: previewScroll, paper: paper, conflict: conflict };
    input.value = tab.source;

    input.addEventListener("input", function () {
      tab.source = input.value;
      updateEditorHighlight(tab);
      updateDirty(tab);
      updateCursorStatus(tab);
      schedulePreview(tab);
    });
    input.addEventListener("keydown", function (event) {
      if (event.key !== "Tab" || event.ctrlKey || event.altKey) return;
      event.preventDefault();
      var start = input.selectionStart;
      var end = input.selectionEnd;
      input.value = input.value.slice(0, start) + "  " + input.value.slice(end);
      input.selectionStart = input.selectionEnd = start + 2;
      tab.source = input.value;
      updateEditorHighlight(tab);
      updateDirty(tab);
      updateCursorStatus(tab);
      schedulePreview(tab);
    });
    input.addEventListener("keyup", function () { updateCursorStatus(tab); });
    input.addEventListener("click", function () { updateCursorStatus(tab); });
    input.addEventListener("select", function () { updateCursorStatus(tab); });
    input.addEventListener("scroll", function () { onEditorScroll(tab); });
    previewScroll.addEventListener("scroll", function () { onPreviewScroll(tab); });
    reloadBtn.addEventListener("click", function () { applyConflictReload(tab); });
    keepBtn.addEventListener("click", function () { keepConflictChanges(tab); });

    updateEditorHighlight(tab);
    renderPreviewContent(tab, tab.doc.render);
    renderPreviewNow(tab);
  }

  function handleExternalChange(tab, doc) {
    if (tab.saving) return;
    if (tab.source === tab.savedSource) {
      if (doc.source === tab.source) {
        tab.doc = doc;
        return;
      }
      tab.doc = doc;
      tab.source = doc.source;
      tab.savedSource = doc.source;
      tab.dirty = false;
      tab.conflictDoc = null;
      tab.readStale = true;
      tab.previewSeq++;
      clearTimeout(tab.previewTimer);
      if (tab.editor) {
        var input = tab.editor.input;
        var pos = input.selectionStart;
        var top = input.scrollTop;
        var left = input.scrollLeft;
        input.value = tab.source;
        input.selectionStart = input.selectionEnd = Math.min(pos, input.value.length);
        input.scrollTop = top;
        input.scrollLeft = left;
        updateEditorHighlight(tab);
        tab.editor.conflict.hidden = true;
      }
      renderPreviewContent(tab, doc.render);
      renderTabs();
      if (tab === active) {
        renderToc();
        updateStatus();
        updateCursorStatus(tab);
      }
      return;
    }
    if (doc.source === tab.savedSource) return;
    var first = !tab.conflictDoc;
    if (tab.mode !== "edit") setMode(tab, "edit");
    tab.conflictDoc = doc;
    if (tab.editor) tab.editor.conflict.hidden = false;
    if (first) toast("El archivo cambió en disco mientras lo editabas");
  }

  function applyConflictReload(tab) {
    var doc = tab.conflictDoc;
    if (!doc) return;
    tab.conflictDoc = null;
    tab.doc = doc;
    tab.source = doc.source;
    tab.savedSource = doc.source;
    tab.dirty = false;
    tab.readStale = true;
    tab.previewSeq++;
    clearTimeout(tab.previewTimer);
    if (tab.editor) {
      var input = tab.editor.input;
      input.value = tab.source;
      input.scrollTop = 0;
      input.scrollLeft = 0;
      updateEditorHighlight(tab);
      tab.editor.conflict.hidden = true;
    }
    renderPreviewContent(tab, doc.render);
    renderTabs();
    if (tab === active) {
      renderToc();
      updateStatus();
      updateCursorStatus(tab);
    }
  }

  function keepConflictChanges(tab) {
    tab.conflictDoc = null;
    if (tab.editor) tab.editor.conflict.hidden = true;
    toast("Se conservan tus cambios: al guardar se sobrescribe el archivo");
  }

  function saveTab(tab) {
    if (!tab) return Promise.resolve(false);
    if (tab.saving) return Promise.resolve(false);
    if (tab.source === tab.savedSource) return Promise.resolve(true);
    tab.saving = true;
    return invoke("save_document", { path: tab.doc.path, content: tab.source }).then(
      function (doc) {
        tab.saving = false;
        tab.doc = doc;
        tab.source = doc.source;
        tab.savedSource = doc.source;
        tab.dirty = false;
        tab.conflictDoc = null;
        tab.readStale = true;
        tab.remoteAllowed = !!doc.remote_allowed;
        if (tab.editor) {
          if (tab.editor.input.value !== tab.source) {
            tab.editor.input.value = tab.source;
            updateEditorHighlight(tab);
          }
          tab.editor.conflict.hidden = true;
        }
        renderTabs();
        if (tab === active) {
          updateStatus();
          updateCursorStatus(tab);
        }
        return true;
      },
      function (err) {
        tab.saving = false;
        fail(err);
        return false;
      }
    );
  }

  function saveActiveTab() {
    if (active) saveTab(active);
  }

  function extractSplitRatio() {
    var ratio = prefs.edit_split;
    return ratio >= 0.25 && ratio <= 0.75 ? ratio : 0.5;
  }

  function setMode(tab, mode) {
    if (!tab || tab.mode === mode) return;
    tab.mode = mode;
    if (mode === "edit" && search.open) closeSearch();
    if (mode === "read" && tab.readStale && tab.doc) {
      var oldScroll = tab.view ? tab.view.scrollTop : null;
      show(tab, tab.doc, null, oldScroll);
      tab.readStale = false;
    }
    if (mode === "edit" && !tab.editView) buildEditView(tab);
    if (tab === active) {
      if (tab.view) tab.view.hidden = mode === "edit";
      if (tab.editView) tab.editView.hidden = mode !== "edit";
      renderTabs();
      renderSidebar();
      updateStatus();
      if (mode === "edit") {
        updateCursorStatus(tab);
        if (tab.editor) tab.editor.input.focus();
      } else {
        updateProgress();
      }
    }
  }

  function toggleEditMode() {
    if (active) setMode(active, active.mode === "edit" ? "read" : "edit");
  }

  function askUnsavedClose(tabs, win) {
    pendingCloseTabs = tabs.slice();
    pendingWindow = win || null;
    $("confirm-text").textContent =
      tabs.length === 1
        ? "«" + tabs[0].doc.name + "» tiene cambios sin guardar."
        : "Hay cambios sin guardar en " + tabs.length + " documentos.";
    $("confirm-backdrop").hidden = false;
    $("confirm-save").focus();
  }

  function closeConfirm() {
    pendingCloseTabs = [];
    pendingWindow = null;
    $("confirm-backdrop").hidden = true;
  }

  function registerCloseGuard() {
    var api = window.__TAURI__ && window.__TAURI__.window;
    if (!api || !api.getCurrentWindow) return;
    var win = api.getCurrentWindow();
    win.onCloseRequested(function (event) {
      var dirty = tabs.filter(function (tab) { return tab.dirty; });
      if (!dirty.length) return;
      event.preventDefault();
      askUnsavedClose(dirty, win);
    }).catch(function () {});
  }

  /* ===== Pestanas e historial ============================================ */

  function load(path, record) {
    return invoke("open_document", { path: path, record: record !== false });
  }

  function findTab(path) {
    for (var i = 0; i < tabs.length; i++) {
      if (tabs[i].doc && tabs[i].doc.path === path) return tabs[i];
    }
    return null;
  }

  function openPath(path) {
    var existing = findTab(path);
    if (existing) {
      activate(existing);
      return Promise.resolve();
    }
    return openInNewTab(path);
  }

  function openInNewTab(path, fragment) {
    return load(path).then(function (doc) {
      var tab = {
        id: nextTabId++,
        entries: [{ path: doc.path, scroll: 0 }],
        index: 0,
        doc: null,
        view: null,
        mode: "read",
        source: "",
        savedSource: "",
        dirty: false,
        editView: null,
        editor: null,
        conflictDoc: null,
        previewSeq: 0,
        previewTimer: null,
        saving: false,
        readStale: false
      };
      tabs.push(tab);
      show(tab, doc, fragment, fragment ? 0 : null);
      activate(tab);
      tabsChanged();
    }, fail);
  }

  /* Abre otro documento en la misma pestana, sumandolo al historial. */
  function navigate(tab, path, fragment) {
    if (tab && tab.dirty) {
      toast("Hay cambios sin guardar: guarda o descarta antes de cambiar de documento");
      return Promise.resolve();
    }
    return load(path).then(function (doc) {
      tab.entries[tab.index].scroll = tab.view ? tab.view.scrollTop : 0;
      tab.entries = tab.entries.slice(0, tab.index + 1);
      tab.entries.push({ path: doc.path, scroll: 0 });
      tab.index++;
      show(tab, doc, fragment, fragment ? 0 : null);
      activate(tab);
      tabsChanged();
    }, fail);
  }

  function go(delta) {
    var tab = active;
    if (!tab) return;
    if (tab.dirty) {
      toast("Hay cambios sin guardar: guarda o descarta antes de cambiar de documento");
      return;
    }
    var index = tab.index + delta;
    if (index < 0 || index >= tab.entries.length) return;
    tab.entries[tab.index].scroll = tab.view.scrollTop;
    var entry = tab.entries[index];
    load(entry.path).then(function (doc) {
      tab.index = index;
      show(tab, doc, null, entry.scroll);
      activate(tab);
      tabsChanged();
    }, fail);
  }

  /* Pone un documento en la pestana, reemplazando lo que mostraba.
   * scroll: posicion en px; null retoma donde habia quedado la lectura. */
  function show(tab, doc, fragment, scroll) {
    var changedDoc = !tab.doc || tab.doc.path !== doc.path;
    if (changedDoc) {
      tab.remoteAllowed = !!doc.remote_allowed;
      tab.source = doc.source || "";
      tab.savedSource = tab.source;
      tab.dirty = false;
      tab.conflictDoc = null;
      tab.mode = "read";
      tab.readStale = false;
      clearTimeout(tab.previewTimer);
      tab.previewSeq++;
      if (tab.editView) {
        tab.editView.remove();
        tab.editView = null;
        tab.editor = null;
      }
    }
    tab.doc = doc;
    var view = buildView(tab);
    if (tab.view) tab.view.replaceWith(view);
    else canvas.insertBefore(view, $("toast"));
    tab.view = view;
    view.hidden = tab !== active || tab.mode === "edit";

    /* Formulas y diagramas cambian la altura al dibujarse: la posicion se
     * vuelve a aplicar cuando terminan, salvo que el usuario ya se haya movido. */
    var placed = null;
    var place = function () {
      if (tab.view !== view || (placed !== null && view.scrollTop !== placed)) return;
      view.style.scrollBehavior = "auto";
      if (fragment) scrollToAnchor(tab, fragment);
      else if (scroll == null) view.scrollTop = doc.progress * (view.scrollHeight - view.clientHeight);
      else view.scrollTop = scroll;
      view.style.scrollBehavior = "";
      placed = view.scrollTop;
      if (tab === active) updateProgress();
    };
    tab.mathReady = renderMath(view) || Promise.resolve();
    tab.diagramsReady = renderDiagrams(view) || Promise.resolve();
    tab.renderReady = Promise.all([tab.mathReady, tab.diagramsReady]);
    tab.renderReady.then(place);
    requestAnimationFrame(place);
  }

  /* El archivo cambio afuera: se vuelve a leer sin mover el scroll. */
  function reload(tab) {
    var scroll = tab.view.scrollTop;
    return load(tab.doc.path, false).then(
      function (doc) {
        tab.missing = false;
        if (tab.mode === "edit" || tab.dirty) {
          handleExternalChange(tab, doc);
          return;
        }
        tab.source = doc.source || "";
        tab.savedSource = tab.source;
        tab.dirty = false;
        tab.readStale = false;
        if (tab.editView) {
          tab.editView.remove();
          tab.editView = null;
          tab.editor = null;
        }
        show(tab, doc, null, scroll);
        if (tab === active) {
          if (search.open) syncSearchToActive();
          renderToc();
          updateStatus();
        }
      },
      function () {
        /* Un guardado que borra y vuelve a crear pasa por aca un instante;
         * solo se avisa una vez y la vista se queda como estaba. */
        if (!tab.missing) toast("El archivo se borró o se movió: " + tab.doc.name);
        tab.missing = true;
      }
    );
  }

  /* Pestanas abiertas cambiaron: se guarda la sesion y se vigilan sus archivos. */
  function tabsChanged() {
    var paths = tabs.map(function (t) { return t.doc.path; });
    invoke("save_session", { tabs: paths, active: Math.max(0, tabs.indexOf(active)) }).catch(function () {});
    invoke("watch_documents", { paths: paths })
      .then(function (ok) {
        liveReload = ok;
        updateStatus();
      })
      .catch(function () {});
  }

  function activate(tab) {
    var changed = active !== tab;
    active = tab;
    tabs.forEach(function (t) {
      if (t.view) t.view.hidden = t !== tab || t.mode === "edit";
      if (t.editView) t.editView.hidden = t !== tab || t.mode !== "edit";
    });
    renderTabs();
    renderSidebar();
    updateStatus();
    updateProgress();
    if (tab && tab.mode === "edit") updateCursorStatus(tab);
    if (search.open) syncSearchToActive();
    if (changed) tabsChanged();
  }

  function closeTab(tab) {
    if (tab.dirty) {
      askUnsavedClose([tab], null);
      return;
    }
    closeTabNow(tab);
  }

  function closeTabNow(tab) {
    var index = tabs.indexOf(tab);
    if (index < 0) return;
    clearTimeout(tab.previewTimer);
    tab.previewSeq++;
    if (tab.view) tab.view.remove();
    if (tab.editView) tab.editView.remove();
    tabs.splice(index, 1);
    if (active === tab) {
      active = tabs[Math.min(index, tabs.length - 1)] || null;
    }
    if (active) activate(active);
    else {
      if (search.open) closeSearch();
      renderTabs();
      renderSidebar();
      updateStatus();
      updateProgress();
      refreshRecents();
    }
    tabsChanged();
  }

  function cycleTab(delta) {
    if (tabs.length < 2) return;
    var index = (tabs.indexOf(active) + delta + tabs.length) % tabs.length;
    activate(tabs[index]);
  }

  function revealTabInList(node) {
    if (!node) return;
    var list = $("tab-list");
    var listRect = list.getBoundingClientRect();
    var nodeRect = node.getBoundingClientRect();
    var margin = 12;
    if (nodeRect.left < listRect.left) list.scrollLeft -= listRect.left - nodeRect.left + margin;
    else if (nodeRect.right > listRect.right) list.scrollLeft += nodeRect.right - listRect.right + margin;
  }

  function renderTabs() {
    var list = $("tab-list");
    var previousScroll = list.scrollLeft;
    list.textContent = "";
    if (!tabs.length) {
      list.appendChild(el("div", "tab tab-home is-active", "Inicio"));
    }
    tabs.forEach(function (tab) {
      var node = el("div", "tab" + (tab === active ? " is-active" : ""));
      node.title = tab.doc.path;
      node.tabIndex = 0;
      node.setAttribute("role", "tab");
      node.setAttribute("aria-selected", tab === active ? "true" : "false");
      node.setAttribute("aria-label", tab.doc.name);
      node.addEventListener("keydown", function (event) {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          activate(tab);
        }
      });
      node.appendChild(icon("file"));
      node.appendChild(el("span", "tab-name", tab.doc.name));
      if (tab.dirty) {
        var dot = el("span", "tab-dirty");
        dot.title = "Sin guardar";
        node.appendChild(dot);
      }
      var close = el("button", "tab-close");
      close.title = "Cerrar (Ctrl+W)";
      close.setAttribute("aria-label", "Cerrar " + tab.doc.name);
      close.appendChild(icon("x"));
      close.addEventListener("mousedown", function (event) {
        event.stopPropagation();
      });
      close.addEventListener("click", function (event) {
        event.stopPropagation();
        closeTab(tab);
      });
      node.appendChild(close);
      node.addEventListener("mousedown", function (event) {
        if (event.target.closest && event.target.closest(".tab-close")) return;
        if (event.button === 1) {
          event.preventDefault();
          closeTab(tab);
        } else if (event.button === 0) {
          activate(tab);
        }
      });
      list.appendChild(node);
      if (tab === active) revealTabInList(node);
    });
    if (!tabs.length) list.scrollLeft = 0;
    else if (!tabs.some(function (tab) { return tab === active; })) list.scrollLeft = previousScroll;

    var tab = active;
    $("btn-back").disabled = !tab || tab.index === 0;
    $("btn-forward").disabled = !tab || tab.index >= tab.entries.length - 1;
    var editing = !!(tab && tab.mode === "edit");
    $("mode-read").classList.toggle("is-on", !editing);
    $("mode-edit").classList.toggle("is-on", editing);
    $("mode-read").setAttribute("aria-pressed", String(!editing));
    $("mode-edit").setAttribute("aria-pressed", String(editing));
    $("mode-edit").disabled = !tab;
    app.classList.toggle("has-doc", !!tab);
    app.classList.toggle("is-editing", editing);
    $("home").hidden = !!tab;
    if (!tab) renderRecents();
    updatePdfButton();
    var title = tab ? (tab.doc.render.title || tab.doc.name) + " — mdreader" : "mdreader";
    invoke("set_title", { title: title }).catch(function () {});
  }

  /* ===== Panel: indice y carpeta ========================================= */

  function renderSidebar() {
    renderToc();
    renderFolder();
  }

  function renderToc() {
    var toc = $("toc");
    toc.textContent = "";
    var headings = active ? active.doc.render.headings : [];
    $("toc-count").textContent = headings.length ? String(headings.length) : "";
    if (!active) {
      toc.appendChild(el("p", "sidebar-empty", "Abre un documento para ver su índice."));
      return;
    }
    if (!headings.length) {
      toc.appendChild(el("p", "sidebar-empty", "Este documento no tiene encabezados."));
      return;
    }
    /* La sangria es relativa al nivel mas alto del documento: uno que empieza
     * en ## no queda corrido a la derecha. */
    var top = Math.min.apply(null, headings.map(function (h) { return h.level; }));
    headings.forEach(function (h) {
      var row = el("button", "row level-" + (h.level - top + 1));
      row.style.paddingLeft = 8 + (h.level - top) * 12 + "px";
      row.dataset.anchor = h.anchor;
      row.title = h.text;
      row.appendChild(el("span", "row-text", h.text));
      row.addEventListener("click", function () {
        scrollToAnchor(active, h.anchor);
      });
      toc.appendChild(row);
    });
  }

  function renderFolder() {
    var section = $("folder-section");
    if (!active) {
      section.hidden = true;
      return;
    }
    var dir = active.doc.dir;
    var parts = dir.split("/");
    $("folder-name").textContent = (parts[parts.length - 1] || "/") + "/";
    var cached = folderCache[dir];
    if (cached) drawFolder(cached);
    invoke("list_folder", { dir: dir }).then(function (entries) {
      folderCache[dir] = entries;
      if (active && active.doc.dir === dir) drawFolder(entries);
    }, function () {
      if (!cached) section.hidden = true;
    });
  }

  function drawFolder(entries) {
    var section = $("folder-section");
    var nav = $("folder");
    nav.textContent = "";
    /* Con un solo archivo (el que se esta leyendo) la seccion no aporta. */
    section.hidden = entries.length < 2 && !(entries[0] && entries[0].is_dir);
    var current = active.doc.path;
    entries.forEach(function (entry) {
      nav.appendChild(folderItem(entry, 0, current));
    });
  }

  function folderItem(entry, depth, current) {
    var item = el("div", "folder-item");
    var row = el("button", "row");
    row.style.paddingLeft = 8 + depth * 14 + "px";
    row.title = entry.path;
    if (entry.is_dir) {
      var open = openDirs[entry.path];
      if (open == null) open = current.indexOf(entry.path + "/") === 0;
      item.classList.toggle("is-open", open);
      row.appendChild(icon("chevron", "chevron"));
      row.appendChild(icon("folder"));
      row.appendChild(el("span", "row-text", entry.name));
      row.addEventListener("click", function () {
        openDirs[entry.path] = item.classList.toggle("is-open");
      });
      item.appendChild(row);
      var children = el("div", "children");
      entry.children.forEach(function (child) {
        children.appendChild(folderItem(child, depth + 1, current));
      });
      item.appendChild(children);
    } else {
      if (entry.path === current) row.classList.add("is-current");
      row.appendChild(icon("file"));
      row.appendChild(el("span", "row-text", entry.name));
      row.addEventListener("click", function () {
        if (entry.path !== current) openPath(entry.path);
      });
      item.appendChild(row);
    }
    return item;
  }

  /* ===== Progreso, seccion actual y barra de estado ====================== */

  function scrollRatio(tab) {
    var s = tab.view;
    var max = s.scrollHeight - s.clientHeight;
    return max > 0 ? Math.min(1, Math.max(0, s.scrollTop / max)) : 1;
  }

  var scrollQueued = false;

  var saveTimer = null;

  function onScroll() {
    if (active) {
      var tab = active;
      clearTimeout(saveTimer);
      saveTimer = setTimeout(function () {
        if (tab.view) invoke("save_progress", { path: tab.doc.path, progress: scrollRatio(tab) }).catch(function () {});
      }, 500);
    }
    if (scrollQueued) return;
    scrollQueued = true;
    requestAnimationFrame(function () {
      scrollQueued = false;
      updateProgress();
    });
  }

  function currentHeading(tab) {
    var headings = tab.doc.render.headings;
    var limit = tab.view.getBoundingClientRect().top + 90;
    var current = null;
    for (var i = 0; i < headings.length; i++) {
      var node = tab.view.querySelector('[id="' + CSS.escape(headings[i].anchor) + '"]');
      if (!node) continue;
      if (node.getBoundingClientRect().top <= limit) current = headings[i];
      else break;
    }
    /* Al final del documento la ultima seccion puede no llegar arriba. */
    if (scrollRatio(tab) >= 0.999 && headings.length) {
      var last = headings[headings.length - 1];
      var lastNode = tab.view.querySelector('[id="' + CSS.escape(last.anchor) + '"]');
      if (lastNode && lastNode.getBoundingClientRect().top < tab.view.getBoundingClientRect().bottom) current = last;
    }
    return current;
  }

  /* Desplaza solo el panel. scrollIntoView en WebKit tambien mueve el
   * documento aunque no sea ancestro de la fila, y lo manda al final. */
  function revealInSidebar(row) {
    var box = row.closest(".sidebar-scroll");
    var top = row.getBoundingClientRect().top - box.getBoundingClientRect().top;
    var margin = 40;
    if (top < margin) box.scrollTop += top - margin;
    else if (top + row.offsetHeight > box.clientHeight - margin) {
      box.scrollTop += top + row.offsetHeight - box.clientHeight + margin;
    }
  }

  function updateProgress() {
    var tab = active;
    if (!tab || !tab.view) {
      $("progress-line").style.width = "0";
      $("read-card").hidden = true;
      return;
    }
    if (tab.mode === "edit") return;
    var ratio = scrollRatio(tab);
    var pct = Math.round(ratio * 100);
    $("progress-line").style.width = pct + "%";
    $("read-card").hidden = false;
    $("read-fill").style.width = pct + "%";
    var left = Math.ceil(tab.doc.render.reading_minutes * (1 - ratio));
    $("read-text").textContent = pct + "% · " + (left > 0 ? "quedan " + left + " min" : "terminado");
    $("st-progress").textContent = pct + "%";

    var heading = currentHeading(tab);
    $("st-section").textContent = heading ? "§ " + heading.text : "";
    $("st-section").hidden = !heading;
    var rows = $("toc").querySelectorAll(".row");
    rows.forEach(function (row) {
      var on = !!heading && row.dataset.anchor === heading.anchor;
      if (on && !row.classList.contains("is-current")) revealInSidebar(row);
      row.classList.toggle("is-current", on);
    });
  }

  function updateStatus() {
    var tab = active;
    var editing = !!tab && tab.mode === "edit";
    $("st-edit").hidden = !editing;
    $("st-live").hidden = !tab || !liveReload || editing;
    $("st-cursor").hidden = !editing;
    $("st-save").hidden = !editing;
    if (!tab) {
      $("st-doc").textContent = "Sin documento abierto";
      $("st-doc").title = "";
      return;
    }
    var r = tab.doc.render;
    $("st-doc").textContent = tab.doc.path.replace(/^\/home\/[^/]+/, "~");
    $("st-doc").title = tab.doc.path;
    $("st-words").textContent = fmt(r.words) + (r.words === 1 ? " palabra" : " palabras");
    $("st-minutes").textContent = Math.max(1, r.reading_minutes) + " min de lectura";
    $("st-format").textContent = "Markdown · " + (tab.doc.utf8 ? "UTF-8" : "UTF-8 con errores");
    if (editing) $("st-save").textContent = tab.dirty ? "Sin guardar · Ctrl S" : "Guardado · Ctrl S";
  }

  /* ===== Abrir ============================================================ */

  function pickAndOpen() {
    var start = active ? active.doc.dir : null;
    invoke("pick_files", { startDir: start })
      .then(function (paths) {
        return paths.reduce(function (chain, path) {
          return chain.then(function () {
            return openPath(path);
          });
        }, Promise.resolve());
      })
      .catch(fail);
  }

  /* Abrir carpeta: se abre su primer documento (README primero) y el panel
   * muestra el resto, porque el lector no tiene un estado de "carpeta suelta". */
  function pickFolderAndOpen() {
    var start = active ? active.doc.dir : null;
    invoke("pick_folder", { startDir: start })
      .then(function (dir) {
        if (!dir) return;
        return invoke("list_folder", { dir: dir }).then(function (entries) {
          var path = firstMarkdown(entries);
          if (!path) {
            toast("No hay documentos Markdown en esa carpeta");
            return;
          }
          return openPath(path);
        });
      })
      .catch(fail);
  }

  function firstMarkdown(entries) {
    var dirs = [];
    for (var i = 0; i < entries.length; i++) {
      if (!entries[i].is_dir) return entries[i].path;
      dirs.push(entries[i]);
    }
    for (var j = 0; j < dirs.length; j++) {
      var found = firstMarkdown(dirs[j].children || []);
      if (found) return found;
    }
    return null;
  }

  /* ===== Exportar a PDF ================================================== */

  function updatePdfButton() {
    $("btn-pdf").disabled = !active || exporting || active.mode === "edit";
  }

  function pdfDefaultPath(mdPath) {
    return MARKDOWN_EXT.test(mdPath) ? mdPath.replace(MARKDOWN_EXT, ".pdf") : mdPath + ".pdf";
  }

  function afterLayout() {
    return new Promise(function (resolve) {
      requestAnimationFrame(function () {
        requestAnimationFrame(resolve);
      });
      /* Si la ventana esta oculta o el motor frena los frames, no se cuelga. */
      setTimeout(resolve, 120);
    });
  }

  /* Fuerza el tema claro mientras el tema activo sea oscuro, y espera a que
   * KaTeX y Mermaid esten dibujados en ese tema antes de imprimir. */
  function preparePrint(tab) {
    var forced = isDark();
    var ready;
    if (forced) {
      root.setAttribute("data-theme", "light");
      ready = Promise.all([tab.mathReady || Promise.resolve(), redrawDiagramsIn(tab)]);
    } else {
      ready = Promise.all([tab.mathReady || Promise.resolve(), tab.diagramsReady || Promise.resolve()]);
    }
    return ready.then(afterLayout).then(function () { return forced; });
  }

  function exportPdf() {
    if (!active || !active.view || active.mode === "edit" || exporting) return;
    exporting = true;
    updatePdfButton();
    var tab = active;
    var forced = false;
    invoke("pick_pdf_path", { defaultPath: pdfDefaultPath(tab.doc.path) })
      .then(function (path) {
        if (!path) return null;
        return preparePrint(tab).then(function (didForce) {
          forced = didForce;
          return invoke("export_pdf", { path: path }).then(function (info) {
            return { path: path, info: info };
          });
        }).then(
          function (result) {
            if (forced) applyTheme();
            return result;
          },
          function (err) {
            if (forced) applyTheme();
            throw err;
          }
        );
      })
      .then(function (result) {
        exporting = false;
        updatePdfButton();
        if (result) showPdfToast(result.path, result.info);
      })
      .catch(function (err) {
        exporting = false;
        updatePdfButton();
        fail(err);
      });
  }

  function showPdfToast(path, info) {
    currentPdfPath = path;
    var name = path.split("/").pop() || path;
    var pages = info.pages === 1 ? "1 página" : info.pages + " páginas";
    $("pdf-sub").textContent = name + " · " + pages + " · " + info.size;
    $("pdf-toast").hidden = false;
    clearTimeout(pdfToastTimer);
    pdfToastTimer = setTimeout(function () {
      $("pdf-toast").hidden = true;
    }, 8000);
  }

  function openExportedPdf() {
    if (!currentPdfPath) return;
    clearTimeout(pdfToastTimer);
    $("pdf-toast").hidden = true;
    invoke("open_path", { path: currentPdfPath }).catch(fail);
  }

  /* ===== Atajos ========================================================== */

  function onKey(event) {
    var key = event.key;
    var lower = key.toLowerCase();

    if (!$("confirm-backdrop").hidden) {
      if (key === "Escape") {
        closeConfirm();
        event.preventDefault();
      }
      return;
    }
    if (palette.open) {
      if (key === "Escape") {
        closePalette();
        event.preventDefault();
      } else if (event.ctrlKey && !event.altKey && lower === "k") {
        closePalette();
        event.preventDefault();
      } else if (key === "ArrowDown") {
        stepPalette(1);
        event.preventDefault();
      } else if (key === "ArrowUp") {
        stepPalette(-1);
        event.preventDefault();
      } else if (key === "Enter") {
        runSelectedPalette(event.ctrlKey || event.metaKey);
        event.preventDefault();
      } else if (key === "Tab") {
        event.preventDefault();
      }
      return;
    }
    if (key === "Escape" && search.open) {
      closeSearch();
      event.preventDefault();
      return;
    }
    if (event.altKey && !event.ctrlKey) {
      if (key === "ArrowLeft") runCommand("back");
      else if (key === "ArrowRight") runCommand("forward");
      else return;
      event.preventDefault();
      return;
    }
    if (!event.ctrlKey || event.altKey) return;

    if (key === "Tab") runCommand(event.shiftKey ? "prev-tab" : "next-tab");
    else if (key === "PageDown") runCommand("next-tab");
    else if (key === "PageUp") runCommand("prev-tab");
    else if (event.shiftKey && lower === "t") runCommand("theme");
    else if (event.shiftKey && lower === "w") runCommand("width");
    else if (event.shiftKey && lower === "o") runCommand("open-folder");
    else if (event.shiftKey) return;
    else if (lower === "k") openPalette();
    else if (lower === "b") runCommand("sidebar");
    else if (lower === "o") runCommand("open-file");
    else if (lower === "w") runCommand("close-tab");
    else if (lower === "f") runCommand("search-doc");
    else if (lower === "p") runCommand("export-pdf");
    else if (lower === "e") runCommand("toggle-mode");
    else if (lower === "s") runCommand("save-document");
    else if (key === "+" || key === "=") runCommand("zoom-in");
    else if (key === "-") runCommand("zoom-out");
    else if (key === "0") runCommand("zoom-reset");
    else return;
    event.preventDefault();
  }

  /* Ctrl + rueda hace zoom del documento, como en un navegador. */
  function onWheel(event) {
    if (!event.ctrlKey) return;
    event.preventDefault();
    setZoom(zoom() + (event.deltaY < 0 ? 0.1 : -0.1));
  }

  /* ===== Arranque ======================================================== */

  $("tab-list").addEventListener("wheel", function (event) {
    var list = $("tab-list");
    if (list.scrollWidth <= list.clientWidth || Math.abs(event.deltaY) < Math.abs(event.deltaX)) return;
    event.preventDefault();
    list.scrollLeft += event.deltaY;
  }, { passive: false });
  $("btn-theme").addEventListener("click", function () { runCommand("theme"); });
  $("btn-sidebar").addEventListener("click", function () { runCommand("sidebar"); });
  $("btn-width").addEventListener("click", function () { runCommand("width"); });
  $("btn-open").addEventListener("click", function () { runCommand("open-file"); });
  $("btn-pdf").addEventListener("click", function () { runCommand("export-pdf"); });
  $("pdf-open").addEventListener("click", openExportedPdf);
  $("mode-read").addEventListener("click", function () { if (active && active.mode === "edit") setMode(active, "read"); });
  $("mode-edit").addEventListener("click", function () { if (active) setMode(active, "edit"); });
  $("confirm-cancel").addEventListener("click", closeConfirm);
  $("confirm-discard").addEventListener("click", function () {
    var tabsToClose = pendingCloseTabs.slice();
    var win = pendingWindow;
    closeConfirm();
    if (win) win.destroy().catch(fail);
    else tabsToClose.forEach(closeTabNow);
  });
  $("confirm-save").addEventListener("click", function () {
    var tabsToSave = pendingCloseTabs.slice();
    var win = pendingWindow;
    closeConfirm();
    if (!tabsToSave.length) return;
    Promise.all(tabsToSave.map(function (tab) { return saveTab(tab); })).then(function (results) {
      if (!results.every(Boolean)) return;
      if (win) win.destroy().catch(fail);
      else tabsToSave.forEach(closeTabNow);
    });
  });
  $("home-open").addEventListener("click", function () { runCommand("open-file"); });
  $("home-folder").addEventListener("click", function () { runCommand("open-folder"); });
  $("home-search").addEventListener("click", function () { openPalette(); });
  $("btn-palette").addEventListener("click", function () { openPalette(); });
  $("btn-settings").addEventListener("click", function () { openPalette(">"); });
  $("clear-recents").addEventListener("click", clearRecents);
  $("palette-input").addEventListener("input", function () { refreshPalette(true); });
  $("palette-backdrop").addEventListener("mousedown", function (event) {
    if (event.target === $("palette-backdrop")) closePalette();
  });
  $("search-input").addEventListener("input", function () { runSearch(this.value); });
  $("search-input").addEventListener("keydown", function (event) {
    if (event.key === "Enter") {
      event.preventDefault();
      stepSearch(event.shiftKey ? -1 : 1);
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      closeSearch();
    }
  });
  $("search-case").addEventListener("click", toggleSearchCase);
  $("search-prev").addEventListener("click", function () { stepSearch(-1); });
  $("search-next").addEventListener("click", function () { stepSearch(1); });
  $("search-close").addEventListener("click", closeSearch);
  ["search-case", "search-prev", "search-next"].forEach(function (id) {
    $(id).addEventListener("mousedown", function (event) { event.preventDefault(); });
  });
  $("btn-back").addEventListener("click", function () { runCommand("back"); });
  $("btn-forward").addEventListener("click", function () { runCommand("forward"); });
  initSidebarResizer();
  systemDark.addEventListener("change", applyTheme);
  document.addEventListener("keydown", onKey);
  canvas.addEventListener("wheel", onWheel, { passive: false });
  /* El boton lateral del mouse navega como en un navegador. */
  document.addEventListener("mouseup", function (event) {
    if (event.button === 3) runCommand("back");
    else if (event.button === 4) runCommand("forward");
  });

  function openAll(paths) {
    return paths.reduce(function (chain, path) {
      return chain.then(function () {
        return openPath(path);
      });
    }, Promise.resolve());
  }

  listen("document-changed", function (event) {
    tabs.forEach(function (tab) {
      if (tab.doc && tab.doc.path === event.payload) reload(tab);
    });
  });
  listen("folder-changed", function (event) {
    delete folderCache[event.payload];
    if (active && active.doc.dir === event.payload) renderFolder();
  });
  window.addEventListener("focus", function () {
    if (active) renderFolder();
  });
  /* Otro `mdreader archivo.md` mientras esta ventana esta abierta. */
  listen("open-paths", function (event) {
    openAll(event.payload).catch(fail);
  });

  listen("tauri://drag-enter", function (event) {
    var paths = draggedMarkdown(event.payload && event.payload.paths);
    if (!paths.length) return;
    $("drop-text").textContent =
      paths.length === 1 ? "Suelta para abrir el documento" : "Suelta para abrir " + paths.length + " documentos";
    $("drop-overlay").hidden = false;
  });
  listen("tauri://drag-leave", function () {
    $("drop-overlay").hidden = true;
  });
  listen("tauri://drag-drop", function (event) {
    $("drop-overlay").hidden = true;
    var paths = draggedMarkdown(event.payload && event.payload.paths);
    if (!paths.length) {
      toast("Solo se abren documentos Markdown");
      return;
    }
    openAll(paths).catch(fail);
  });

  renderTabs();
  registerCloseGuard();
  invoke("highlight_css").then(function (css) {
    $("hl-css").textContent = css;
  });

  /* Con archivos por linea de comandos se abren esos; sin argumentos vuelve
   * la sesion anterior, con la pestana que estaba activa. */
  Promise.all([invoke("get_state"), invoke("initial_paths")])
    .then(function (results) {
      var state = results[0];
      var args = results[1];
      prefs = state.prefs;
      recents = state.recents || [];
      applyTheme();
      applyZoom();
      applyWidth();
      applySidebar();
      applySidebarWidth();
      applyEditSplit();
      applyContentWidth();
      renderRecents();
      var restoring = !args.length;
      var paths = restoring ? state.session.tabs : args;
      return openAll(paths).then(function () {
        var target = restoring ? findTab(paths[state.session.active]) : tabs[0];
        if (target || tabs.length) activate(target || tabs[0]);
      });
    })
    .catch(fail);
})();
