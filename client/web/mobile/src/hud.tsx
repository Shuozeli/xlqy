import { useEffect, useRef, useState } from "preact/hooks";
import { act, MobileSnapshot, useAssetUrl } from "./bridge";

export type ActiveSheet =
  | null
  | "bag"
  | "character"
  | "skills"
  | "tasks"
  | "craft"
  | "map"
  | "social"
  | "guild"
  | "activity"
  | "mail"
  | "assistant"
  | "ranking"
  | "log"
  | "vending"
  | "settings"
  | "shop"
  | "storage"
  | "chat";

export function AssetImg({
  assetRef,
  fallback,
  className,
}: {
  assetRef?: string | null;
  fallback: string;
  className?: string;
}) {
  const url = useAssetUrl(assetRef);
  if (url) {
    return <img className={className} src={url} alt={fallback} />;
  }
  return (
    <span
      style={{
        fontSize: 11,
        fontWeight: 700,
        color: "var(--xm-gold)",
        textAlign: "center",
        lineHeight: 1.1,
      }}
    >
      {fallback.slice(0, 2)}
    </span>
  );
}

function MinimapWidget({
  minimap,
  onOpenMap,
}: {
  minimap: NonNullable<MobileSnapshot["minimap"]>;
  onOpenMap: () => void;
}) {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const imgUrl = useAssetUrl(minimap.imgUri);
  const imgObjRef = useRef<HTMLImageElement | null>(null);

  useEffect(() => {
    if (!imgUrl) {
      imgObjRef.current = null;
      return;
    }
    const img = new Image();
    img.src = imgUrl;
    img.onload = () => {
      imgObjRef.current = img;
    };
  }, [imgUrl]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const W = 132;
    const H = 132;
    ctx.clearRect(0, 0, W, H);
    ctx.fillStyle = "#0b1117";
    ctx.fillRect(0, 0, W, H);

    const ww = Math.max(1, minimap.worldW);
    const wh = Math.max(1, minimap.worldH);
    const viewWorld = 960;
    const half = viewWorld / 2;
    const minX = Math.max(0, Math.min(ww - viewWorld, minimap.heroX - half));
    const minY = Math.max(0, Math.min(wh - viewWorld, minimap.heroY - half));
    const spanX = Math.min(ww, viewWorld);
    const spanY = Math.min(wh, viewWorld);

    const img = imgObjRef.current;
    if (img && img.naturalWidth > 0 && img.naturalHeight > 0) {
      const sx = (minX / ww) * img.naturalWidth;
      const sy = (minY / wh) * img.naturalHeight;
      const sw = (spanX / ww) * img.naturalWidth;
      const sh = (spanY / wh) * img.naturalHeight;
      ctx.drawImage(img, sx, sy, sw, sh, 0, 0, W, H);
    }

    const toPx = (wx: number, wy: number): [number, number] => [
      ((wx - minX) / spanX) * W,
      ((wy - minY) / spanY) * H,
    ];

    if (minimap.dest) {
      const [hx, hy] = toPx(minimap.heroX, minimap.heroY);
      const [dx, dy] = toPx(minimap.dest[0], minimap.dest[1]);
      ctx.strokeStyle = "rgba(236, 198, 116, 0.9)";
      ctx.lineWidth = 2;
      ctx.setLineDash([4, 3]);
      ctx.beginPath();
      ctx.moveTo(hx, hy);
      ctx.lineTo(dx, dy);
      ctx.stroke();
      ctx.setLineDash([]);
    }

    for (const p of minimap.portals) {
      const [px, py] = toPx(p.x, p.y);
      ctx.strokeStyle = "#4be3f5";
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.arc(px, py, 4, 0, Math.PI * 2);
      ctx.stroke();
    }

    for (const d of minimap.dots) {
      const [dx, dy] = toPx(d.x, d.y);
      if (dx < -2 || dy < -2 || dx > W + 2 || dy > H + 2) continue;
      ctx.fillStyle =
        d.kind === "npc"
          ? "#3ef07c"
          : d.kind === "boss"
            ? "#ff5cf4"
            : d.kind === "monster"
              ? "#ff4d42"
              : d.kind === "passive"
                ? "#5ca8ff"
                : "#ffe45e";
      ctx.beginPath();
      ctx.arc(dx, dy, d.kind === "boss" ? 3.5 : 2.5, 0, Math.PI * 2);
      ctx.fill();
    }

    const [hx, hy] = toPx(minimap.heroX, minimap.heroY);
    ctx.fillStyle = "#ffffff";
    ctx.strokeStyle = "#ecc674";
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(hx, hy, 4, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
  }, [minimap, imgUrl]);

  return (
    <div
      className="xm-minimap-box xm-hit"
      data-hit="1"
      data-hud-id="hud.minimap"
      onClick={onOpenMap}
      title="打开大地图与寻路"
    >
      <canvas ref={canvasRef} width={132} height={132} />
    </div>
  );
}

function VirtualJoystick() {
  const zoneRef = useRef<HTMLDivElement | null>(null);
  const knobRef = useRef<HTMLDivElement | null>(null);
  const pointerIdRef = useRef<number | null>(null);
  const geomRef = useRef<{ cx: number; cy: number; halfW: number; halfH: number } | null>(null);
  const lastSentRef = useRef<{ nx: number; ny: number }>({ nx: 0, ny: 0 });
  const maxTravel = 36;

  const setKnobOffset = (x: number, y: number) => {
    const knobEl = knobRef.current;
    if (knobEl) {
      knobEl.style.transform = `translate3d(${x.toFixed(1)}px, ${y.toFixed(1)}px, 0)`;
    }
  };

  const updateFromEvent = (clientX: number, clientY: number, forceSend = false) => {
    let geom = geomRef.current;
    if (!geom) {
      const el = zoneRef.current;
      if (!el) return;
      const r = el.getBoundingClientRect();
      geom = {
        cx: r.left + r.width / 2,
        cy: r.top + r.height / 2,
        halfW: Math.max(1, r.width * 0.5),
        halfH: Math.max(1, r.height * 0.5),
      };
      geomRef.current = geom;
    }
    const dx = clientX - geom.cx;
    const dy = clientY - geom.cy;
    const len = Math.hypot(dx, dy);
    const clamped = len > maxTravel && len > 0 ? maxTravel / len : 1;
    setKnobOffset(dx * clamped, dy * clamped);
    const nx = Math.round((dx / geom.halfW) * 1000);
    const ny = Math.round((dy / geom.halfH) * 1000);
    const prev = lastSentRef.current;
    if (forceSend || Math.abs(nx - prev.nx) >= 24 || Math.abs(ny - prev.ny) >= 24) {
      lastSentRef.current = { nx, ny };
      act("stick", "", nx, ny);
    }
  };

  const resetStick = () => {
    pointerIdRef.current = null;
    geomRef.current = null;
    lastSentRef.current = { nx: 0, ny: 0 };
    setKnobOffset(0, 0);
    act("stick_stop");
  };

  return (
    <div
      ref={zoneRef}
      className="xm-joystick-zone xm-hit"
      data-hit="1"
      data-hud-id="hud.joystick"
      onPointerDown={(e) => {
        e.stopPropagation();
        pointerIdRef.current = e.pointerId;
        const el = e.currentTarget as HTMLElement;
        el.setPointerCapture(e.pointerId);
        const r = el.getBoundingClientRect();
        geomRef.current = {
          cx: r.left + r.width / 2,
          cy: r.top + r.height / 2,
          halfW: Math.max(1, r.width * 0.5),
          halfH: Math.max(1, r.height * 0.5),
        };
        updateFromEvent(e.clientX, e.clientY, true);
      }}
      onPointerMove={(e) => {
        if (pointerIdRef.current !== e.pointerId) return;
        e.stopPropagation();
        updateFromEvent(e.clientX, e.clientY, false);
      }}
      onPointerUp={(e) => {
        if (pointerIdRef.current !== e.pointerId) return;
        e.stopPropagation();
        resetStick();
      }}
      onPointerCancel={() => resetStick()}
    >
      <div className="xm-joystick-inner-ring" />
      <div
        ref={knobRef}
        className="xm-joystick-knob"
        style={{ transform: "translate3d(0px, 0px, 0)" }}
      />
    </div>
  );
}

const SKILL_ARC_OFFSETS: [number, number][] = [
  [88, 6],   // F1: bottom-left of Attack
  [78, 60],  // F2: mid-left of Attack
  [44, 102], // F3: upper-left of Attack
  [-4, 114], // F4: directly above Attack
];

export function OuterTouchHud({
  snap,
  activeSheet,
  onOpenSheet,
  moreOpen,
  setMoreOpen,
}: {
  snap: MobileSnapshot;
  activeSheet: ActiveSheet;
  onOpenSheet: (sheet: ActiveSheet) => void;
  moreOpen: boolean;
  setMoreOpen: (v: boolean) => void;
}) {
  const hero = snap.hero!;
  const [skillPage, setSkillPage] = useState(0);
  const [talkIdx, setTalkIdx] = useState(0);

  const hpPct = hero.hp[1] > 0 ? Math.min(100, Math.max(0, (hero.hp[0] / hero.hp[1]) * 100)) : 100;
  const mpPct = hero.mp[1] > 0 ? Math.min(100, Math.max(0, (hero.mp[0] / hero.mp[1]) * 100)) : 100;
  const pkLabel = hero.pkMode === 1 ? "切" : hero.pkMode === 2 ? "仇" : "和";

  const talkList = snap.interact?.talk ?? [];
  const activeTalk = talkList[talkIdx % Math.max(1, talkList.length)] ?? null;
  const pickup = snap.interact?.pickup ?? null;

  const mailBadge = snap.mailbox?.badge ?? 0;
  const actBadge = snap.activity?.badge ?? 0;
  const totalMoreBadge = mailBadge + actBadge;

  const latestChat = snap.chat?.latest;
  const pageOffset = (skillPage % 2) * 4;

  const occupiedPots = (snap.quickItems ?? [])
    .map((it, idx) => ({ it, idx }))
    .filter((entry) => entry.it !== null)
    .slice(0, 3);

  return (
    <div className="xm-hud-layer">
      {/* 1. Top-Left Hero Capsule + Buff Chips */}
      <div
        className="xm-hero-capsule xm-hit"
        data-hit="1"
        data-hud-id="hud.hero"
        onClick={() => onOpenSheet("character")}
      >
        <div className="xm-avatar-wrap">
          <AssetImg assetRef={hero.portraitUri} fallback={hero.name} />
          <div className="xm-lv-pill">{hero.level}</div>
        </div>
        <div className="xm-bars">
          <div className="xm-hero-name-row">
            <span style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", maxWidth: 84 }}>
              {hero.name}
            </span>
            <span style={{ fontSize: 9.5, color: "var(--xm-gold)", padding: "1px 4px", borderRadius: 4, background: "rgba(236,198,116,0.16)" }}>
              {pkLabel}
            </span>
          </div>
          <div className="xm-bar-track">
            <div className="xm-bar-fill hp" style={{ width: `${hpPct}%` }} />
          </div>
          <div className="xm-bar-track">
            <div className="xm-bar-fill mp" style={{ width: `${mpPct}%` }} />
          </div>
          <div className="xm-bar-track thin">
            <div className="xm-bar-fill exp" style={{ width: `${hero.expPct}%` }} />
          </div>
        </div>
      </div>

      {hero.buffs.length > 0 && (
        <div className="xm-buff-strip">
          {hero.buffs.slice(0, 4).map((b) => (
            <div key={b.id} className="xm-buff-chip">
              {b.id.slice(0, 4)} {b.secs > 0 ? `${b.secs}s` : ""}
            </div>
          ))}
        </div>
      )}

      {/* 2. Top-Center Map Pill + Combat Target HP Bar */}
      <div className="xm-top-center">
        <div
          className="xm-map-pill xm-hit"
          data-hit="1"
          data-hud-id="hud.map_pill"
          onClick={() => onOpenSheet("map")}
        >
          <span style={{ color: "var(--xm-gold)" }}>◈</span>
          <span>{hero.posLabel || hero.map}</span>
        </div>

        {snap.reconnectMsg && (
          <div className="xm-buff-chip" style={{ borderColor: "#ff9b73", color: "#ffd0bd" }}>
            {snap.reconnectMsg}
          </div>
        )}

        {snap.target && snap.target.level > 0 && (
          <div className="xm-target-pill">
            <div className="xm-target-head">
              <span>
                {snap.target.boss ? "★ " : ""}
                {snap.target.name}
              </span>
              <span style={{ color: "var(--xm-gold)" }}>Lv.{snap.target.level}</span>
            </div>
            <div className="xm-bar-track">
              <div className="xm-bar-fill hp" style={{ width: `${snap.target.hpPct}%` }} />
            </div>
          </div>
        )}
      </div>

      {/* 3. Top-Right Core Nav Pills + More Grid + 1:1 Minimap */}
      <div className="xm-top-right">
        <div className="xm-nav-bar">
          {(
            [
              ["bag", "背包", "menu.inventory"],
              ["character", "角色", "menu.character"],
              ["skills", "武学", "menu.skill"],
              ["tasks", "任务", "menu.task"],
            ] as const
          ).map(([sheet, label, hudId]) => (
            <button
              key={sheet}
              type="button"
              className={`xm-nav-pill xm-hit ${activeSheet === sheet ? "active" : ""}`}
              data-hit="1"
              data-hud-id={hudId}
              onClick={() => onOpenSheet(activeSheet === sheet ? null : sheet)}
            >
              {label}
            </button>
          ))}

          <button
            type="button"
            className={`xm-nav-pill xm-hit ${moreOpen ? "active" : ""}`}
            data-hit="1"
            data-hud-id="menu.more"
            onClick={() => setMoreOpen(!moreOpen)}
          >
            ≡ 菜单
            {totalMoreBadge > 0 && <span className="xm-red-dot">{totalMoreBadge}</span>}
          </button>
        </div>

        {snap.minimap && (
          <MinimapWidget minimap={snap.minimap} onOpenMap={() => onOpenSheet("map")} />
        )}
      </div>

      {moreOpen && (
        <div className="xm-more-popover xm-hit" data-hit="1" data-hud-id="hud.more_popover">
          {(
            [
              ["craft", "神兵工坊", 0],
              ["social", "社交组队", 0],
              ["guild", "帮派宗门", 0],
              ["vending", "摆摊市集", 0],
              ["activity", "日常福利", actBadge],
              ["mail", "飞鸽传书", mailBadge],
              ["shop_cash", "藏珍商城", 0],
              ["assistant", "仙侣助手", 0],
              ["ranking", "风云排行", 0],
              ["log", "江湖日志", 0],
              ["settings", "系统设置", 0],
            ] as const
          ).map(([id, label, badge]) => (
            <button
              key={id}
              type="button"
              className="xm-btn"
              data-hud-id={`more.${id}`}
              style={{ position: "relative", minHeight: 36, padding: "0 6px", fontSize: 11.5 }}
              onClick={() => {
                setMoreOpen(false);
                if (id === "shop_cash") {
                  act("open_cash_shop");
                } else if (id === "vending") {
                  act("vending_open_seller");
                  onOpenSheet("vending");
                } else if (id === "log") {
                  act("log_open");
                  onOpenSheet("log");
                } else if (id === "mail") {
                  act("mail_open");
                  onOpenSheet("mail");
                } else if (id === "ranking") {
                  act("ranking_open", "", 0);
                  onOpenSheet("ranking");
                } else if (id === "activity") {
                  act("activity_open");
                  onOpenSheet("activity");
                } else {
                  onOpenSheet(id as ActiveSheet);
                }
              }}
            >
              {label}
              {badge > 0 && <span className="xm-red-dot">{badge}</span>}
            </button>
          ))}
        </div>
      )}

      {/* 4. Bottom-Left Virtual Joystick + Mount & Autoplay */}
      <VirtualJoystick />

      <div className="xm-left-utils">
        <button
          type="button"
          className={`xm-round-util xm-hit ${hero.mount ? "on" : ""}`}
          data-hit="1"
          data-hud-id="hud.mount"
          onClick={() => act("mount")}
        >
          {hero.mount ? "下马" : "骑乘"}
        </button>
        <button
          type="button"
          className={`xm-round-util xm-hit ${hero.autoplay ? "on" : ""}`}
          data-hit="1"
          data-hud-id="hud.autoplay"
          onClick={() => act("autoplay")}
        >
          {hero.autoplay ? "挂中" : "挂机"}
        </button>
      </div>

      {/* 5. Bottom-Center TINY Unobtrusive Chat Pill + Cast Bar / Revive */}
      <div className="xm-bottom-center">
        {hero.dead && !snap.convo && (
          <button
            type="button"
            className="xm-btn xm-btn-danger xm-hit"
            data-hit="1"
            data-hud-id="hud.revive"
            style={{ minHeight: 40, padding: "0 20px", fontSize: 14 }}
            onClick={() => act("revive")}
          >
            ✦ 回城复活
          </button>
        )}

        {snap.cast && (
          <div className="xm-cast-pill">
            <div style={{ marginBottom: 3, color: "var(--xm-gold)" }}>{snap.cast.name}</div>
            <div className="xm-bar-track">
              <div className="xm-bar-fill exp" style={{ width: `${snap.cast.pct}%` }} />
            </div>
          </div>
        )}

        <div
          className="xm-tiny-chat-pill xm-hit"
          data-hit="1"
          data-hud-id="hud.chat_pill"
          onClick={() => onOpenSheet("chat")}
          title="点击展开聊天抽屉"
        >
          <span className="xm-tiny-chat-tag">
            💬{latestChat ? `[${latestChat.chTag.slice(0, 1)}]` : ""}
          </span>
          <span className="xm-tiny-chat-msg">
            {latestChat
              ? `${latestChat.from ? `${latestChat.from}: ` : ""}${latestChat.text}`
              : "点击发言 · 畅聊江湖"}
          </span>
        </div>
      </div>

      {/* 6. Bottom-Right Ergonomic Radial Combat Cluster */}
      <div className="xm-combat-cluster">
        {/* Contextual Talk / Harvest / Pickup Pills */}
        {(activeTalk || pickup) && (
          <div className="xm-context-float">
            {pickup && (
              <button
                type="button"
                className="xm-btn xm-btn-gold xm-hit"
                data-hit="1"
                data-hud-id="hud.pickup"
                style={{ minHeight: 34, padding: "0 10px", fontSize: 12 }}
                onClick={() => act("interact", pickup.id)}
              >
                ✨ 拾取 {pickup.name.slice(0, 4)}
              </button>
            )}
            {activeTalk && (
              <button
                type="button"
                className="xm-btn xm-btn-jade xm-hit"
                data-hit="1"
                data-hud-id="hud.talk"
                style={{ minHeight: 34, padding: "0 11px", fontSize: 12 }}
                onClick={() => act("interact", activeTalk.id)}
              >
                💬 {activeTalk.label}·{activeTalk.name.slice(0, 4)}
              </button>
            )}
            {talkList.length > 1 && (
              <button
                type="button"
                className="xm-btn xm-hit"
                data-hit="1"
                data-hud-id="hud.talk_cycle"
                style={{ minHeight: 34, padding: "0 8px", fontSize: 11 }}
                onClick={() => setTalkIdx((talkIdx + 1) % talkList.length)}
              >
                换
              </button>
            )}
          </div>
        )}

        {/* Occupied Quick Potions + Target Cycle + Skill Page */}
        <div className="xm-quick-pots">
          {occupiedPots.map(({ it, idx }) => (
            <div
              key={idx}
              className="xm-pot-btn xm-hit"
              data-hit="1"
              data-hud-id={`hud.item.${idx}`}
              onClick={() => act("quick_item", "", idx)}
            >
              <AssetImg assetRef={it!.icon} fallback={it!.name} />
              <span className="xm-pot-qty">{it!.qty}</span>
            </div>
          ))}
          <button
            type="button"
            className="xm-pot-btn xm-hit"
            data-hit="1"
            data-hud-id="hud.cycle_target"
            style={{ fontSize: 12, color: "var(--xm-gold)", fontWeight: 700 }}
            onClick={() => act("cycle_target")}
            title="切换锁定目标"
          >
            ⇄
          </button>
          <button
            type="button"
            className="xm-pot-btn xm-hit"
            data-hit="1"
            data-hud-id="hud.skill_page"
            style={{ fontSize: 10, color: "var(--xm-text)", fontWeight: 700 }}
            onClick={() => setSkillPage((skillPage + 1) % 2)}
          >
            {pageOffset === 0 ? "1/2" : "2/2"}
          </button>
        </div>

        {/* 4-Slot Radial Skill Arc */}
        {[0, 1, 2, 3].map((arcIdx) => {
          const slotIdx = pageOffset + arcIdx;
          const sk = snap.quickSkills?.[slotIdx] ?? null;
          const [rightPx, bottomPx] = SKILL_ARC_OFFSETS[arcIdx];
          return (
            <div
              key={arcIdx}
              className="xm-skill-btn xm-hit"
              data-hit="1"
              data-hud-id={`hud.skill.${arcIdx}`}
              style={{ right: rightPx, bottom: bottomPx }}
              onClick={() => {
                if (sk) {
                  act("quick_skill", "", slotIdx);
                } else {
                  onOpenSheet("skills");
                }
              }}
            >
              {sk ? (
                <>
                  <AssetImg assetRef={sk.id} fallback={sk.name} />
                  {sk.cd > 0 && <div className="xm-skill-cd">{sk.cd}s</div>}
                </>
              ) : (
                <span style={{ fontSize: 16, color: "var(--xm-muted)" }}>＋</span>
              )}
              <span className="xm-skill-key">F{slotIdx + 1}</span>
            </div>
          );
        })}

        {/* Primary Attack Circle */}
        <button
          type="button"
          className="xm-attack-btn xm-hit"
          data-hit="1"
          data-hud-id="hud.attack"
          onClick={() => act("attack")}
        >
          攻击
        </button>
      </div>
    </div>
  );
}
