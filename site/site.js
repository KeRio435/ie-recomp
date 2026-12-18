/* IE Recomp static site — lightweight progressive enhancement (zero dependencies). */
(function () {
  "use strict";

  // 1. Mobile navigation drawer
  var toggle = document.getElementById("nav-toggle");
  var drawer = document.getElementById("mobile-drawer");
  if (toggle && drawer) {
    var setDrawer = function (open) {
      drawer.classList.toggle("is-open", open);
      drawer.hidden = !open;
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
    };
    toggle.addEventListener("click", function () {
      setDrawer(!drawer.classList.contains("is-open"));
    });
    document.addEventListener("keydown", function (ev) {
      if (ev.key === "Escape" && drawer.classList.contains("is-open")) {
        setDrawer(false);
        toggle.focus();
      }
    });
    window.addEventListener("resize", function () {
      if (window.innerWidth > 900 && drawer.classList.contains("is-open")) {
        setDrawer(false);
      }
    });
  }

  // 2. Close language <details> dropdown on outside click or Escape
  var langMenus = document.querySelectorAll("details.lang-menu");
  document.addEventListener("click", function (ev) {
    langMenus.forEach(function (m) {
      if (m.open && !m.contains(ev.target)) m.open = false;
    });
  });
  document.addEventListener("keydown", function (ev) {
    if (ev.key === "Escape") {
      langMenus.forEach(function (m) {
        if (m.open) m.open = false;
      });
    }
  });

  // 3. Interactive Before / After comparison slider & 3-scene tab switcher
  var stage = document.getElementById("compare-stage");
  var range = document.getElementById("compare-range");
  if (stage && range) {
    var syncRange = function () {
      var val = range.value;
      stage.style.setProperty("--pos", val + "%");
      range.setAttribute("aria-valuenow", val);
      range.setAttribute("aria-valuetext", val + "%");
    };
    range.addEventListener("input", syncRange);
    range.addEventListener("change", syncRange);
    range.addEventListener("keydown", function (ev) {
      var step = ev.shiftKey ? 1 : 5;
      var cur = Number(range.value);
      var min = Number(range.min || 5);
      var max = Number(range.max || 95);
      if (ev.key === "ArrowLeft" || ev.key === "ArrowDown") {
        ev.preventDefault();
        range.value = String(Math.max(min, cur - step));
        syncRange();
      } else if (ev.key === "ArrowRight" || ev.key === "ArrowUp") {
        ev.preventDefault();
        range.value = String(Math.min(max, cur + step));
        syncRange();
      } else if (ev.key === "Home") {
        ev.preventDefault();
        range.value = String(min);
        syncRange();
      } else if (ev.key === "End") {
        ev.preventDefault();
        range.value = String(max);
        syncRange();
      }
    });
    syncRange();

    var tabs = Array.prototype.slice.call(document.querySelectorAll("[data-compare-tab]"));
    var panels = document.querySelectorAll("[data-compare-mode]");
    var activateTab = function (btn, focusTab) {
      var mode = btn.getAttribute("data-compare-tab");
      tabs.forEach(function (t) {
        var active = t === btn;
        t.setAttribute("aria-selected", active ? "true" : "false");
        t.setAttribute("tabindex", active ? "0" : "-1");
      });
      if (btn.id) {
        stage.setAttribute("aria-labelledby", btn.id);
      }
      panels.forEach(function (p) {
        p.classList.toggle("is-hidden", p.getAttribute("data-compare-mode") !== mode);
      });
      if (focusTab) {
        btn.focus();
      }
    };

    tabs.forEach(function (btn, idx) {
      btn.addEventListener("click", function () {
        activateTab(btn, false);
      });
      btn.addEventListener("keydown", function (ev) {
        if (!tabs.length) return;
        var nextIdx = -1;
        if (ev.key === "ArrowRight") nextIdx = (idx + 1) % tabs.length;
        else if (ev.key === "ArrowLeft") nextIdx = (idx - 1 + tabs.length) % tabs.length;
        else if (ev.key === "Home") nextIdx = 0;
        else if (ev.key === "End") nextIdx = tabs.length - 1;
        if (nextIdx !== -1) {
          ev.preventDefault();
          activateTab(tabs[nextIdx], true);
        }
      });
    });
  }

  // 4. Games page interactive filter pills
  var filterButtons = document.querySelectorAll("[data-game-filter]");
  var gameCards = document.querySelectorAll("[data-game-card]");
  if (filterButtons.length && gameCards.length) {
    filterButtons.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var f = btn.getAttribute("data-game-filter");
        filterButtons.forEach(function (b) {
          b.setAttribute("aria-pressed", b === btn ? "true" : "false");
        });
        gameCards.forEach(function (card) {
          var platform = card.getAttribute("data-platform") || "";
          var status = card.getAttribute("data-status") || "";
          var show =
            f === "all" ||
            f === platform ||
            f === status;
          card.classList.toggle("is-hidden", !show);
        });
      });
    });
  }

  // 5. FAQ live filter & auto-open targeted <details id="...">
  var faqFilter = document.getElementById("faq-filter");
  if (faqFilter) {
    var items = document.querySelectorAll(".acc-item[data-faq-item]");
    var groups = document.querySelectorAll(".faq-group");
    faqFilter.addEventListener("input", function () {
      var q = faqFilter.value.trim().toLowerCase();
      items.forEach(function (item) {
        var match = !q || item.textContent.toLowerCase().indexOf(q) !== -1;
        item.classList.toggle("is-hidden", !match);
      });
      groups.forEach(function (g) {
        var visible = g.querySelector(".acc-item:not(.is-hidden)");
        g.classList.toggle("is-hidden", !visible);
      });
    });
  }

  var openHashTarget = function () {
    if (!window.location.hash) return;
    var id = window.location.hash.slice(1);
    var target = document.getElementById(id);
    if (target && target.tagName === "DETAILS") {
      target.open = true;
    }
  };
  openHashTarget();
  window.addEventListener("hashchange", openHashTarget);

  // 6. Copy-to-clipboard buttons for terminal snippets
  document.querySelectorAll("[data-copy]").forEach(function (btn) {
    btn.addEventListener("click", function () {
      var text = btn.getAttribute("data-copy") || "";
      var done = btn.getAttribute("data-copied") || "OK";
      var orig = btn.getAttribute("data-label") || btn.textContent;
      if (navigator.clipboard && navigator.clipboard.writeText) {
        navigator.clipboard.writeText(text).then(function () {
          btn.textContent = done;
          setTimeout(function () {
            btn.textContent = orig;
          }, 1600);
        });
      }
    });
  });
})();
