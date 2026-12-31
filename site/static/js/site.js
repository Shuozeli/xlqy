// Progressive enhancement only; every page works without JavaScript.
(function () {
  "use strict";
  var doc = document;

  // Phone menu.
  var toggle = doc.querySelector(".nav-toggle");
  var nav = doc.getElementById("nav");
  if (toggle && nav) {
    toggle.addEventListener("click", function () {
      var open = nav.classList.toggle("open");
      toggle.setAttribute("aria-expanded", open ? "true" : "false");
    });
  }

  // Guess the visitor's platform: highlight the matching download button
  // and open the matching instructions tab.
  var ua = navigator.userAgent || "";
  var os = /Android/i.test(ua) ? "android" : /Windows/i.test(ua) ? "win" : /Macintosh|Mac OS X/i.test(ua) ? "mac" : "";
  if (os) {
    var btns = doc.querySelectorAll('.dl-btn[data-os="' + os + '"]');
    for (var i = 0; i < btns.length; i++) btns[i].classList.add("is-recommended");
  }

  // macOS / Windows instruction tabs.
  var tabs = doc.querySelectorAll(".os-tabs [data-tab]");
  function show(name) {
    for (var i = 0; i < tabs.length; i++) {
      var t = tabs[i];
      var on = t.getAttribute("data-tab") === name;
      t.setAttribute("aria-selected", on ? "true" : "false");
      var panel = doc.getElementById(t.getAttribute("aria-controls"));
      if (panel) panel.hidden = !on;
    }
  }
  if (tabs.length) {
    for (var j = 0; j < tabs.length; j++) {
      tabs[j].addEventListener("click", function (e) { show(e.currentTarget.getAttribute("data-tab")); });
    }
    show(os === "win" ? "win" : "mac");
  }

  // Static quest catalogue category filter + instant keyword search.
  var qGroups = doc.querySelectorAll("[data-qgroup]");
  var qTabs = doc.querySelectorAll(".q-tab[data-qcat]");
  var qSearch = doc.getElementById("quest-search");
  var qNote = doc.getElementById("quest-match-note");
  if (qGroups.length) {
    var activeCat = "all";
    var applyQuestFilter = function () {
      var kw = qSearch ? qSearch.value.trim().toLowerCase() : "";
      var matched = 0;
      for (var g = 0; g < qGroups.length; g++) {
        var grp = qGroups[g];
        var gKey = grp.getAttribute("data-qgroup");
        var catOk = activeCat === "all" || activeCat === gKey;
        if (!catOk) {
          grp.hidden = true;
          continue;
        }
        var rows = grp.querySelectorAll("tr[data-qitem]");
        var grpHits = 0;
        for (var r = 0; r < rows.length; r++) {
          var hay = rows[r].getAttribute("data-qitem") || "";
          var hit = !kw || hay.indexOf(kw) !== -1;
          rows[r].hidden = !hit;
          if (hit) grpHits++;
        }
        grp.hidden = kw ? grpHits === 0 : false;
        if (kw && grpHits > 0) grp.open = true;
        if (activeCat !== "all" && catOk) grp.open = true;
        matched += grpHits;
      }
      if (qNote) {
        qNote.textContent = kw
          ? "匹配到 " + matched + " 个包含「" + qSearch.value.trim() + "」的任务。"
          : "当前显示 " + matched + " 个任务；可点选上方分类或输入关键词速查。";
      }
    };
    for (var t = 0; t < qTabs.length; t++) {
      qTabs[t].addEventListener("click", function (e) {
        activeCat = e.currentTarget.getAttribute("data-qcat") || "all";
        for (var x = 0; x < qTabs.length; x++) {
          qTabs[x].classList.toggle("is-active", qTabs[x] === e.currentTarget);
        }
        applyQuestFilter();
      });
    }
    if (qSearch) qSearch.addEventListener("input", applyQuestFilter);
  }

  // Activities: mark what is going on now (the server keeps Beijing time).
  var events = doc.querySelectorAll("[data-from]");
  if (events.length) {
    var mark = function () {
      var now = new Date(Date.now() + 8 * 3600 * 1000);
      var minute = now.getUTCHours() * 60 + now.getUTCMinutes();
      for (var n = 0; n < events.length; n++) {
        var day = events[n].getAttribute("data-day");
        var on = !day || Number(day) === now.getUTCDay();
        events[n].classList.toggle("is-on", on &&
          minute >= Number(events[n].getAttribute("data-from")) &&
          minute < Number(events[n].getAttribute("data-to")));
      }
    };
    mark();
    setInterval(mark, 30000);
  }

  // Gallery lightbox (falls back to opening the image when <dialog> is unsupported).
  var box = doc.getElementById("lightbox");
  if (box && typeof box.showModal === "function") {
    var img = box.querySelector("img");
    var cap = box.querySelector(".lb-cap");
    var shots = doc.querySelectorAll(".shot");
    for (var k = 0; k < shots.length; k++) {
      shots[k].addEventListener("click", function (e) {
        e.preventDefault();
        var a = e.currentTarget;
        img.src = a.getAttribute("data-full");
        img.alt = a.getAttribute("data-cap");
        cap.textContent = a.getAttribute("data-cap");
        box.showModal();
      });
    }
    box.addEventListener("click", function (e) { if (e.target === box) box.close(); });
  }
})();
