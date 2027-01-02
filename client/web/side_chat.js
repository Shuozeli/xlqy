// External 「聊天 + 系统」 combined side panel (3.0.8 Option A — Desktop & Web).
// Mounts in the right black-bar space next to the 4:3 #game-frame whenever the
// viewport has >= 200px of spare horizontal room and the player is in-world.
// Automatically hides on 4:3 windows (e.g. 1024x768) and touch/phone viewports.
(function (root) {
  "use strict";

  var MIN_WIDTH = 200; // Visibility threshold, independent of the dragged width.
  var MIN_PANEL_WIDTH = 168;
  var MAX_WIDTH = 520;
  var DEFAULT_WIDTH = 320;
  var MIN_SPLIT = 0.28;
  var MAX_SPLIT = 0.78;
  var DEFAULT_SPLIT = 0.62;
  var KEY_COLLAPSED = "xlqy.side_chat.collapsed";
  var KEY_WIDTH = "xlqy.side_chat.width";
  var KEY_SPLIT = "xlqy.side_chat.split";

  var TAB_IDS = ["overview", "world", "map", "near", "team", "guild", "private"];
  var CHANNEL_IDS = ["world", "map", "near", "team", "guild", "private"];
  var PRESET_IDS = ["all", "compact", "important"];

  var I18N = {
    zh: {
      panelAria: "聊天与系统栏",
      resizeTitle: "向左拖宽，向右拖窄，双击还原。宽度不超过游戏旁的空位，也可用方向键调整",
      splitTitle: "拖拽调节聊天与系统区比例",
      collapse: "收起",
      collapseTitle: "收起外置栏",
      expand: "聊天",
      expandTitle: "展开外置栏",
      systemTitle: "系统消息",
      systemShort: "精简",
      systemFilter: "过滤",
      systemClear: "清空",
      channelAria: "聊天频道",
      targetPlaceholder: "私聊对象",
      draftPlaceholder: "输入聊天内容（Enter发送，Esc返回游戏）",
      pos: "位置",
      posTitle: "插入当前位置",
      send: "发送",
      placeTitlePrefix: "点击自动寻路至 ",
      tabs: {
        overview: "综合",
        world: "世界",
        map: "本图",
        near: "附近",
        team: "队伍",
        guild: "帮派",
        private: "私聊",
      },
      channels: {
        world: "世界",
        map: "本图",
        near: "附近",
        team: "队伍",
        guild: "帮派",
        private: "私聊",
      },
      systemPresets: {
        all: "全部",
        compact: "精简",
        important: "仅重要",
      },
      systemKinds: {
        other: "其他",
        announcement: "公告",
        refusal: "操作提示",
        loot: "得到物品",
        gain: "经验和金钱",
        assistant: "仙侣助手",
        social: "好友和队伍",
        celebration: "他人喜报",
      },
    },
    en: {
      panelAria: "Chat & System",
      resizeTitle: "Drag left to widen or right to narrow within the available space. Double-click to reset or use the arrow keys.",
      splitTitle: "Drag to resize chat/system split",
      collapse: "Hide",
      collapseTitle: "Collapse side panel",
      expand: "Chat",
      expandTitle: "Expand side panel",
      systemTitle: "System",
      systemShort: "Brief",
      systemFilter: "Filter",
      systemClear: "Clear",
      channelAria: "Chat channel",
      targetPlaceholder: "Whisper target",
      draftPlaceholder: "Type message (Enter to send, Esc for game)",
      pos: "Pos",
      posTitle: "Insert current location",
      send: "Send",
      placeTitlePrefix: "Click to auto-walk to ",
      tabs: {
        overview: "All",
        world: "World",
        map: "Map",
        near: "Near",
        team: "Team",
        guild: "Guild",
        private: "Whisper",
      },
      channels: {
        world: "World",
        map: "Map",
        near: "Near",
        team: "Team",
        guild: "Guild",
        private: "Whisper",
      },
      systemPresets: {
        all: "All",
        compact: "Compact",
        important: "Important",
      },
      systemKinds: {
        other: "Other",
        announcement: "Notice",
        refusal: "Alert",
        loot: "Loot",
        gain: "EXP & Gold",
        assistant: "Assistant",
        social: "Social",
        celebration: "Broadcasts",
      },
    },
  };

  function normalizeLocale(raw) {
    var code = String(raw || "").trim().toLowerCase();
    return code === "en" || code.indexOf("en-") === 0 || code.indexOf("en_") === 0 ? "en" : "zh";
  }

  function uiStrings(locale) {
    return I18N[normalizeLocale(locale)] || I18N.zh;
  }

  function createLineTracker() {
    return { contextKey: null, serials: [] };
  }

  /**
   * Incrementally synchronizes a DOM message list by monotonically increasing
   * `line.serial`, preserving existing DOM nodes so incoming messages never
   * interrupt active mouse text selection/copy. Rebuilds only on context change
   * (tab, filter mask, cleared watermark, locale), empty list, or serial reset.
   */
  function syncLineList(container, lines, tracker, contextKey, buildRow) {
    if (!container) return { rebuilt: false, removed: 0, appended: 0 };
    var list = lines || [];
    var n = list.length;
    var nextSerials = new Array(n);
    var validIncremental = tracker.contextKey === contextKey && tracker.serials.length > 0 && n > 0;
    for (var i = 0; i < n; i++) {
      var s = Number(list[i] && list[i].serial);
      nextSerials[i] = s;
      if (!Number.isFinite(s) || s <= 0 || (i > 0 && s <= nextSerials[i - 1])) {
        validIncremental = false;
      }
    }

    if (validIncremental) {
      var prev = tracker.serials;
      var startIdx = prev.indexOf(nextSerials[0]);
      var overlap = startIdx >= 0 ? prev.length - startIdx : -1;
      if (startIdx >= 0 && overlap <= n) {
        var matches = true;
        for (var k = 0; k < overlap; k++) {
          if (prev[startIdx + k] !== nextSerials[k]) {
            matches = false;
            break;
          }
        }
        if (matches) {
          for (var r = 0; r < startIdx; r++) {
            if (container.firstChild) {
              container.removeChild(container.firstChild);
            }
          }
          for (var a = overlap; a < n; a++) {
            container.appendChild(buildRow(list[a]));
          }
          tracker.serials = nextSerials;
          return { rebuilt: false, removed: startIdx, appended: n - overlap };
        }
      }
    }

    container.textContent = "";
    for (var j = 0; j < n; j++) {
      container.appendChild(buildRow(list[j]));
    }
    tracker.contextKey = contextKey;
    tracker.serials = nextSerials;
    return { rebuilt: true, removed: 0, appended: n };
  }

  function applyLocaleLabels(els, locale, unread) {
    var s = uiStrings(locale);
    if (!els) return s;
    if (els.panel && typeof els.panel.setAttribute === "function") {
      els.panel.setAttribute("aria-label", s.panelAria);
    }
    if (els.resizeGrip) {
      els.resizeGrip.title = s.resizeTitle;
      els.resizeGrip.setAttribute("aria-label", s.resizeTitle);
    }
    if (els.collapseBtn) {
      els.collapseBtn.textContent = s.collapse;
      els.collapseBtn.title = s.collapseTitle;
    }
    if (els.splitter) els.splitter.title = s.splitTitle;
    if (els.sysTitle) els.sysTitle.textContent = s.systemTitle;
    if (els.sysShortBtn) els.sysShortBtn.textContent = s.systemShort;
    if (els.sysFilterBtn) els.sysFilterBtn.textContent = s.systemFilter;
    if (els.sysClearBtn) els.sysClearBtn.textContent = s.systemClear;
    if (els.channelSel) {
      if (typeof els.channelSel.setAttribute === "function") {
        els.channelSel.setAttribute("aria-label", s.channelAria);
      }
      var opts = els.channelSel.options || els.channelSel.children || [];
      for (var i = 0; i < opts.length; i++) {
        var opt = opts[i];
        if (opt && s.channels[opt.value]) {
          opt.textContent = s.channels[opt.value];
        }
      }
    }
    if (els.targetInput) els.targetInput.placeholder = s.targetPlaceholder;
    if (els.draftInput) els.draftInput.placeholder = s.draftPlaceholder;
    if (els.posBtn) {
      els.posBtn.textContent = s.pos;
      els.posBtn.title = s.posTitle;
    }
    if (els.sendBtn) els.sendBtn.textContent = s.send;
    if (els.expandTab) {
      var count = Number(unread || 0);
      els.expandTab.title = s.expandTitle;
      els.expandTab.textContent = count > 0 ? s.expand + "(" + count + ")" : s.expand;
    }
    return s;
  }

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
    var panelWidth = Math.round(clamp(preferred, MIN_PANEL_WIDTH, maxAllowed));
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
      locale: "zh",
      tab: "overview",
      channel: "near",
      target: "",
      draft: "",
      draft_rev: 0,
      unread: 0,
      system_short: false,
      system_preset: "all",
      system_cleared: 0,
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
        next.system_preset = f[7] ? unescField(f[7]) : next.system_short ? "compact" : "all";
      } else if (tag === "L") {
        next.locale = normalizeLocale(f[1]);
        next.system_cleared = Number(f[2] || 0);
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
      locale: "zh",
      tab: "overview",
      channel: "world",
      target: "",
      draft: "",
      draft_rev: 0,
      unread: 0,
      system_short: false,
      system_preset: "all",
      system_cleared: 0,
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
              case "system_preset": return "system_preset\t" + esc(a.preset);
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
        preferredWidth = Math.round(clamp(Number(w) || DEFAULT_WIDTH, MIN_PANEL_WIDTH, MAX_WIDTH));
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
      maxPanelWidth: function () {
        return lastLayout && lastLayout.open ? Math.min(MAX_WIDTH, lastLayout.spareWidth) : 0;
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

  // Matches xlqy_core::chat_window::kind_color_rgb.
  function systemKindColor(kind) {
    switch (kind) {
      case "announcement": return "#ffd875";
      case "other": return "#78e2f0";
      case "refusal": return "#ff9b82";
      case "loot": return "#86e29c";
      case "celebration": return "#e0b0e8";
      case "gain": return "#c2b89c";
      case "assistant": return "#92c8ff";
      case "social": return "#a8e0c6";
      default: return "#c2b89c";
    }
  }

  function bindResizeGrip(grip, host, ctrl, applyLayout) {
    function resize(w) {
      if (!ctrl.isOpen()) return;
      var max = ctrl.maxPanelWidth();
      var width = Math.round(clamp(w, MIN_PANEL_WIDTH, max));
      // An outward drag against the limit must not erase a wider saved preference.
      if (width !== ctrl.panelWidth()) {
        ctrl.setWidth(width);
        applyLayout();
      }
    }
    function reset() {
      ctrl.setWidth(DEFAULT_WIDTH);
      applyLayout();
    }
    grip.addEventListener("dblclick", reset);
    grip.addEventListener("keydown", function (ev) {
      if (ev.key === "ArrowLeft") resize(ctrl.panelWidth() + 16);
      else if (ev.key === "ArrowRight") resize(ctrl.panelWidth() - 16);
      else if (ev.key === "Home") resize(MIN_PANEL_WIDTH);
      else if (ev.key === "End") resize(MAX_WIDTH);
      else if (ev.key === "Enter") reset();
      else return;
      ev.preventDefault();
      ev.stopPropagation();
    });
    grip.addEventListener("pointerdown", function (ev) {
      if (ev.button !== 0 || ev.isPrimary === false) return;
      ev.preventDefault();
      var startX = ev.clientX;
      var startWidth = ctrl.panelWidth();
      grip.classList.add("dragging");
      function onMove(mv) {
        if (mv.pointerId !== ev.pointerId) return;
        // The game and panel are centered as a pair. Moving their shared edge
        // one CSS pixel changes the panel's width by two.
        resize(startWidth + 2 * (startX - mv.clientX));
      }
      function cleanup(end) {
        if (end.pointerId != null && end.pointerId !== ev.pointerId) return;
        grip.classList.remove("dragging");
        host.removeEventListener("pointermove", onMove);
        host.removeEventListener("pointerup", cleanup);
        host.removeEventListener("pointercancel", cleanup);
        host.removeEventListener("blur", cleanup);
      }
      host.addEventListener("pointermove", onMove);
      host.addEventListener("pointerup", cleanup);
      host.addEventListener("pointercancel", cleanup);
      host.addEventListener("blur", cleanup);
    });
  }

  // Remember the reader's intent before a reflow changes the distance to the
  // bottom. Hidden lists have zero geometry and must not reset this choice.
  function listFollower(el) {
    var following = true;
    var top = 0;
    if (el) el.addEventListener("scroll", function () {
      if (!el.clientHeight) return;
      top = el.scrollTop;
      following = el.scrollHeight - top - el.clientHeight < 28;
    });
    return function restore() {
      if (!el || !el.clientHeight) return;
      var max = Math.max(0, el.scrollHeight - el.clientHeight);
      var next = following ? max : Math.min(top, max);
      if (el.scrollTop !== next) el.scrollTop = next;
    };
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
    var sysTitle = panel.querySelector(".xlqy-sc-sys-bar > span");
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

    var uiEls = {
      panel: panel,
      resizeGrip: resizeGrip,
      collapseBtn: collapseBtn,
      splitter: splitter,
      sysTitle: sysTitle,
      sysShortBtn: sysShortBtn,
      sysFilterBtn: sysFilterBtn,
      sysClearBtn: sysClearBtn,
      channelSel: channelSel,
      targetInput: targetInput,
      draftInput: draftInput,
      posBtn: posBtn,
      sendBtn: sendBtn,
      expandTab: expandTab,
    };
    var chatTracker = createLineTracker();
    var sysTracker = createLineTracker();
    var lastLocaleKey = "";
    var lastTabsKey = "";
    var lastFiltersKey = "";

    var isTouchViewport = function () {
      return Boolean(window.matchMedia && window.matchMedia("(pointer: coarse)").matches && window.innerWidth < 1024);
    };

    var restoreChat = listFollower(chatList);
    var restoreSystem = listFollower(sysList);

    function applyLayout(refresh) {
      updatePanel();
      if (refresh === true) renderLines();
      restoreChat();
      restoreSystem();
    }

    function updatePanel() {
      var st = ctrl.getState();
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
        var s = uiStrings(st.locale);
        var unread = st.unread || 0;
        expandTab.title = s.expandTitle;
        expandTab.textContent = unread > 0 ? s.expand + "(" + unread + ")" : s.expand;
        return;
      }
      panel.hidden = false;
      expandTab.hidden = true;
      panel.style.width = layout.panelWidth + "px";
      if (resizeGrip) {
        resizeGrip.setAttribute("aria-valuemin", MIN_PANEL_WIDTH);
        resizeGrip.setAttribute("aria-valuemax", ctrl.maxPanelWidth());
        resizeGrip.setAttribute("aria-valuenow", layout.panelWidth);
      }
      var ratio = ctrl.getSplit();
      if (chatPane && sysPane) {
        chatPane.style.flex = String(ratio) + " 1 0%";
        sysPane.style.flex = String(1 - ratio) + " 1 0%";
      }
    }

    function appendParts(row, parts, strings) {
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
          p.title = strings.placeTitlePrefix + part.t;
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
      var locale = normalizeLocale(st.locale);
      var strings = uiStrings(locale);
      var localeKey = locale + "|" + (st.unread || 0);
      if (lastLocaleKey !== localeKey) {
        lastLocaleKey = localeKey;
        applyLocaleLabels(uiEls, locale, st.unread);
      }

      if (tabsHost) {
        var tabsKey = locale + "|" + st.tab;
        if (lastTabsKey !== tabsKey) {
          lastTabsKey = tabsKey;
          tabsHost.textContent = "";
          TAB_IDS.forEach(function (tabId) {
            var btn = document.createElement("button");
            btn.type = "button";
            btn.className = "xlqy-sc-tab" + (st.tab === tabId ? " active" : "");
            btn.textContent = strings.tabs[tabId] || tabId;
            btn.addEventListener("click", function () {
              ctrl.enqueue({ type: "set_tab", tab: tabId });
            });
            tabsHost.appendChild(btn);
          });
        }
      }

      if (chatList) {
        var chatCtx = (st.in_world ? "1" : "0") + "|" + st.tab + "|" + locale;
        syncLineList(chatList, st.chat_lines, chatTracker, chatCtx, function (line) {
          var row = document.createElement("div");
          row.className = "xlqy-sc-line";
          row.style.color = channelColor(line.channel);
          appendParts(row, line.parts, strings);
          return row;
        });
      }

      var filterMask = (st.system_filters || [])
        .map(function (item) {
          return item.id + ":" + (item.enabled ? "1" : "0");
        })
        .join(",");

      if (sysList) {
        var sysCtx =
          (st.in_world ? "1" : "0") +
          "|" +
          (st.system_short ? "1" : "0") +
          "|" +
          filterMask +
          "|" +
          Number(st.system_cleared || 0) +
          "|" +
          locale;
        syncLineList(sysList, st.system_lines, sysTracker, sysCtx, function (line) {
          var row = document.createElement("div");
          row.className = "xlqy-sc-sys-line xlqy-sc-kind-" + (line.kind || "other");
          if (line.parts && line.parts.length > 0) {
            appendParts(row, line.parts, strings);
          } else {
            row.textContent = line.text || "";
          }
          return row;
        });
      }

      if (sysShortBtn) {
        sysShortBtn.classList.toggle("active", Boolean(st.system_short));
      }
      if (sysFilterMenu) {
        var filtersKey = locale + "|" + (st.system_preset || "custom") + "|" + filterMask;
        if (lastFiltersKey !== filtersKey) {
          lastFiltersKey = filtersKey;
          sysFilterMenu.textContent = "";
          var presetRow = document.createElement("div");
          presetRow.className = "xlqy-sc-preset-row";
          PRESET_IDS.forEach(function (presetId) {
            var pbtn = document.createElement("button");
            pbtn.type = "button";
            pbtn.className = "xlqy-sc-btn" + (st.system_preset === presetId ? " active" : "");
            pbtn.textContent = strings.systemPresets[presetId] || presetId;
            pbtn.addEventListener("click", function () {
              ctrl.enqueue({ type: "system_preset", preset: presetId });
            });
            presetRow.appendChild(pbtn);
          });
          sysFilterMenu.appendChild(presetRow);
          (st.system_filters || []).forEach(function (item) {
            var label = document.createElement("label");
            label.className = "xlqy-sc-filter-row";
            label.style.color = systemKindColor(item.id);
            var box = document.createElement("input");
            box.type = "checkbox";
            box.checked = Boolean(item.enabled);
            box.addEventListener("change", function () {
              ctrl.enqueue({ type: "system_kind", kind: item.id });
            });
            label.appendChild(box);
            label.appendChild(
              document.createTextNode(" " + (strings.systemKinds[item.id] || item.label))
            );
            sysFilterMenu.appendChild(label);
          });
        }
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
      var initialStrings = uiStrings("zh");
      channelSel.textContent = "";
      CHANNEL_IDS.forEach(function (chId) {
        var opt = document.createElement("option");
        opt.value = chId;
        opt.textContent = initialStrings.channels[chId] || chId;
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

    if (resizeGrip) bindResizeGrip(resizeGrip, window, ctrl, applyLayout);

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
          applyLayout(true);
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
    MIN_PANEL_WIDTH: MIN_PANEL_WIDTH,
    listFollower: listFollower,
    bindResizeGrip: bindResizeGrip,
    MAX_WIDTH: MAX_WIDTH,
    DEFAULT_WIDTH: DEFAULT_WIDTH,
    I18N: I18N,
    normalizeLocale: normalizeLocale,
    uiStrings: uiStrings,
    applyLocaleLabels: applyLocaleLabels,
    createLineTracker: createLineTracker,
    syncLineList: syncLineList,
    channelColor: channelColor,
    systemKindColor: systemKindColor,
    PRESET_IDS: PRESET_IDS,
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
