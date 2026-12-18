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

  // 3. Interactive Before / After comparison slider & mode switcher
  var stage = document.getElementById("compare-stage");
  var range = document.getElementById("compare-range");
  if (stage && range) {
    var syncRange = function () {
      stage.style.setProperty("--pos", range.value + "%");
    };
    range.addEventListener("input", syncRange);
    syncRange();

    var tabs = document.querySelectorAll("[data-compare-tab]");
    var panels = document.querySelectorAll("[data-compare-mode]");
    tabs.forEach(function (btn) {
      btn.addEventListener("click", function () {
        var mode = btn.getAttribute("data-compare-tab");
        tabs.forEach(function (t) {
          t.setAttribute("aria-selected", t === btn ? "true" : "false");
        });
        panels.forEach(function (p) {
          p.classList.toggle("is-hidden", p.getAttribute("data-compare-mode") !== mode);
        });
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
