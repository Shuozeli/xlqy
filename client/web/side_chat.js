// External 「聊天 + 系统」 combined side panel (3.0.8 Option A — Desktop & Web).
// Mounts in the right black-bar space next to the 4:3 #game-frame whenever the
// viewport has >= 200px of spare horizontal room and the player is in-world.
// Automatically hides on 4:3 windows (e.g. 1024x768) and touch/phone viewports.
(function (root) {
  "use strict";

  var MIN_WIDTH = 200;
  var MAX_WIDTH = 520;
  var DEFAULT_WIDTH = 320;
  var MIN_SPLIT = 0.28;
  var MAX_SPLIT = 0.78;
  var DEFAULT_SPLIT = 0.62;
  var KEY_COLLAPSED = "xlqy.side_chat.collapsed";
  var KEY_WIDTH = "xlqy.side_chat.width";
  var KEY_SPLIT = "xlqy.side_chat.split";

  var TABS = [
    ["overview", "综合"],
    ["world", "世界"],
    ["map", "本图"],
    ["near", "附近"],
    ["team", "队伍"],
    ["guild", "帮派"],
    ["private", "私聊"],
  ];
  var CHANNELS = [
    ["world", "世界"],
    ["map", "本图"],
    ["near", "附近"],
    ["team", "队伍"],
    ["guild", "帮派"],
    ["private", "私聊"],
  ];

  function clamp(value, lo, hi) {
    if (!Number.isFinite(value)) return lo;
    return Math.min(Math.max(value, lo), hi);
  }

  /**
   * Pure layout calculation for the 4:3 game frame + optional right side panel.
   * Never shrinks or distorts the 4:3 game canvas.
   */
  function computeSideChatLayout(opts) {
    var vw = Math.max(0, Math.floor((opts && opts.viewportWidth) || 0));
    var vh = Math.max(0, Math.floor((opts && opts.viewportHeight) || 0));
    var inWorld = Boolean(opts && opts.inWorld);
    var isTouch = Boolean(opts && opts.isTouch);
    var collapsed = Boolean(opts && opts.collapsed);
    var preferred = Number(opts && opts.preferredWidth);
    if (!Number.isFinite(preferred)) preferred = DEFAULT_WIDTH;

    var gameWidth = Math.min(vw, Math.floor((vh * 4) / 3));
    var spareWidth = Math.max(0, vw - gameWidth);
    var available = inWorld && !isTouch && spareWidth >= MIN_WIDTH;
    if (!available) {
      return { available: false, open: false, panelWidth: 0, gameWidth: gameWidth, spareWidth: spareWidth };
    }
    if (collapsed) {
      return { available: true, open: false, panelWidth: 0, gameWidth: gameWidth, spareWidth: spareWidth };
    }
    var maxAllowed = Math.min(MAX_WIDTH, spareWidth);
    var panelWidth = Math.round(clamp(preferred, MIN_WIDTH, maxAllowed));
    return { available: true, open: true, panelWidth: panelWidth, gameWidth: gameWidth, spareWidth: spareWidth };
  }

  function clampSplitRatio(ratio) {
    return clamp(Number.isFinite(ratio) ? ratio : DEFAULT_SPLIT, MIN_SPLIT, MAX_SPLIT);
  }

  function readStorage(storage, key, fallback) {
    try {
      var val = storage && storage.getItem(key);
      return val == null ? fallback : val;
    } catch (_) {
      return fallback;
    }
  }

  function writeStorage(storage, key, value) {
    try {
      if (storage) storage.setItem(key, String(value));
    } catch (_) {
      // Private browsing / disabled storage: ignore cleanly.
    }
  }

  function safeLocalStorage() {
    try {
      return typeof window !== "undefined" ? window.localStorage : null;
    } catch (_) {
      return null;
    }
  }

  function shouldSubmitKeydown(ev) {
    if (!ev) return false;
    if (ev.isComposing || ev.keyCode === 229) return false;
    return ev.key === "Enter" && !ev.shiftKey;
  }

  function unescField(raw) {
    var out = "";
    for (var i = 0; i < raw.length; i++) {
      var ch = raw.charAt(i);
      if (ch === "\\" && i + 1 < raw.length) {
        var nx = raw.charAt(++i);
        if (nx === "t") out += "\t";
        else if (nx === "n") out += "\n";
        else if (nx === "r") out += "\r";
        else if (nx === "\\") out += "\\";
        else out += "\\" + nx;
      } else {
        out += ch;
      }
    }
    return out;
  }

  function parseWireSnapshot(raw) {
    var next = {
      in_world: false,
      tab: "overview",
      channel: "near",
      target: "",
      draft: "",
      draft_rev: 0,
      unread: 0,
      system_short: false,
      system_filters: [],
      chat_lines: [],
      system_lines: [],
    };
    var curLine = null;
    var lines = String(raw || "").split("\n");
    for (var i = 0; i < lines.length; i++) {
      if (!lines[i]) continue;
      var f = lines[i].split("\t");
      var tag = f[0];
      if (tag === "H") {
        next.in_world = f[1] === "1";
        if (f[2]) next.tab = unescField(f[2]);
        if (f[3]) next.channel = unescField(f[3]);
        next.target = unescField(f[4] || "");
        next.unread = Number(f[5] || 0);
        next.system_short = f[6] === "1";
      } else if (tag === "D") {
        next.draft_rev = Number(f[1] || 0);
        next.draft = unescField(f[2] || "");
      } else if (tag === "F") {
        next.system_filters.push({
          id: unescField(f[1] || ""),
          label: unescField(f[2] || ""),
          enabled: f[3] === "1",
        });
      } else if (tag === "C") {
        curLine = { serial: Number(f[1] || 0), channel: Number(f[2] || 0), parts: [] };
        next.chat_lines.push(curLine);
      } else if (tag === "S") {
        curLine = { serial: Number(f[1] || 0), kind: unescField(f[2] || ""), parts: [] };
        if (f[3]) {
          curLine.parts.push({ k: "text", t: unescField(f[3]) });
        }
        next.system_lines.push(curLine);
      } else if (tag === "P" && curLine) {
        var k = f[1];
        if (k === "text") curLine.parts.push({ k: "text", t: unescField(f[2] || "") });
        else if (k === "name") curLine.parts.push({ k: "name", n: unescField(f[2] || "") });
        else if (k === "shown") curLine.parts.push({ k: "shown", t: unescField(f[2] || ""), tip: unescField(f[3] || "") });
        else if (k === "mention") curLine.parts.push({ k: "mention", t: unescField(f[2] || "") });
        else if (k === "place") {
          curLine.parts.push({
            k: "place",
            t: unescField(f[2] || ""),
            map: unescField(f[3] || ""),
            x: Number(f[4] || 0),
            y: Number(f[5] || 0),
          });
        }
      }
    }
    return next;
  }

  function createController(storage) {
    var queue = [];
    var state = {
      in_world: false,
      tab: "overview",
      channel: "world",
      target: "",
      draft: "",
      draft_rev: 0,
      unread: 0,
      system_short: false,
      system_filters: [],
      chat_lines: [],
      system_lines: [],
    };
    var lastDraftRev = 0;
    var collapsed = readStorage(storage, KEY_COLLAPSED, "0") === "1";
    var preferredWidth = Number(readStorage(storage, KEY_WIDTH, String(DEFAULT_WIDTH))) || DEFAULT_WIDTH;
    var splitRatio = clampSplitRatio(Number(readStorage(storage, KEY_SPLIT, String(DEFAULT_SPLIT))));
    var lastLayout = computeSideChatLayout({ viewportWidth: 0, viewportHeight: 0 });

    return {
      enqueue: function (action) {
        if (action && typeof action.type === "string") {
          queue.push(action);
        }
      },
      drainActions: function () {
        if (queue.length === 0) return "";
        var batch = queue.splice(0, queue.length);
        var esc = function (v) {
          return String(v == null ? "" : v)
            .replace(/\\/g, "\\\\")
            .replace(/\t/g, "\\t")
            .replace(/\r/g, "")
            .replace(/\n/g, "\\n");
        };
        return batch
          .map(function (a) {
            switch (a.type) {
              case "set_tab": return "set_tab\t" + esc(a.tab);
              case "set_channel": return "set_channel\t" + esc(a.channel);
              case "set_target": return "set_target\t" + esc(a.target);
              case "set_draft": return "set_draft\t" + esc(a.text);
              case "submit": return "submit\t" + esc(a.text);
              case "focus": return "focus\t" + (a.focused ? "1" : "0");
              case "place": return "place\t" + esc(a.map) + "\t" + Number(a.x || 0) + "\t" + Number(a.y || 0);
              case "mention": return "mention\t" + esc(a.name);
              case "insert_my_place": return "insert_my_place";
              case "system_short": return "system_short";
              case "system_kind": return "system_kind\t" + esc(a.kind);
              case "system_clear": return "system_clear";
              default: return "";
            }
          })
          .filter(Boolean)
          .join("\n");
      },
      applySnapshot: function (wire) {
        try {
          var next = typeof wire === "string" ? parseWireSnapshot(wire) : wire;
          if (!next || typeof next !== "object") return false;
          state = Object.assign({}, state, next);
          if (!state.in_world) {
            lastDraftRev = 0;
          }
          return true;
        } catch (_) {
          return false;
        }
      },
      takeDraftSync: function () {
        var rev = Number(state.draft_rev || 0);
        if (rev === lastDraftRev) return null;
        lastDraftRev = rev;
        return { text: String(state.draft || ""), rev: rev };
      },
      getState: function () {
        return state;
      },
      setCollapsed: function (next) {
        collapsed = Boolean(next);
        writeStorage(storage, KEY_COLLAPSED, collapsed ? "1" : "0");
      },
      isCollapsed: function () {
        return collapsed;
      },
      setWidth: function (w) {
        preferredWidth = Math.round(clamp(Number(w) || DEFAULT_WIDTH, MIN_WIDTH, MAX_WIDTH));
        writeStorage(storage, KEY_WIDTH, preferredWidth);
      },
      getWidth: function () {
        return preferredWidth;
      },
      setSplit: function (ratio) {
        splitRatio = clampSplitRatio(ratio);
        writeStorage(storage, KEY_SPLIT, splitRatio.toFixed(3));
      },
      getSplit: function () {
        return splitRatio;
      },
      computeLayout: function (viewportWidth, viewportHeight, isTouch) {
        lastLayout = computeSideChatLayout({
          viewportWidth: viewportWidth,
          viewportHeight: viewportHeight,
          preferredWidth: preferredWidth,
          collapsed: collapsed,
          inWorld: state.in_world,
          isTouch: isTouch,
        });
        return lastLayout;
      },
      isOpen: function () {
        return Boolean(lastLayout && lastLayout.open);
      },
      panelWidth: function () {
        return lastLayout && lastLayout.open ? lastLayout.panelWidth : 0;
      },
    };
  }

  // Matches xlqy_core::chat_route::chat_channel (0..=5).
  function channelColor(ch) {
    switch (ch) {
      case 0: return "#f5d782"; // world (公)
      case 1: return "#d7a6ff"; // map (区)
      case 2: return "#e8e4d8"; // near (近)
      case 3: return "#79c8ff"; // team (队)
      case 4: return "#7de28d"; // guild (派)
      case 5: return "#f598d2"; // private (私)
      default: return "#e8cfa0";
    }
  }

  function mountDom() {
    if (typeof document === "undefined" || typeof window === "undefined") return;
    var panel = document.getElementById("xlqy-side-chat");
    var expandTab = document.getElementById("xlqy-side-chat-tab");
    if (!panel || !expandTab) return;

    var ctrl = createController(safeLocalStorage());
    var resizeGrip = panel.querySelector(".xlqy-sc-resize");
    var collapseBtn = panel.querySelector(".xlqy-sc-collapse");
    var tabsHost = panel.querySelector(".xlqy-sc-tabs");
    var chatList = panel.querySelector(".xlqy-sc-chat-list");
    var splitter = panel.querySelector(".xlqy-sc-split");
    var sysList = panel.querySelector(".xlqy-sc-sys-list");
    var sysShortBtn = panel.querySelector(".xlqy-sc-sys-short");
    var sysFilterBtn = panel.querySelector(".xlqy-sc-sys-filter-btn");
    var sysFilterMenu = panel.querySelector(".xlqy-sc-sys-menu");
    var sysClearBtn = panel.querySelector(".xlqy-sc-sys-clear");
    var channelSel = panel.querySelector(".xlqy-sc-channel");
    var targetInput = panel.querySelector(".xlqy-sc-target");
    var draftInput = panel.querySelector(".xlqy-sc-draft");
    var posBtn = panel.querySelector(".xlqy-sc-pos");
    var sendBtn = panel.querySelector(".xlqy-sc-send");
    var chatPane = panel.querySelector(".xlqy-sc-chat-pane");
    var sysPane = panel.querySelector(".xlqy-sc-sys-pane");

    var isTouchViewport = function () {
      return Boolean(window.matchMedia && window.matchMedia("(pointer: coarse)").matches && window.innerWidth < 1024);
    };

    function applyLayout() {
      var layout = ctrl.computeLayout(window.innerWidth, window.innerHeight, isTouchViewport());
      if (!layout.available) {
        panel.hidden = true;
        expandTab.hidden = true;
        panel.style.width = "";
        return;
      }
      if (!layout.open) {
        panel.hidden = true;
        expandTab.hidden = false;
        var unread = ctrl.getState().unread || 0;
        expandTab.textContent = unread > 0 ? "聊天(" + unread + ")" : "聊天";
        return;
      }
      panel.hidden = false;
      expandTab.hidden = true;
      panel.style.width = layout.panelWidth + "px";
      var ratio = ctrl.getSplit();
      if (chatPane && sysPane) {
        chatPane.style.flex = String(ratio) + " 1 0%";
        sysPane.style.flex = String(1 - ratio) + " 1 0%";
      }
    }

    function nearBottom(el) {
      return !el || el.scrollHeight - el.scrollTop - el.clientHeight < 28;
    }

    function appendParts(row, parts) {
      (parts || []).forEach(function (part) {
        if (part.k === "name") {
          var a = document.createElement("button");
          a.type = "button";
          a.className = "xlqy-sc-name";
          a.textContent = part.n;
          a.addEventListener("click", function () {
            if (draftInput) ctrl.enqueue({ type: "set_draft", text: draftInput.value });
            ctrl.enqueue({ type: "mention", name: part.n });
          });
          row.appendChild(a);
        } else if (part.k === "place") {
          var p = document.createElement("button");
          p.type = "button";
          p.className = "xlqy-sc-place";
          p.textContent = "[" + part.t + "]";
          p.title = "点击自动寻路至 " + part.t;
          p.addEventListener("click", function () {
            ctrl.enqueue({ type: "place", map: part.map, x: part.x, y: part.y });
          });
          row.appendChild(p);
        } else if (part.k === "shown") {
          var badge = document.createElement("span");
          badge.className = "xlqy-sc-item";
          badge.textContent = part.t;
          badge.title = part.tip || part.t;
          row.appendChild(badge);
        } else if (part.k === "mention") {
          var m = document.createElement("span");
          m.className = "xlqy-sc-mention";
          m.textContent = part.t;
          row.appendChild(m);
        } else {
          row.appendChild(document.createTextNode(part.t || ""));
        }
      });
    }

    function renderLines() {
      var st = ctrl.getState();
      if (tabsHost) {
        tabsHost.textContent = "";
        TABS.forEach(function (entry) {
          var btn = document.createElement("button");
          btn.type = "button";
          btn.className = "xlqy-sc-tab" + (st.tab === entry[0] ? " active" : "");
          btn.textContent = entry[1];
          btn.addEventListener("click", function () {
            ctrl.enqueue({ type: "set_tab", tab: entry[0] });
          });
          tabsHost.appendChild(btn);
        });
      }

      if (chatList) {
        var stickChat = nearBottom(chatList);
        chatList.textContent = "";
        (st.chat_lines || []).forEach(function (line) {
          var row = document.createElement("div");
          row.className = "xlqy-sc-line";
          row.style.color = channelColor(line.channel);
          appendParts(row, line.parts);
          chatList.appendChild(row);
        });
        if (stickChat) chatList.scrollTop = chatList.scrollHeight;
      }

      if (sysList) {
        var stickSys = nearBottom(sysList);
        sysList.textContent = "";
        (st.system_lines || []).forEach(function (line) {
          var row = document.createElement("div");
          row.className = "xlqy-sc-sys-line xlqy-sc-kind-" + (line.kind || "other");
          if (line.parts && line.parts.length > 0) {
            appendParts(row, line.parts);
          } else {
            row.textContent = line.text || "";
          }
          sysList.appendChild(row);
        });
        if (stickSys) sysList.scrollTop = sysList.scrollHeight;
      }

      if (sysShortBtn) {
        sysShortBtn.classList.toggle("active", Boolean(st.system_short));
      }
      if (sysFilterMenu) {
        sysFilterMenu.textContent = "";
        (st.system_filters || []).forEach(function (item) {
          var label = document.createElement("label");
          label.className = "xlqy-sc-filter-row";
          var box = document.createElement("input");
          box.type = "checkbox";
          box.checked = Boolean(item.enabled);
          box.addEventListener("change", function () {
            ctrl.enqueue({ type: "system_kind", kind: item.id });
          });
          label.appendChild(box);
          label.appendChild(document.createTextNode(" " + item.label));
          sysFilterMenu.appendChild(label);
        });
      }
      if (channelSel && channelSel.value !== st.channel) {
        channelSel.value = st.channel;
      }
      if (targetInput) {
        targetInput.hidden = st.channel !== "private";
        if (document.activeElement !== targetInput && targetInput.value !== (st.target || "")) {
          targetInput.value = st.target || "";
        }
      }
      var draftSync = ctrl.takeDraftSync();
      if (draftSync && draftInput) {
        draftInput.value = draftSync.text;
        if (ctrl.isOpen()) {
          draftInput.focus();
          try {
            var caret = draftInput.value.length;
            draftInput.setSelectionRange(caret, caret);
          } catch (_) {
            // ignore unsupported selection range
          }
        }
      }
    }

    if (channelSel) {
      channelSel.textContent = "";
      CHANNELS.forEach(function (entry) {
        var opt = document.createElement("option");
        opt.value = entry[0];
        opt.textContent = entry[1];
        channelSel.appendChild(opt);
      });
      channelSel.addEventListener("change", function () {
        ctrl.enqueue({ type: "set_channel", channel: channelSel.value });
        if (targetInput) targetInput.hidden = channelSel.value !== "private";
      });
    }

    if (collapseBtn) {
      collapseBtn.addEventListener("click", function () {
        ctrl.setCollapsed(true);
        applyLayout();
      });
    }
    expandTab.addEventListener("click", function () {
      ctrl.setCollapsed(false);
      applyLayout();
    });
    if (sysShortBtn) {
      sysShortBtn.addEventListener("click", function () {
        ctrl.enqueue({ type: "system_short" });
      });
    }
    if (sysFilterBtn && sysFilterMenu) {
      sysFilterBtn.addEventListener("click", function () {
        sysFilterMenu.hidden = !sysFilterMenu.hidden;
      });
    }
    if (sysClearBtn) {
      sysClearBtn.addEventListener("click", function () {
        ctrl.enqueue({ type: "system_clear" });
      });
    }
    if (posBtn) {
      posBtn.addEventListener("click", function () {
        if (draftInput) ctrl.enqueue({ type: "set_draft", text: draftInput.value });
        ctrl.enqueue({ type: "insert_my_place" });
      });
    }

    // Isolate wheel and keyboard events inside the side panel from the game canvas.
    ["wheel", "keydown", "keyup", "keypress"].forEach(function (evtName) {
      panel.addEventListener(evtName, function (ev) {
        ev.stopPropagation();
      });
    });
    ["keydown", "keyup", "keypress"].forEach(function (evtName) {
      expandTab.addEventListener(evtName, function (ev) {
        ev.stopPropagation();
      });
    });

    function submitDraft() {
      if (!draftInput) return;
      var text = draftInput.value;
      if (!text.trim()) return;
      ctrl.enqueue({ type: "submit", text: text });
      draftInput.value = "";
    }
    if (sendBtn) sendBtn.addEventListener("click", submitDraft);

    function wireFocusInput(el, isDraft) {
      if (!el) return;
      el.addEventListener("focus", function () {
        ctrl.enqueue({ type: "focus", focused: true });
      });
      el.addEventListener("blur", function () {
        ctrl.enqueue({ type: "focus", focused: false });
      });
      el.addEventListener("keydown", function (ev) {
        ev.stopPropagation();
        if (ev.isComposing || ev.keyCode === 229) {
          return;
        }
        if (ev.key === "Escape") {
          el.blur();
          var canvas = document.getElementById("game");
          if (canvas) canvas.focus();
        } else if (isDraft && shouldSubmitKeydown(ev)) {
          ev.preventDefault();
          submitDraft();
        }
      });
      if (!isDraft) {
        el.addEventListener("change", function () {
          ctrl.enqueue({ type: "set_target", target: el.value });
        });
      }
    }
    wireFocusInput(draftInput, true);
    wireFocusInput(targetInput, false);

    // Drag left edge to resize side panel width.
    if (resizeGrip) {
      resizeGrip.addEventListener("pointerdown", function (ev) {
        ev.preventDefault();
        var startX = ev.clientX;
        var startWidth = ctrl.panelWidth() || ctrl.getWidth();
        var onMove = function (mv) {
          ctrl.setWidth(startWidth + (startX - mv.clientX));
          applyLayout();
        };
        var cleanup = function () {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", cleanup);
          window.removeEventListener("pointercancel", cleanup);
          window.removeEventListener("blur", cleanup);
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", cleanup);
        window.addEventListener("pointercancel", cleanup);
        window.addEventListener("blur", cleanup);
      });
    }

    // Drag middle splitter to adjust Chat vs System pane height.
    if (splitter) {
      splitter.addEventListener("pointerdown", function (ev) {
        ev.preventDefault();
        var body = panel.querySelector(".xlqy-sc-body");
        if (!body) return;
        var rect = body.getBoundingClientRect();
        var onMove = function (mv) {
          if (rect.height <= 0) return;
          ctrl.setSplit((mv.clientY - rect.top) / rect.height);
          applyLayout();
        };
        var cleanup = function () {
          window.removeEventListener("pointermove", onMove);
          window.removeEventListener("pointerup", cleanup);
          window.removeEventListener("pointercancel", cleanup);
          window.removeEventListener("blur", cleanup);
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", cleanup);
        window.addEventListener("pointercancel", cleanup);
        window.addEventListener("blur", cleanup);
      });
    }

    function currentStatus() {
      var layout = ctrl.computeLayout(window.innerWidth, window.innerHeight, isTouchViewport());
      return {
        available: layout.available,
        open: layout.open,
        inWorld: Boolean(ctrl.getState().in_world),
        collapsed: ctrl.isCollapsed(),
        spareWidth: layout.spareWidth,
        panelWidth: layout.panelWidth,
        minWidth: MIN_WIDTH,
      };
    }

    window.addEventListener("resize", applyLayout);
    window.xlqySideChat = {
      pushState: function (wire) {
        if (ctrl.applySnapshot(wire)) {
          applyLayout();
          renderLines();
        }
      },
      drainActions: function () {
        return ctrl.drainActions();
      },
      isOpen: function () {
        return ctrl.isOpen();
      },
      panelWidth: function () {
        return ctrl.panelWidth();
      },
      status: currentStatus,
      setOpen: function (open) {
        ctrl.setCollapsed(!open);
        applyLayout();
        return currentStatus();
      },
      toggle: function () {
        var st = currentStatus();
        if (!st.available) return st;
        ctrl.setCollapsed(!ctrl.isCollapsed());
        applyLayout();
        return currentStatus();
      },
    };
    applyLayout();
  }

  var api = {
    MIN_WIDTH: MIN_WIDTH,
    MAX_WIDTH: MAX_WIDTH,
    DEFAULT_WIDTH: DEFAULT_WIDTH,
    channelColor: channelColor,
    computeSideChatLayout: computeSideChatLayout,
    clampSplitRatio: clampSplitRatio,
    createController: createController,
    parseWireSnapshot: parseWireSnapshot,
    shouldSubmitKeydown: shouldSubmitKeydown,
  };
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  } else if (root) {
    root.__xlqySideChatModule = api;
    if (typeof document !== "undefined") {
      if (document.readyState === "loading") {
        document.addEventListener("DOMContentLoaded", mountDom);
      } else {
        mountDom();
      }
    }
  }
})(typeof globalThis !== "undefined" ? globalThis : window);
