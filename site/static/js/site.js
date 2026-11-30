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
  var os = /Windows/i.test(ua) ? "win" : /Macintosh|Mac OS X/i.test(ua) ? "mac" : "";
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
    show(os || "mac");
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
