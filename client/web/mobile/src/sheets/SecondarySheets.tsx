import { useEffect, useRef, useState } from "preact/hooks";
import { act, MobileSnapshot, useAssetUrl } from "../bridge";
import { ActiveSheet, AssetImg } from "../hud";
import { MobileSheet } from "./PrimarySheets";

/* ─── 5. 神兵工坊与生活制造 (CraftWorkshopSheet) ───────────────────────── */
export function CraftWorkshopSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const ws = snap.workshop!;
  const craft = snap.craft!;
  const recycle = snap.recycle;
  const equip = snap.equip ?? [];
  const bagEquips = (snap.bag?.items ?? []).filter((i) => i.equippable);

  const [tab, setTab] = useState<"enhance" | "inlay" | "refine" | "craft" | "recycle">(
    recycle ? "recycle" : ws.inlay ? "inlay" : ws.refine ? "refine" : "enhance",
  );
  const [autoStar, setAutoStar] = useState(
    Math.max(1, ws.autoEnhance?.targetStar ?? (ws.enhance.star + 1)),
  );
  const [craftQty, setCraftQty] = useState(1);

  const stageSelectorPane = (
    <div className="xm-pane xm-scroll" style={{ width: "38%", gap: 6 }}>
      <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
        轻触选择目标装备
      </div>
      {equip
        .filter((e) => e.item !== null)
        .map((e) => (
          <div
            key={`eq-${e.slotIdx}`}
            className="xm-slot-card"
            data-hud-id={`craft.eq.${e.slotIdx}`}
            style={{ minHeight: 42 }}
            onClick={() => {
              if (ws.open) {
                act("workshop_select", `Equip:${e.slotIdx}`);
              } else {
                act("craft_stage_equip", "", e.slotIdx);
              }
            }}
          >
            <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
              <div style={{ width: 30, height: 30 }}>
                <AssetImg assetRef={e.item!.icon} fallback={e.item!.name} />
              </div>
              <div>
                <div style={{ fontSize: 12, fontWeight: 700 }}>
                  {e.item!.name} {e.item!.enchant > 0 ? `+${e.item!.enchant}` : ""}
                </div>
                <div style={{ fontSize: 10, color: "var(--xm-jade)" }}>已穿戴 · {e.label}</div>
              </div>
            </div>
          </div>
        ))}
      {bagEquips.map((it) => (
        <div
          key={`bag-${it.slot}`}
          className="xm-slot-card"
          data-hud-id={`craft.bag.${it.slot}`}
          style={{ minHeight: 42 }}
          onClick={() => {
            if (ws.open) {
              act("workshop_select", `Bag:${it.slot}`);
            } else {
              act("craft_add_bag", "", it.slot);
            }
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <div style={{ width: 30, height: 30 }}>
              <AssetImg assetRef={it.icon} fallback={it.name} />
            </div>
            <div>
              <div style={{ fontSize: 12, fontWeight: 700 }}>
                {it.name} {it.enchant > 0 ? `+${it.enchant}` : ""}
              </div>
              <div style={{ fontSize: 10, color: "var(--xm-muted)" }}>行囊中</div>
            </div>
          </div>
        </div>
      ))}
    </div>
  );

  return (
    <MobileSheet
      hudId="sheet.craft"
      title="神兵工坊 · 百工造物"
      tabs={[
        { id: "enhance", label: "强化" },
        { id: "inlay", label: "宝石镶嵌" },
        { id: "refine", label: "词条洗练" },
        { id: "craft", label: "生活制造" },
        { id: "recycle", label: "回收分解" },
      ]}
      activeTab={tab}
      onSelectTab={(id) => {
        if (id === "recycle") act("recycle_open");
        if (id === "inlay") {
          act("workshop_tab", "inlay");
          act("inlay_open");
        }
        if (id === "refine") {
          act("workshop_tab", "refine");
          act("refine_open");
        }
        if (id === "enhance") act("workshop_tab", "enhance");
        setTab(id as typeof tab);
      }}
      onClose={() => {
        if (ws.inlay) act("inlay_close");
        if (ws.refine) act("refine_close");
        if (ws.open) act("workshop_close");
        if (recycle) act("recycle_close");
        onClose();
      }}
    >
      {tab === "enhance" && (
        <>
          {stageSelectorPane}
          <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
            <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 7 }}>
              <div style={{ fontSize: 14, fontWeight: 800, color: "var(--xm-gold)" }}>
                {ws.enhance.hasItem
                  ? `${ws.enhance.itemName} (+${ws.enhance.star} ➔ +${ws.enhance.nextStar})`
                  : "请先从左侧放入一件装备"}
              </div>

              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6, fontSize: 12 }}>
                <div className="xm-slot-card" style={{ minHeight: 36 }}>
                  <span style={{ color: "var(--xm-muted)" }}>成功率</span>
                  <b style={{ color: "var(--xm-jade)" }}>{ws.enhance.successPct}%</b>
                </div>
                <div className="xm-slot-card" style={{ minHeight: 36 }}>
                  <span style={{ color: "var(--xm-muted)" }}>强化宝石</span>
                  <b>{ws.enhance.gemsOwned} / {ws.enhance.gemsReq}</b>
                </div>
                <div className="xm-slot-card" style={{ minHeight: 36 }}>
                  <span style={{ color: "var(--xm-muted)" }}>所需银两</span>
                  <b>{ws.enhance.goldReq}</b>
                </div>
                <div className="xm-slot-card" style={{ minHeight: 36 }}>
                  <span style={{ color: "var(--xm-muted)" }}>所需元神</span>
                  <b>{ws.enhance.numenReq}</b>
                </div>
              </div>

              {ws.enhance.reason && (
                <div style={{ fontSize: 11.5, color: "#ffab70" }}>{ws.enhance.reason}</div>
              )}
              {ws.enhance.notice && (
                <div style={{ fontSize: 11.5, color: ws.enhance.notice.ok ? "var(--xm-jade)" : "#ff7b72" }}>
                  {ws.enhance.notice.text}
                </div>
              )}
              {ws.autoEnhance?.summary && (
                <div style={{ fontSize: 11.5, color: "var(--xm-gold)" }}>{ws.autoEnhance.summary}</div>
              )}

              {craft.slots.length > 0 && (
                <div style={{ display: "flex", gap: 6, alignItems: "center", flexWrap: "wrap" }}>
                  <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>工坊槽位：</span>
                  {craft.slots.map((s) => (
                    <button
                      key={s.slot}
                      type="button"
                      className="xm-btn"
                      data-hud-id={`craft.unstage.${s.slot}`}
                      style={{ minHeight: 26, padding: "0 8px", fontSize: 11 }}
                      onClick={() => act("craft_remove", "", s.slot)}
                    >
                      {s.name} ✕
                    </button>
                  ))}
                </div>
              )}
            </div>

            <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
              <button
                type="button"
                className="xm-btn"
                data-hud-id="craft.auto_star_inc"
                style={{ minHeight: 38, padding: "0 8px", fontSize: 11.5 }}
                onClick={() => {
                  const next = (autoStar % 12) + 1;
                  setAutoStar(next);
                  act("auto_enhance_target", "", next);
                }}
              >
                目标+{autoStar}
              </button>
              {ws.autoEnhance?.running ? (
                <button
                  type="button"
                  className="xm-btn xm-btn-danger"
                  data-hud-id="craft.auto_stop"
                  style={{ minHeight: 38, flex: 1, fontSize: 12.5 }}
                  onClick={() => act("auto_enhance_stop")}
                >
                  ■ 停止自动 ({ws.autoEnhance.attempts}次)
                </button>
              ) : (
                <button
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id="craft.auto_start"
                  style={{ minHeight: 38, flex: 1, fontSize: 12.5 }}
                  onClick={() => act("auto_enhance_start", "", autoStar)}
                >
                  ⚡ 自动强化
                </button>
              )}
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="craft.enhance_btn"
                style={{ minHeight: 38, flex: 1, fontSize: 13 }}
                disabled={!ws.enhance.canEnhance}
                onClick={() => act("workshop_enhance")}
              >
                ✨ 单次淬炼
              </button>
            </div>
          </div>
        </>
      )}

      {tab === "inlay" && (
        <>
          {stageSelectorPane}
          <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 6 }}>
            <div style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>
              {ws.inlay?.itemLine || "请先放入可镶嵌的装备或坐骑"}
            </div>
            {ws.inlay?.message && (
              <div style={{ fontSize: 11.5, color: ws.inlay.isError ? "#ff7b72" : "var(--xm-jade)" }}>
                {ws.inlay.message}
              </div>
            )}
            {(ws.inlay?.rows ?? []).map((row) => (
              <div key={row.statWire} className="xm-slot-card" style={{ minHeight: 42 }}>
                <div>
                  <div style={{ fontSize: 12.5, fontWeight: 700 }}>
                    {row.label} <span style={{ color: "var(--xm-jade)" }}>+{row.totalBonus}</span>
                    {row.stacks > 0 ? ` (×${row.stacks})` : ""}
                  </div>
                  <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                    {row.gem}：{row.gemsOwned} / {row.nextCost} 颗 · 下阶 +{row.nextBonus}
                  </div>
                </div>
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id={`craft.inlay.${row.statWire}`}
                  style={{ minHeight: 30, padding: "0 10px", fontSize: 11.5 }}
                  disabled={!row.canInlay}
                  onClick={() => act("inlay_exec", "", row.statWire)}
                >
                  镶嵌
                </button>
              </div>
            ))}
          </div>
        </>
      )}

      {tab === "refine" && (
        <>
          {stageSelectorPane}
          <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 7 }}>
            <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
              <div style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>
                {ws.refine?.itemName ? `词条洗练：${ws.refine.itemName}` : "请先放入可洗练的装备"}
              </div>
              {ws.refine?.costLine && (
                <div style={{ fontSize: 11.5, color: "var(--xm-muted)" }}>{ws.refine.costLine}</div>
              )}
              {ws.refine?.pityLine && (
                <div style={{ fontSize: 11, color: "var(--xm-jade)" }}>{ws.refine.pityLine}</div>
              )}
              {ws.refine?.message && (
                <div style={{ fontSize: 11.5, color: "#ffab70" }}>{ws.refine.message}</div>
              )}
              {(ws.refine?.rows ?? []).map((r) => (
                <div key={r.idx} className="xm-slot-card" style={{ minHeight: 38 }}>
                  <div style={{ fontSize: 12 }}>
                    <span>{r.current}</span>
                    {r.candidate && (
                      <span style={{ color: "var(--xm-gold)", marginLeft: 8 }}>➔ {r.candidate}</span>
                    )}
                  </div>
                  {r.lockable && (
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id={`craft.refine_lock.${r.idx}`}
                      style={{ minHeight: 26, padding: "0 8px", fontSize: 11 }}
                      onClick={() => act("refine_locks", "", r.toggledMask)}
                    >
                      {r.locked ? "🔒 已锁" : "🔓 锁定"}
                    </button>
                  )}
                </div>
              ))}
            </div>
            <div style={{ display: "flex", gap: 6, justifyContent: "flex-end" }}>
              {ws.refine?.choiceEnabled ? (
                <>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id="craft.refine_discard"
                    onClick={() => act("refine_discard")}
                  >
                    放弃新词条
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="craft.refine_keep"
                    onClick={() => act("refine_keep")}
                  >
                    保留新词条
                  </button>
                </>
              ) : (
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="craft.refine_roll"
                  disabled={!ws.refine?.rollEnabled}
                  onClick={() => act("refine_roll", "", ws.refine?.lockMask ?? 0)}
                >
                  🔮 洗练词条
                </button>
              )}
            </div>
          </div>
        </>
      )}

      {tab === "craft" && (
        <>
          <div className="xm-pane xm-scroll" style={{ width: "26%", gap: 4 }}>
            {craft.operations.map((op) => (
              <button
                key={op.action}
                type="button"
                className={`xm-btn ${craft.selectedOp === op.action ? "xm-btn-gold" : ""}`}
                data-hud-id={`craft.op.${op.action}`}
                style={{ minHeight: 34, justifyContent: "flex-start" }}
                onClick={() => act("craft_op", "", op.action)}
              >
                {op.label}
              </button>
            ))}
          </div>

          <div className="xm-pane xm-scroll" style={{ width: "36%", gap: 5 }}>
            {craft.recipes.length === 0 ? (
              <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
                尚未习得该分类配方
              </div>
            ) : (
              craft.recipes.map((r) => (
                <div
                  key={r.idx}
                  className={`xm-slot-card ${craft.selectedRecipe === r.idx ? "selected" : ""}`}
                  data-hud-id={`craft.recipe.${r.idx}`}
                  style={{ minHeight: 42 }}
                  onClick={() => act("craft_recipe", "", r.idx)}
                >
                  <div>
                    <div style={{ fontSize: 12.5, fontWeight: 700 }}>{r.outName}</div>
                    <div style={{ fontSize: 10.5, color: "var(--xm-muted)" }}>
                      {r.reqSkill} Lv.{r.reqLevel}
                    </div>
                  </div>
                </div>
              ))
            )}
          </div>

          <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 6 }}>
            <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
              <div style={{ fontSize: 12.5, fontWeight: 700, color: "var(--xm-gold)" }}>所需材料</div>
              {(craft.recipes[craft.selectedRecipe]?.reqs ?? []).map((req, idx) => (
                <div
                  key={idx}
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    fontSize: 12,
                    color: req.ok ? "var(--xm-jade)" : "#ff8e85",
                  }}
                >
                  <span>{req.name}</span>
                  <span>{req.owned} / {req.req}</span>
                </div>
              ))}
              {craft.result && (
                <div style={{ fontSize: 11.5, color: craft.result.ok ? "var(--xm-jade)" : "#ff8e85", marginTop: 4 }}>
                  {craft.result.reason || `产出：${craft.result.output}`}
                </div>
              )}
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              <button
                type="button"
                className="xm-btn"
                data-hud-id="craft.qty_cycle"
                style={{ minHeight: 38, padding: "0 10px" }}
                onClick={() => setCraftQty(craftQty === 1 ? 5 : 1)}
              >
                ×{craftQty}
              </button>
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="craft.start"
                style={{ minHeight: 38, flex: 1 }}
                onClick={() => act("craft_start", "", craftQty)}
              >
                🔨 开始制造
              </button>
            </div>
          </div>
        </>
      )}

      {tab === "recycle" && (
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 10 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
            <div style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>
              勾选要批量回收或分解的行囊多余装备品质：
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 8 }}>
              {["凡器", "法器", "宝器", "仙器"].map((name, bit) => {
                const mask = recycle?.classMask ?? 3;
                const checked = (mask & (1 << bit)) !== 0;
                const cnt = recycle?.counts[bit] ?? 0;
                return (
                  <div
                    key={bit}
                    className={`xm-slot-card ${checked ? "selected" : ""}`}
                    data-hud-id={`craft.recycle_mask.${bit}`}
                    onClick={() => act("recycle_toggle", "", bit)}
                  >
                    <span>{checked ? "☑" : "☐"} {name}</span>
                    <span style={{ color: "var(--xm-gold)" }}>{cnt}件</span>
                  </div>
                );
              })}
            </div>
            {recycle && (
              <div style={{ fontSize: 12.5, color: "var(--xm-text)" }}>
                预计可回收 <b>{recycle.previewItems}</b> 件装备，获得银两{" "}
                <b style={{ color: "var(--xm-gold)" }}>{recycle.previewGold}</b>、元神{" "}
                <b style={{ color: "var(--xm-jade)" }}>{recycle.previewNumen}</b>
                {recycle.message ? ` · ${recycle.message}` : ""}
              </div>
            )}
          </div>

          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
            <button
              type="button"
              className="xm-btn xm-btn-jade"
              data-hud-id="craft.decompose_exec"
              disabled={!recycle?.canDecompose}
              onClick={() => act("recycle_decompose")}
            >
              一键分解材料
            </button>
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="craft.recycle_exec"
              disabled={!recycle?.canRecycle}
              onClick={() => act("recycle_exec")}
            >
              一键回收换银两
            </button>
          </div>
        </div>
      )}
    </MobileSheet>
  );
}

/* ─── 6. NPC 对话底栏卡片 (DialogueSheet) ──────────────────────────────── */
export function DialogueSheet({
  convo,
}: {
  convo: NonNullable<MobileSnapshot["convo"]>;
}) {
  const [inputVal, setInputVal] = useState("");
  const isInput = convo.inputMax > 0;

  return (
    <div
      className="xm-dialogue-wrap"
      data-hit="1"
      onClick={() => {
        if (!isInput && convo.choices.length === 0) {
          act("dialogue_continue");
        }
      }}
    >
      <div
        className="xm-dialogue-card"
        data-hud-id="sheet.dialogue"
        onClick={(e) => e.stopPropagation()}
      >
        {convo.portraitUri && (
          <div
            style={{
              width: 84,
              height: 104,
              borderRadius: 12,
              overflow: "hidden",
              border: "1px solid var(--xm-border)",
              background: "#0d1218",
              flex: "none",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <AssetImg assetRef={convo.portraitUri} fallback={convo.speaker || "NPC"} />
          </div>
        )}

        <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontSize: 15, fontWeight: 800, color: "var(--xm-gold)" }}>
              {convo.speaker || "江湖人物"}
            </span>
            <button
              type="button"
              className="xm-close-btn"
              data-hud-id="dialogue.close"
              style={{ width: 28, height: 28, fontSize: 13 }}
              onClick={() => act("dialogue_close")}
            >
              ✕
            </button>
          </div>

          <div
            className="xm-scroll"
            style={{ fontSize: 13, lineHeight: 1.55, color: "var(--xm-text)", maxHeight: 96 }}
          >
            {convo.text}
          </div>

          {isInput ? (
            <div style={{ display: "flex", gap: 8 }}>
              <input
                className="xm-input"
                data-hud-id="dialogue.input"
                type={convo.password ? "password" : "text"}
                maxLength={convo.inputMax}
                value={inputVal}
                placeholder="请输入内容…"
                onInput={(e) => setInputVal((e.target as HTMLInputElement).value)}
              />
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="dialogue.submit"
                onClick={() => act("dialogue_submit", inputVal)}
              >
                确定
              </button>
            </div>
          ) : convo.choices.length > 0 ? (
            <div
              className="xm-scroll"
              style={{
                display: "grid",
                gridTemplateColumns: convo.choices.length > 2 ? "1fr 1fr" : "1fr",
                gap: 6,
                maxHeight: 112,
              }}
            >
              {convo.choices.map((ch) => (
                <button
                  key={ch.idx}
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id={`dialogue.choice.${ch.idx}`}
                  style={{ justifyContent: "flex-start", minHeight: 36 }}
                  onClick={() => act("dialogue_choose", "", ch.idx)}
                >
                  ▸ {ch.label}
                </button>
              ))}
            </div>
          ) : (
            <div style={{ display: "flex", justifyContent: "flex-end" }}>
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="dialogue.continue"
                onClick={() => act("dialogue_continue")}
              >
                继续对话 ▸
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

/* ─── 7. 地图与寻路界面 (MapSearchSheet) ───────────────────────────────── */
export function MapSearchSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const mm = snap.minimap!;
  const [filter, setFilter] = useState("");
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const imgUrl = useAssetUrl(mm.imgUri);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const W = canvas.width;
    const H = canvas.height;
    ctx.fillStyle = "#0b1117";
    ctx.fillRect(0, 0, W, H);

    const drawOverlay = () => {
      const ww = Math.max(1, mm.worldW);
      const wh = Math.max(1, mm.worldH);
      for (const p of mm.portals) {
        ctx.strokeStyle = "#4be3f5";
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.arc((p.x / ww) * W, (p.y / wh) * H, 5, 0, Math.PI * 2);
        ctx.stroke();
      }
      for (const n of mm.npcs) {
        ctx.fillStyle = n.hasTask ? "#ffd84d" : "#3ef07c";
        ctx.beginPath();
        ctx.arc((n.x / ww) * W, (n.y / wh) * H, n.hasTask ? 3.2 : 2.2, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.fillStyle = "#ffffff";
      ctx.strokeStyle = "#ecc674";
      ctx.lineWidth = 2.5;
      ctx.beginPath();
      ctx.arc((mm.heroX / ww) * W, (mm.heroY / wh) * H, 5.5, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();
    };

    if (imgUrl) {
      const img = new Image();
      img.src = imgUrl;
      img.onload = () => {
        ctx.drawImage(img, 0, 0, W, H);
        drawOverlay();
      };
    } else {
      drawOverlay();
    }
  }, [mm, imgUrl]);

  const filteredNpcs = mm.npcs.filter(
    (n) => !filter.trim() || n.name.includes(filter.trim()),
  );

  return (
    <MobileSheet
      hudId="sheet.map"
      title={`九州舆图 · ${snap.hero?.posLabel || mm.map}`}
      onClose={onClose}
    >
      <div
        className="xm-pane"
        style={{ width: "54%", alignItems: "center", justifyContent: "center", padding: 6 }}
      >
        <canvas
          ref={canvasRef}
          data-hud-id="map.canvas"
          width={360}
          height={270}
          style={{
            width: "100%",
            height: "100%",
            objectFit: "contain",
            borderRadius: 8,
            cursor: "crosshair",
          }}
          onClick={(e) => {
            const r = (e.currentTarget as HTMLCanvasElement).getBoundingClientRect();
            const rx = (e.clientX - r.left) / Math.max(1, r.width);
            const ry = (e.clientY - r.top) / Math.max(1, r.height);
            const wx = Math.round(rx * mm.worldW);
            const wy = Math.round(ry * mm.worldH);
            act("walk_to", "", wx, wy);
            onClose();
          }}
        />
      </div>

      <div className="xm-pane" style={{ flex: 1, gap: 7 }}>
        <input
          className="xm-input"
          data-hud-id="map.filter"
          style={{ height: 36 }}
          placeholder="搜索本图人物 / 传送阵…"
          value={filter}
          onInput={(e) => setFilter((e.target as HTMLInputElement).value)}
        />
        <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
          {mm.portals.map((p, idx) => (
            <div
              key={`portal-${idx}`}
              className="xm-slot-card"
              data-hud-id={`map.portal.${idx}`}
              style={{ minHeight: 38 }}
              onClick={() => {
                act("walk_to", "", p.x, p.y);
                onClose();
              }}
            >
              <span style={{ fontSize: 12, color: "#6be8ff" }}>🌀 前往：{p.to}</span>
              <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>({p.x},{p.y})</span>
            </div>
          ))}
          {filteredNpcs.map((npc, idx) => (
            <div
              key={`npc-${idx}`}
              className="xm-slot-card"
              data-hud-id={`map.npc.${idx}`}
              style={{ minHeight: 40 }}
              onClick={() => {
                act("auto_find_npc", npc.name, npc.x, npc.y);
                onClose();
              }}
            >
              <span style={{ fontSize: 12.5, fontWeight: 600 }}>
                {npc.hasTask ? "★ " : ""}
                {npc.name}
              </span>
              <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>寻路 ▸</span>
            </div>
          ))}
        </div>
      </div>
    </MobileSheet>
  );
}

/* ─── 8. 商铺/藏珍阁 与 仓库 (ShopSheet & StorageSheet) ────────────────── */
export function ShopSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const shop = snap.shop!;
  const [tab, setTab] = useState<"buy" | "sell">("buy");
  const [buyQty, setBuyQty] = useState(1);
  const bagItems = snap.bag?.items ?? [];

  return (
    <MobileSheet
      hudId="sheet.shop"
      title={shop.npcName}
      tabs={[
        { id: "buy", label: "购买商品" },
        { id: "sell", label: "出售/鉴定/修理" },
      ]}
      activeTab={tab}
      onSelectTab={(id) => setTab(id as "buy" | "sell")}
      headerRight={
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <span className="xm-buff-chip">银两 {snap.hero?.gold ?? 0}</span>
          <span className="xm-buff-chip">元宝 {snap.hero?.itemGold ?? 0}</span>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="shop.qty_toggle"
            style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
            onClick={() => setBuyQty(buyQty === 1 ? 5 : buyQty === 5 ? 10 : 1)}
          >
            数量 ×{buyQty}
          </button>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="shop.repair_all"
            style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
            onClick={() => act("shop_repair_all")}
          >
            全身修理
          </button>
        </div>
      }
      onClose={() => {
        act("shop_close");
        onClose();
      }}
    >
      <div
        className="xm-pane xm-scroll"
        style={{
          flex: 1,
          display: "grid",
          gridTemplateColumns: "1fr 1fr",
          alignContent: "start",
          gap: 7,
        }}
      >
        {tab === "buy"
          ? shop.items.map((it) => (
              <div key={it.idx} className="xm-slot-card" style={{ minHeight: 48 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                  <div style={{ width: 34, height: 34, flex: "none" }}>
                    <AssetImg assetRef={it.icon} fallback={it.name} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 12.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {it.name}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-gold)" }}>
                      {it.price} {it.currency}
                    </div>
                  </div>
                </div>
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id={`shop.buy.${it.idx}`}
                  style={{ minHeight: 32, padding: "0 10px", fontSize: 12 }}
                  disabled={!it.available}
                  onClick={() => act("shop_buy", "", it.idx, buyQty)}
                >
                  购买×{buyQty}
                </button>
              </div>
            ))
          : bagItems.map((it) => (
              <div key={it.slot} className="xm-slot-card" style={{ minHeight: 48 }}>
                <div style={{ display: "flex", alignItems: "center", gap: 8, minWidth: 0 }}>
                  <div style={{ width: 34, height: 34, flex: "none" }}>
                    <AssetImg assetRef={it.icon} fallback={it.name} />
                  </div>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 12.5, fontWeight: 700 }}>
                      {it.name} ×{it.qty}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                      售价 {it.salePrice} 银两 {it.unidentified ? "· 未鉴定" : ""}
                    </div>
                  </div>
                </div>
                <div style={{ display: "flex", gap: 4 }}>
                  {it.unidentified && (
                    <button
                      type="button"
                      className="xm-btn xm-btn-gold"
                      data-hud-id={`shop.identify.${it.slot}`}
                      style={{ minHeight: 30, padding: "0 8px", fontSize: 11 }}
                      onClick={() => act("shop_service_item", "identify", it.slot, 0)}
                    >
                      鉴定
                    </button>
                  )}
                  {it.equippable && it.wearMax > 0 && it.wear < it.wearMax && (
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id={`shop.repair_bag.${it.slot}`}
                      style={{ minHeight: 30, padding: "0 8px", fontSize: 11 }}
                      onClick={() => act("shop_service_item", "repair", it.slot, 0)}
                    >
                      修理
                    </button>
                  )}
                  <button
                    type="button"
                    className="xm-btn xm-btn-jade"
                    data-hud-id={`shop.sell.${it.slot}`}
                    style={{ minHeight: 30, padding: "0 10px", fontSize: 11.5 }}
                    onClick={() => act("shop_sell", "", it.slot, 1)}
                  >
                    出售
                  </button>
                </div>
              </div>
            ))}
      </div>
    </MobileSheet>
  );
}

export function StorageSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const st = snap.storage!;
  const bagItems = snap.bag?.items ?? [];
  const [goldAmt, setGoldAmt] = useState("1000");

  return (
    <MobileSheet
      hudId="sheet.storage"
      title="珍藏钱庄 · 仓库"
      headerRight={
        <div style={{ display: "flex", gap: 6 }}>
          <span className="xm-buff-chip">随身银两: {snap.hero?.gold ?? 0}</span>
          <span className="xm-buff-chip">库存银两: {st.storeGold}</span>
        </div>
      }
      onClose={() => {
        act("storage_close");
        onClose();
      }}
    >
      <div className="xm-pane xm-scroll" style={{ width: "48%", gap: 5 }}>
        <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>随身行囊（点击存入）</div>
        <div className="xm-item-grid">
          {bagItems.map((it) => (
            <div
              key={it.slot}
              className="xm-cell"
              data-hud-id={`storage.bag.${it.slot}`}
              onClick={() => act("to_storage", "", it.slot)}
            >
              <AssetImg assetRef={it.icon} fallback={it.name} />
              {it.qty > 1 && <span className="xm-cell-badge">{it.qty}</span>}
            </div>
          ))}
        </div>
      </div>

      <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 6 }}>
        <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-jade)" }}>仓库珍藏（点击取出）</div>
        <div className="xm-scroll" style={{ flex: 1 }}>
          <div className="xm-item-grid">
            {st.items.map((it) => (
              <div
                key={it.slot}
                className="xm-cell"
                data-hud-id={`storage.slot.${it.slot}`}
                onClick={() => act("from_storage", "", it.slot)}
              >
                <AssetImg assetRef={it.icon} fallback={it.name} />
                {it.qty > 1 && <span className="xm-cell-badge">{it.qty}</span>}
              </div>
            ))}
          </div>
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <input
            className="xm-input"
            data-hud-id="storage.gold_input"
            style={{ height: 34, flex: 1 }}
            value={goldAmt}
            onInput={(e) => setGoldAmt((e.target as HTMLInputElement).value)}
          />
          <button
            type="button"
            className="xm-btn"
            data-hud-id="storage.deposit_gold"
            style={{ minHeight: 34 }}
            onClick={() => act("storage_gold", "", 1, Number(goldAmt) || 0)}
          >
            存银
          </button>
          <button
            type="button"
            className="xm-btn xm-btn-gold"
            data-hud-id="storage.withdraw_gold"
            style={{ minHeight: 34 }}
            onClick={() => act("storage_gold", "", -1, Number(goldAmt) || 0)}
          >
            取银
          </button>
        </div>
      </div>
    </MobileSheet>
  );
}

/* ─── 9. 社交 / 组队 / 好友仇人屏蔽 / 帮派 / 交易 (SocialGuildSheet) ───── */
export function SocialGuildSheet({
  snap,
  initialTab,
  onOpenSheet,
  onClose,
}: {
  snap: MobileSnapshot;
  initialTab: "team" | "nearby" | "friends" | "guild" | "trade";
  onOpenSheet: (s: ActiveSheet) => void;
  onClose: () => void;
}) {
  const social = snap.social!;
  const [tab, setTab] = useState(social.trade.active ? "trade" : initialTab);
  const [relSubTab, setRelSubTab] = useState<"friends" | "enemies" | "blocked">("friends");
  const [inputText, setInputText] = useState("");
  const [noticeText, setNoticeText] = useState("");
  const [tradeGoldInput, setTradeGoldInput] = useState("100");
  const bagItems = snap.bag?.items ?? [];

  useEffect(() => {
    if (social.trade.active) setTab("trade");
  }, [social.trade.active]);

  const activeRelList =
    relSubTab === "enemies"
      ? (social.enemies ?? [])
      : relSubTab === "blocked"
        ? (social.blocked ?? [])
        : social.friends;

  return (
    <MobileSheet
      hudId="sheet.social"
      title="江湖结义 · 社交宗门"
      tabs={[
        { id: "team", label: `队伍 (${social.team.members.length})` },
        { id: "nearby", label: `附近 (${social.nearby.length})` },
        { id: "friends", label: `关系 (${social.friends.length})` },
        { id: "guild", label: "帮派宗门" },
        ...(social.trade.active ? [{ id: "trade", label: "当面交易" }] : []),
      ]}
      activeTab={tab}
      onSelectTab={(id) => setTab(id as typeof tab)}
      onClose={onClose}
    >
      {tab === "team" && (
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
          {social.team.members.length > 0 && social.team.isLeader && (
            <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
              <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>经验:</span>
              {["均分", "独享"].map((lbl, m) => (
                <button
                  key={m}
                  type="button"
                  className={`xm-tab ${(social.team.expMode ?? 0) === m ? "active" : ""}`}
                  data-hud-id={`social.team_exp.${m}`}
                  style={{ height: 26, fontSize: 11 }}
                  onClick={() => act("team_exp_mode", "", m)}
                >
                  {lbl}
                </button>
              ))}
              <span style={{ fontSize: 11, color: "var(--xm-muted)", marginLeft: 6 }}>拾取:</span>
              {["自由", "轮流", "队长"].map((lbl, m) => (
                <button
                  key={m}
                  type="button"
                  className={`xm-tab ${(social.team.itemMode ?? 0) === m ? "active" : ""}`}
                  data-hud-id={`social.team_item.${m}`}
                  style={{ height: 26, fontSize: 11 }}
                  onClick={() => act("team_item_mode", "", m)}
                >
                  {lbl}
                </button>
              ))}
            </div>
          )}

          <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
            {social.team.members.length === 0 ? (
              <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
                当前未加入队伍，可创建队伍并邀请附近侠客同行
              </div>
            ) : (
              social.team.members.map((m) => (
                <div key={m.idx} className="xm-slot-card">
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 700 }}>
                      {m.isLeader ? "👑 " : ""}
                      {m.name} · Lv.{m.level} {m.prof}
                    </div>
                    <div className="xm-bar-track" style={{ width: 140, marginTop: 4 }}>
                      <div className="xm-bar-fill hp" style={{ width: `${m.hpPct}%` }} />
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 5 }}>
                    {!m.isLeader && (
                      <button
                        type="button"
                        className="xm-btn"
                        data-hud-id={`social.team_locate.${m.idx}`}
                        style={{ minHeight: 28, fontSize: 11, padding: "0 7px" }}
                        onClick={() => act("team_locate", m.name)}
                      >
                        座标
                      </button>
                    )}
                    {social.team.isLeader && !m.isLeader && (
                      <>
                        <button
                          type="button"
                          className="xm-btn xm-btn-jade"
                          data-hud-id={`social.team_transfer.${m.idx}`}
                          style={{ minHeight: 28, fontSize: 11, padding: "0 7px" }}
                          onClick={() => act("team_transfer", m.name, m.idx)}
                        >
                          移交队长
                        </button>
                        <button
                          type="button"
                          className="xm-btn xm-btn-danger"
                          data-hud-id={`social.team_kick.${m.idx}`}
                          style={{ minHeight: 28, fontSize: 11, padding: "0 7px" }}
                          onClick={() => act("team_kick", m.name, m.idx)}
                        >
                          请离
                        </button>
                      </>
                    )}
                  </div>
                </div>
              ))
            )}
          </div>
          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
            {social.team.members.length === 0 ? (
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="social.team_new"
                onClick={() => act("team_new")}
              >
                创建队伍
              </button>
            ) : (
              <button
                type="button"
                className="xm-btn xm-btn-danger"
                data-hud-id="social.team_leave"
                onClick={() => act("team_leave")}
              >
                离开队伍
              </button>
            )}
          </div>
        </div>
      )}

      {tab === "nearby" && (
        <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 6 }}>
          {social.userData && (
            <div
              className="xm-slot-card selected"
              data-hud-id="social.userdata_card"
              style={{ flexDirection: "column", alignItems: "stretch", gap: 4 }}
            >
              <div style={{ display: "flex", justifyContent: "space-between" }}>
                <b style={{ color: "var(--xm-gold)", fontSize: 13 }}>
                  侠客档案：{social.userData.name} · Lv.{social.userData.level} {social.userData.prof}
                </b>
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="social.userdata_close"
                  style={{ minHeight: 24, padding: "0 8px", fontSize: 11 }}
                  onClick={() => act("close_userdata")}
                >
                  关闭
                </button>
              </div>
              <div style={{ fontSize: 11.5, color: "var(--xm-muted)" }}>
                帮派：{social.userData.guild || "无"} · 声望 {social.userData.fame} · 位置 {social.userData.location} ({social.userData.x},{social.userData.y})
              </div>
              {social.userData.equipNames.length > 0 && (
                <div style={{ fontSize: 11, color: "var(--xm-jade)" }}>
                  披挂：{social.userData.equipNames.join("、")}
                </div>
              )}
            </div>
          )}

          {social.nearby.length === 0 ? (
            <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
              周围暂无其他在线侠客
            </div>
          ) : (
            social.nearby.map((p) => (
              <div key={p.idx} className="xm-slot-card" data-hud-id={`social.nearby_row.${p.idx}`}>
                <div>
                  <div style={{ fontSize: 13, fontWeight: 700 }}>
                    {p.name} {p.onSale ? <span style={{ color: "var(--xm-gold)", fontSize: 11 }}>[摆摊：{p.saleAd || "市集"}]</span> : null}
                  </div>
                  <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                    Lv.{p.level} · {p.prof}
                  </div>
                </div>
                <div style={{ display: "flex", gap: 4, flexWrap: "wrap", justifyContent: "flex-end" }}>
                  {p.onSale && (
                    <button
                      type="button"
                      className="xm-btn xm-btn-gold"
                      data-hud-id={`social.nearby_stall.${p.idx}`}
                      style={{ minHeight: 30, padding: "0 7px", fontSize: 11 }}
                      onClick={() => {
                        act("vending_view", p.id || p.name);
                        onOpenSheet("vending");
                      }}
                    >
                      逛摊
                    </button>
                  )}
                  <button
                    type="button"
                    className="xm-btn xm-btn-jade"
                    data-hud-id={`social.nearby_invite.${p.idx}`}
                    style={{ minHeight: 30, padding: "0 7px", fontSize: 11 }}
                    onClick={() => act("team_invite", p.name, p.idx)}
                  >
                    邀入队
                  </button>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id={`social.nearby_apply.${p.idx}`}
                    style={{ minHeight: 30, padding: "0 7px", fontSize: 11 }}
                    onClick={() => act("team_apply", p.name)}
                  >
                    申入队
                  </button>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id={`social.nearby_friend.${p.idx}`}
                    style={{ minHeight: 30, padding: "0 7px", fontSize: 11 }}
                    onClick={() => act("friend_add", p.name)}
                  >
                    加好友
                  </button>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id={`social.nearby_trade.${p.idx}`}
                    style={{ minHeight: 30, padding: "0 7px", fontSize: 11 }}
                    onClick={() => act("nearby_trade", p.id || p.name, p.idx)}
                  >
                    交易
                  </button>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id={`social.nearby_inspect.${p.idx}`}
                    style={{ minHeight: 30, padding: "0 7px", fontSize: 11 }}
                    onClick={() => act("inspect_player", p.name, 2)}
                  >
                    查装备
                  </button>
                </div>
              </div>
            ))
          )}
        </div>
      )}

      {tab === "friends" && (
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 7 }}>
          <div style={{ display: "flex", gap: 6 }}>
            {(
              [
                ["friends", `好友 (${social.friends.length})`],
                ["enemies", `仇人 (${(social.enemies ?? []).length})`],
                ["blocked", `屏蔽 (${(social.blocked ?? []).length})`],
              ] as const
            ).map(([k, lbl]) => (
              <button
                key={k}
                type="button"
                className={`xm-tab ${relSubTab === k ? "active" : ""}`}
                data-hud-id={`social.rel_tab.${k}`}
                style={{ height: 28, fontSize: 11.5 }}
                onClick={() => setRelSubTab(k)}
              >
                {lbl}
              </button>
            ))}
          </div>

          <div style={{ display: "flex", gap: 6 }}>
            <input
              className="xm-input"
              data-hud-id="social.rel_input"
              style={{ height: 36, flex: 1 }}
              placeholder="输入侠客名号…"
              value={inputText}
              onInput={(e) => setInputText((e.target as HTMLInputElement).value)}
            />
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="social.rel_add"
              style={{ minHeight: 36 }}
              onClick={() => {
                if (relSubTab === "enemies") act("enemy_set", inputText, 1);
                else if (relSubTab === "blocked") act("block_set", inputText, 1);
                else act("friend_add", inputText);
                setInputText("");
              }}
            >
              {relSubTab === "enemies" ? "加仇人" : relSubTab === "blocked" ? "加屏蔽" : "加好友"}
            </button>
          </div>
          <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
            {activeRelList.map((f) => (
              <div key={f.idx} className="xm-slot-card" style={{ minHeight: 40 }}>
                <div>
                  <span style={{ fontWeight: 700, color: f.online ? "var(--xm-jade)" : "var(--xm-muted)" }}>
                    ● {f.name}
                  </span>{" "}
                  <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                    Lv.{f.level} · 好感 {f.favor}
                  </span>
                </div>
                <div style={{ display: "flex", gap: 5 }}>
                  {relSubTab === "friends" && f.online && (
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id={`social.friend_inspect.${f.idx}`}
                      style={{ minHeight: 28, fontSize: 11 }}
                      onClick={() => act("inspect_player", f.name, 0)}
                    >
                      档案
                    </button>
                  )}
                  <button
                    type="button"
                    className="xm-btn xm-btn-danger"
                    data-hud-id={`social.rel_del.${f.idx}`}
                    style={{ minHeight: 28, fontSize: 11 }}
                    onClick={() => {
                      if (relSubTab === "enemies") act("enemy_set", f.name, 0);
                      else if (relSubTab === "blocked") act("block_set", f.name, 0);
                      else act("friend_del", f.name);
                    }}
                  >
                    移除
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {tab === "guild" && (
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 7 }}>
          {social.inspectedGuild && (
            <div className="xm-slot-card selected" data-hud-id="guild.inspect_card">
              <div>
                <b style={{ color: "var(--xm-gold)" }}>宗门名片：{social.inspectedGuild.name}</b> · 帮主 {social.inspectedGuild.master} · 成员 {social.inspectedGuild.memberCount}
              </div>
              <div style={{ display: "flex", gap: 5 }}>
                {!social.guild.joined && (
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="guild.apply_inspected"
                    style={{ minHeight: 26, fontSize: 11 }}
                    onClick={() => act("guild_apply", social.inspectedGuild!.master)}
                  >
                    申请入帮
                  </button>
                )}
                <button
                  type="button"
                  className="xm-btn"
                  style={{ minHeight: 26, fontSize: 11 }}
                  onClick={() => act("guild_close_inspect")}
                >
                  ✕
                </button>
              </div>
            </div>
          )}

          {!social.guild.joined ? (
            <div style={{ margin: "auto", display: "flex", flexDirection: "column", gap: 8, width: 320 }}>
              <div style={{ fontSize: 13, color: "var(--xm-muted)", textAlign: "center" }}>
                尚未加入帮派，可开宗立派或输入帮主名号申请加入：
              </div>
              <input
                className="xm-input"
                data-hud-id="guild.create_input"
                placeholder="输入新帮派名号或帮主名号…"
                value={inputText}
                onInput={(e) => setInputText((e.target as HTMLInputElement).value)}
              />
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="guild.create_btn"
                  onClick={() => act("guild_create", inputText)}
                >
                  创立帮派
                </button>
                <button
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id="guild.apply_btn"
                  onClick={() => act("guild_apply", inputText)}
                >
                  申请入帮
                </button>
              </div>
            </div>
          ) : (
            <>
              <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12.5, alignItems: "center" }}>
                <span>
                  <b style={{ color: "var(--xm-gold)", fontSize: 14 }}>{social.guild.name}</b> · Lv.{social.guild.level} · 帮主：{social.guild.master}
                </span>
                <span style={{ color: "var(--xm-jade)" }}>资金 {social.guild.money} · 成员 {social.guild.memberCount}</span>
              </div>

              {/* Notices */}
              <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
                <input
                  className="xm-input"
                  data-hud-id="guild.notice_input"
                  style={{ height: 30, flex: 1, fontSize: 11.5 }}
                  placeholder="发布宗门公告或输入邀请侠客名…"
                  value={noticeText}
                  onInput={(e) => setNoticeText((e.target as HTMLInputElement).value)}
                />
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="guild.notice_pub"
                  style={{ minHeight: 30, padding: "0 8px", fontSize: 11 }}
                  onClick={() => {
                    act("guild_notice", noticeText);
                    setNoticeText("");
                  }}
                >
                  发公告
                </button>
                <button
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id="guild.invite_btn"
                  style={{ minHeight: 30, padding: "0 8px", fontSize: 11 }}
                  onClick={() => {
                    act("guild_invite", noticeText);
                    setNoticeText("");
                  }}
                >
                  邀入帮
                </button>
              </div>

              <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
                {social.guild.notices.map((n) => (
                  <div key={`n-${n.idx}`} className="xm-slot-card" style={{ minHeight: 32, background: "rgba(236,198,116,0.08)" }}>
                    <span style={{ fontSize: 11.5, color: "var(--xm-gold)" }}>📜 [{n.author}] {n.text}</span>
                    {social.guild.master === snap.hero?.name && (
                      <button
                        type="button"
                        className="xm-btn"
                        data-hud-id={`guild.notice_del.${n.idx}`}
                        style={{ minHeight: 24, padding: "0 6px", fontSize: 10.5 }}
                        onClick={() => act("guild_notice_del", "", n.idx)}
                      >
                        删
                      </button>
                    )}
                  </div>
                ))}

                {social.guild.members.map((m) => {
                  const isSelfMaster = social.guild.master === snap.hero?.name;
                  return (
                    <div key={m.idx} className="xm-slot-card" style={{ minHeight: 38 }}>
                      <span>
                        {m.online ? "🟢" : "⚪"} {m.name} ({m.rank}{m.title ? `·${m.title}` : ""}) · 贡献 {m.contrib}
                      </span>
                      {isSelfMaster && m.name !== snap.hero?.name && (
                        <div style={{ display: "flex", gap: 4 }}>
                          <button
                            type="button"
                            className="xm-btn"
                            data-hud-id={`guild.rank.${m.idx}`}
                            style={{ minHeight: 26, padding: "0 6px", fontSize: 10.5 }}
                            onClick={() => act("guild_rank", `${m.name}:长老`)}
                          >
                            任长老
                          </button>
                          <button
                            type="button"
                            className="xm-btn"
                            data-hud-id={`guild.title.${m.idx}`}
                            style={{ minHeight: 26, padding: "0 6px", fontSize: 10.5 }}
                            onClick={() => act("guild_title", `${m.name}:护法先锋`)}
                          >
                            赐封号
                          </button>
                          <button
                            type="button"
                            className="xm-btn xm-btn-danger"
                            data-hud-id={`guild.kick.${m.idx}`}
                            style={{ minHeight: 26, padding: "0 6px", fontSize: 10.5 }}
                            onClick={() => act("guild_kick", m.name)}
                          >
                            踢出
                          </button>
                        </div>
                      )}
                    </div>
                  );
                })}
              </div>
              <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="guild.donate"
                  onClick={() => act("guild_donate", "500")}
                >
                  捐献500两
                </button>
                <button
                  type="button"
                  className="xm-btn xm-btn-danger"
                  data-hud-id="guild.leave"
                  onClick={() => act("guild_leave")}
                >
                  退出帮派
                </button>
              </div>
            </>
          )}
        </div>
      )}

      {tab === "trade" && (
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 7 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <span style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>
              正在与「{social.trade.partner}」当面交易
            </span>
            <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
              <input
                className="xm-input"
                data-hud-id="trade.gold_input"
                style={{ width: 80, height: 30, fontSize: 12, padding: "0 6px" }}
                value={tradeGoldInput}
                onInput={(e) => setTradeGoldInput((e.target as HTMLInputElement).value)}
              />
              <button
                type="button"
                className="xm-btn"
                data-hud-id="trade.gold_set"
                style={{ minHeight: 30, padding: "0 8px", fontSize: 11 }}
                disabled={social.trade.mineLocked}
                onClick={() => act("trade_gold", "", Number(tradeGoldInput) || 0)}
              >
                设银两
              </button>
            </div>
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 6, flex: 1, minHeight: 0 }}>
            <div className="xm-pane xm-scroll" style={{ padding: 6 }}>
              <div style={{ fontSize: 11.5, color: "var(--xm-gold)", fontWeight: 700 }}>行囊（点选上架）</div>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                {bagItems.map((it) => (
                  <button
                    key={it.slot}
                    type="button"
                    className="xm-btn"
                    data-hud-id={`trade.add_bag.${it.slot}`}
                    style={{ minHeight: 28, fontSize: 11, justifyContent: "space-between", padding: "0 6px" }}
                    disabled={social.trade.mineLocked || it.bound}
                    onClick={() => act("trade_add", "", it.slot, -1)}
                  >
                    <span>{it.name}</span>
                    <span>×{it.qty}</span>
                  </button>
                ))}
              </div>
            </div>

            <div className="xm-pane xm-scroll" style={{ padding: 6 }}>
              <div style={{ fontSize: 12, fontWeight: 700 }}>
                我方：{social.trade.mineGold} 两 {social.trade.mineLocked ? "🔒" : ""}
              </div>
              <div style={{ fontSize: 11.5, color: "var(--xm-jade)", marginTop: 4 }}>
                {social.trade.mineItems.map((i) => `${i.name}×${i.qty}`).join("、") || "未放物品"}
              </div>
            </div>

            <div className="xm-pane xm-scroll" style={{ padding: 6 }}>
              <div style={{ fontSize: 12, fontWeight: 700 }}>
                对方：{social.trade.theirsGold} 两 {social.trade.theirsLocked ? "🔒" : ""}
              </div>
              <div style={{ fontSize: 11.5, color: "var(--xm-jade)", marginTop: 4 }}>
                {social.trade.theirsItems.map((i) => `${i.name}×${i.qty}`).join("、") || "未放物品"}
              </div>
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
            <button
              type="button"
              className="xm-btn xm-btn-danger"
              data-hud-id="trade.cancel"
              onClick={() => act("trade_cancel")}
            >
              取消交易
            </button>
            <button
              type="button"
              className="xm-btn"
              data-hud-id="trade.lock"
              onClick={() => act(social.trade.mineLocked ? "trade_unlock" : "trade_lock")}
            >
              {social.trade.mineLocked ? "解除锁定" : "锁定物品"}
            </button>
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="trade.confirm"
              disabled={!social.trade.mineLocked || !social.trade.theirsLocked}
              onClick={() => act("trade_confirm")}
            >
              确认成交
            </button>
          </div>
        </div>
      )}
    </MobileSheet>
  );
}

/* ─── 9B. 玩家摆摊市集与留言板 (VendingSheet) ─────────────────────────── */
export function VendingSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const vd = snap.vending!;
  const [tab, setTab] = useState<"seller" | "buyer" | "words">(
    vd.buyer ? "buyer" : "seller",
  );
  const [adInput, setAdInput] = useState(vd.saleAd || "奇珍异宝欢迎选购");
  const [priceInput, setPriceInput] = useState("100");
  const [wordInput, setWordInput] = useState("");
  const bagItems = (snap.bag?.items ?? []).filter((i) => !i.bound);

  useEffect(() => {
    if (vd.buyer && tab === "seller" && !vd.onSale && vd.saleItems.length === 0) {
      setTab("buyer");
    }
  }, [vd.buyer]);

  const activeSellerId = vd.buyer?.sellerId || vd.words?.sellerId || vd.selfSellerId;

  return (
    <MobileSheet
      hudId="sheet.vending"
      title="长安百货 · 摆摊市集"
      tabs={[
        { id: "seller", label: vd.onSale ? "我的摊位 (营业中)" : "我的摊位" },
        ...(vd.buyer ? [{ id: "buyer", label: `${vd.buyer.sellerName}的摊位` }] : []),
        { id: "words", label: "摊位留言板" },
      ]}
      activeTab={tab}
      onSelectTab={(id) => {
        if (id === "words") act("vending_words_open", activeSellerId);
        setTab(id as typeof tab);
      }}
      onClose={() => {
        act("vending_close");
        onClose();
      }}
    >
      {tab === "seller" && (
        <>
          <div className="xm-pane xm-scroll" style={{ width: "42%", gap: 5 }}>
            <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
              行囊物品（点击上架至摊位）
            </div>
            {bagItems.map((it) => (
              <div
                key={it.slot}
                className="xm-slot-card"
                data-hud-id={`vending.bag.${it.slot}`}
                style={{ minHeight: 38 }}
                onClick={() => !vd.onSale && act("vending_stage_bag", "", it.slot)}
              >
                <span style={{ fontSize: 12 }}>{it.name} ×{it.qty}</span>
                <span style={{ fontSize: 11, color: "var(--xm-jade)" }}>上架 ▸</span>
              </div>
            ))}
          </div>

          <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 7 }}>
            <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
              <input
                className="xm-input"
                data-hud-id="vending.ad_input"
                style={{ height: 32, flex: 1, fontSize: 12 }}
                placeholder="设置摊位招牌广告…"
                value={adInput}
                onInput={(e) => setAdInput((e.target as HTMLInputElement).value)}
              />
              <button
                type="button"
                className="xm-btn"
                data-hud-id="vending.ad_set"
                style={{ minHeight: 32, fontSize: 11.5 }}
                onClick={() => act("vending_set_ad", adInput)}
              >
                设招牌
              </button>
              <input
                className="xm-input"
                data-hud-id="vending.price_input"
                style={{ height: 32, width: 72, fontSize: 12 }}
                value={priceInput}
                onInput={(e) => setPriceInput((e.target as HTMLInputElement).value)}
              />
            </div>

            <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
              {vd.saleItems.length === 0 ? (
                <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
                  请从左侧点选未绑定物品上架并标价
                </div>
              ) : (
                vd.saleItems.map((it) => (
                  <div key={it.slot} className="xm-slot-card" style={{ minHeight: 40 }}>
                    <div>
                      <span style={{ fontWeight: 700, fontSize: 12.5 }}>{it.name} ×{it.qty}</span>
                      <span style={{ color: "var(--xm-gold)", fontSize: 11.5, marginLeft: 8 }}>
                        单价：{it.salePrice} 两
                      </span>
                    </div>
                    {!vd.onSale && (
                      <div style={{ display: "flex", gap: 4 }}>
                        <button
                          type="button"
                          className="xm-btn xm-btn-gold"
                          data-hud-id={`vending.set_price.${it.slot}`}
                          style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
                          onClick={() => act("vending_set_price", "", it.slot, Number(priceInput) || 100)}
                        >
                          标价
                        </button>
                        <button
                          type="button"
                          className="xm-btn"
                          data-hud-id={`vending.unstage.${it.slot}`}
                          style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
                          onClick={() => act("vending_unstage", "", it.slot)}
                        >
                          下架
                        </button>
                      </div>
                    )}
                  </div>
                ))
              )}
            </div>

            <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
              <button
                type="button"
                className={`xm-btn ${vd.onSale ? "xm-btn-danger" : "xm-btn-gold"}`}
                data-hud-id="vending.toggle"
                style={{ minHeight: 38, padding: "0 18px" }}
                onClick={() => act("vending_toggle")}
              >
                {vd.onSale ? "■ 收摊歇业" : "🏮 开始摆摊"}
              </button>
            </div>
          </div>
        </>
      )}

      {tab === "buyer" && vd.buyer && (
        <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 6 }}>
          <div style={{ fontSize: 13, color: "var(--xm-gold)", fontWeight: 700 }}>
            🏮 {vd.buyer.sellerName}：{vd.buyer.ad || "欢迎光临"}
          </div>
          {vd.buyer.listings.map((l) => (
            <div key={l.slot} className="xm-slot-card" style={{ minHeight: 44 }}>
              <div>
                <div style={{ fontSize: 13, fontWeight: 700 }}>{l.item.name} ×{l.item.qty}</div>
                <div style={{ fontSize: 11.5, color: "var(--xm-gold)" }}>单价：{l.price} 银两</div>
              </div>
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id={`vending.buy.${l.slot}`}
                onClick={() => act("vending_buy", vd.buyer!.sellerId, l.slot, 1)}
              >
                购买1件
              </button>
            </div>
          ))}
        </div>
      )}

      {tab === "words" && (
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
          <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 5 }}>
            {(vd.words?.rows ?? []).length === 0 ? (
              <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>暂无摊位留言</div>
            ) : (
              (vd.words?.rows ?? []).map((w) => (
                <div key={w.idx} className="xm-slot-card" style={{ minHeight: 36 }}>
                  <span style={{ fontSize: 12 }}>
                    <b style={{ color: "var(--xm-jade)" }}>{w.author}</b>：{w.word}
                  </span>
                  {activeSellerId === vd.selfSellerId && (
                    <button
                      type="button"
                      className="xm-btn xm-btn-danger"
                      data-hud-id={`vending.word_del.${w.idx}`}
                      style={{ minHeight: 24, padding: "0 6px", fontSize: 10.5 }}
                      onClick={() => act("vending_word_del", activeSellerId, w.idx)}
                    >
                      删除
                    </button>
                  )}
                </div>
              ))
            )}
          </div>
          <div style={{ display: "flex", gap: 6 }}>
            <input
              className="xm-input"
              data-hud-id="vending.word_input"
              style={{ height: 34, flex: 1 }}
              placeholder="给摊主留言…"
              value={wordInput}
              onInput={(e) => setWordInput((e.target as HTMLInputElement).value)}
            />
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="vending.word_post"
              style={{ minHeight: 34 }}
              onClick={() => {
                act("vending_word_post", `${activeSellerId}:${wordInput}`);
                setWordInput("");
              }}
            >
              发布留言
            </button>
          </div>
        </div>
      )}
    </MobileSheet>
  );
}

/* ─── 10. 日常福利 / 邮箱 / 助手 / 排行 / 日志 / 设置 / 全局弹窗 ────────── */
export function UtilitySheet({
  kind,
  snap,
  onClose,
}: {
  kind: "activity" | "mail" | "assistant" | "ranking" | "log" | "settings";
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const [asstTab, setAsstTab] = useState<
    "basic" | "skills" | "filters" | "med" | "items" | "tasks" | "stats"
  >("basic");
  const [asstChatText, setAsstChatText] = useState("组队刷怪求同伴！");
  const [filterDrafts, setFilterDrafts] = useState<{
    combat?: string;
    pickup?: string;
    gather?: string;
    mine?: string;
  }>({});

  if (kind === "activity") {
    const actData = snap.activity!;
    const curTab = actData.activeTab || "daily";
    const chests = actData.chests ?? [0, 1, 2, 3, 4].map((t) => ({
      tier: t,
      pointsRequired: (t + 1) * 20,
      claimed: false,
      claimable: actData.points >= (t + 1) * 20,
      contents: "",
    }));
    const wf = actData.welfare;
    const wk = actData.weekly;
    const dg = actData.dungeon;
    const guides = actData.guides ?? [];
    const selGuideIdx = Math.min(actData.guideEntry ?? 0, Math.max(0, guides.length - 1));
    const selGuide = guides[selGuideIdx] ?? null;
    const trialCards = [
      {
        idx: 0,
        title: "灵兽谷 · 宠物资质试炼",
        subtitle: "产出：兽魂石 · 灵泉露 · 宠物经验丹（每日2次）",
      },
      {
        idx: 1,
        title: "御风台 · 坐骑升阶竞速",
        subtitle: "产出：坐骑灵羽 · 无瑕升级宝石（每日2次）",
      },
    ];
    const diffLabels = ["普通", "困难", "噩梦"];

    return (
      <MobileSheet
        hudId="sheet.activity"
        title="仙途活动 · 日常历练"
        tabs={[
          { id: "daily", label: "今日日常" },
          { id: "welfare", label: "福利签到" },
          { id: "weekly", label: "周常赛季" },
          { id: "dungeon", label: "秘境试炼" },
          { id: "calendar", label: "活动日历" },
          { id: "guide", label: "玩法指南" },
        ]}
        activeTab={curTab}
        onSelectTab={(id) => act("activity_tab", id)}
        headerRight={
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <span className="xm-buff-chip">
              活跃：{actData.points}/{actData.pointsCap}
            </span>
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="activity.signin"
              style={{ minHeight: 30, fontSize: 11.5 }}
              onClick={() => act("welfare_signin")}
            >
              {actData.unsignedToday ? "✦ 每日签到" : "✓ 已签到"}
            </button>
          </div>
        }
        onClose={onClose}
      >
        {curTab === "guide" ? (
          <>
            <div className="xm-pane xm-scroll" style={{ width: "30%", gap: 5 }}>
              {guides.map((g) => (
                <div
                  key={g.idx}
                  className={`xm-slot-card ${g.idx === selGuideIdx ? "selected" : ""}`}
                  data-hud-id={`activity.guide.${g.idx}`}
                  style={{ minHeight: 40, flexDirection: "column", alignItems: "flex-start", gap: 2 }}
                  onClick={() => act("activity_guide_select", "", g.idx)}
                >
                  <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--xm-gold)" }}>
                    📖 {g.title}
                  </span>
                  {g.summary && (
                    <span style={{ fontSize: 10.5, color: "var(--xm-muted)" }}>{g.summary}</span>
                  )}
                </div>
              ))}
            </div>
            <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 8 }}>
              {selGuide ? (
                <>
                  <div style={{ fontSize: 14, fontWeight: 800, color: "var(--xm-gold)" }}>
                    {selGuide.title}
                  </div>
                  {(selGuide.sections ?? []).map((sec, si) => (
                    <div
                      key={si}
                      style={{
                        background: "rgba(255,255,255,0.03)",
                        padding: 8,
                        borderRadius: 8,
                        display: "flex",
                        flexDirection: "column",
                        gap: 3,
                      }}
                    >
                      <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-jade)" }}>
                        {sec.heading}
                      </div>
                      {sec.lines.map((ln, li) => (
                        <div key={li} style={{ fontSize: 11.5, lineHeight: 1.45, color: "var(--xm-text)" }}>
                          {ln}
                        </div>
                      ))}
                    </div>
                  ))}
                </>
              ) : (
                <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>暂无指南</div>
              )}
            </div>
          </>
        ) : (
          <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 8 }}>
            {actData.notice && (
              <div style={{ fontSize: 12, color: "var(--xm-gold)", fontWeight: 700 }}>
                {actData.notice}
              </div>
            )}

            {curTab === "daily" && (
              <>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  {chests.map((ch) => (
                    <button
                      key={ch.tier}
                      type="button"
                      className={`xm-btn ${ch.claimable ? "xm-btn-gold" : ""}`}
                      data-hud-id={`activity.chest.${ch.tier}`}
                      style={{ minHeight: 32, fontSize: 11 }}
                      onClick={() => act("welfare_chest", "", ch.tier)}
                    >
                      🎁 {ch.pointsRequired}活跃{" "}
                      {ch.claimed ? "(已领)" : ch.claimable ? "(可领)" : ""}
                    </button>
                  ))}
                </div>

                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span style={{ fontSize: 12.5, fontWeight: 700, color: "var(--xm-gold)" }}>
                    每日委托 · 每项 +10 活跃（产属性宝石）
                  </span>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="activity.accept_commissions"
                    style={{ minHeight: 30, fontSize: 11.5 }}
                    onClick={() => {
                      act("activity_ambassador", "afk");
                      onClose();
                    }}
                  >
                    接取今日委托 ▸
                  </button>
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 6 }}>
                  {actData.commissions.length === 0 ? (
                    <div style={{ color: "var(--xm-muted)", fontSize: 12 }}>今日委托待刷新</div>
                  ) : (
                    actData.commissions.map((c) => (
                      <div
                        key={c.idx}
                        className="xm-slot-card"
                        style={{ flexDirection: "column", alignItems: "stretch", gap: 4, padding: 8 }}
                      >
                        <div style={{ display: "flex", justifyContent: "space-between", fontSize: 11.5 }}>
                          <b style={{ color: c.isGather ? "var(--xm-jade)" : "var(--xm-gold)" }}>
                            [{c.isGather ? "采集" : "清剿"}] {c.target}
                          </b>
                          <span>
                            {c.progress}/{c.required}
                          </span>
                        </div>
                        <div style={{ fontSize: 10.5, color: "var(--xm-muted)" }}>
                          {c.map} · {c.reward}
                        </div>
                        {c.completed ? (
                          <span style={{ fontSize: 11, color: "var(--xm-jade)", fontWeight: 700 }}>
                            ✓ 已完成
                          </span>
                        ) : !c.accepted ? (
                          <button
                            type="button"
                            className="xm-btn xm-btn-gold"
                            data-hud-id={`activity.commission.accept.${c.idx}`}
                            style={{ minHeight: 28, fontSize: 11 }}
                            onClick={() => {
                              act("activity_ambassador", "daily");
                              onClose();
                            }}
                          >
                            接取委托
                          </button>
                        ) : (
                          <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>进行中</span>
                        )}
                      </div>
                    ))
                  )}
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1.2fr 1fr", gap: 8 }}>
                  <div
                    style={{
                      background: "rgba(255,255,255,0.03)",
                      borderRadius: 9,
                      padding: 8,
                      display: "flex",
                      flexDirection: "column",
                      gap: 5,
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      <span style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
                        活动专项任务
                      </span>
                      <button
                        type="button"
                        className="xm-btn"
                        data-hud-id="activity.more_offers"
                        style={{ minHeight: 26, fontSize: 11, padding: "0 8px" }}
                        onClick={() => {
                          act("activity_ambassador", "daily");
                          onClose();
                        }}
                      >
                        接取更多
                      </button>
                    </div>
                    {actData.quests.length === 0 ? (
                      <div style={{ fontSize: 11.5, color: "var(--xm-muted)" }}>
                        暂无进行中的专项活动任务
                      </div>
                    ) : (
                      actData.quests.map((q, qi) => (
                        <div
                          key={q.id}
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                            fontSize: 11.5,
                            gap: 6,
                          }}
                        >
                          <span>
                            {q.title} ({q.progress}/{q.required})
                          </span>
                          {q.completed ? (
                            <span style={{ color: "var(--xm-jade)" }}>已达标</span>
                          ) : (
                            <button
                              type="button"
                              className="xm-btn xm-btn-danger"
                              data-hud-id={`activity.quest.abandon.${qi}`}
                              style={{ minHeight: 24, fontSize: 10.5, padding: "0 6px" }}
                              onClick={() => act("activity_abandon", q.id, q.revision ?? 0)}
                            >
                              放弃
                            </button>
                          )}
                        </div>
                      ))
                    )}
                  </div>

                  <div
                    style={{
                      background: "rgba(255,255,255,0.03)",
                      borderRadius: 9,
                      padding: 8,
                      display: "flex",
                      flexDirection: "column",
                      justifyContent: "space-between",
                      gap: 6,
                    }}
                  >
                    <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
                      循环任务与离线挂机
                    </div>
                    <div style={{ fontSize: 11.5, color: "var(--xm-muted)" }}>
                      今日循环：{actData.cycleDone ?? 0} / {actData.cycleMax ?? 10}（每环 +5 活跃）
                    </div>
                    <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                      <button
                        type="button"
                        className={`xm-btn ${actData.offlineEnabled ? "xm-btn-jade" : ""}`}
                        data-hud-id="activity.toggle_offline"
                        style={{ minHeight: 28, fontSize: 11 }}
                        onClick={() => act("activity_toggle_offline")}
                      >
                        {actData.offlineEnabled ? "☑ 离线挂机·已开" : "☐ 离线挂机·已关"}
                      </button>
                      <button
                        type="button"
                        className="xm-btn"
                        data-hud-id="activity.nav_cycle"
                        style={{ minHeight: 28, fontSize: 11 }}
                        onClick={() => {
                          const npc = (snap.minimap?.npcs ?? []).find((n) => n.name === "钟步庭");
                          if (npc) act("auto_find_npc", "钟步庭", npc.x, npc.y);
                          onClose();
                        }}
                      >
                        🧭 寻路钟步庭
                      </button>
                    </div>
                  </div>
                </div>
              </>
            )}

            {curTab === "welfare" && (
              <>
                <div className="xm-slot-card" style={{ minHeight: 46 }}>
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>
                      每月签到 · 本月已签 {wf?.signedCount ?? 0} 天
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                      {wf?.signDailyContents || "每日签到可得仙币与元神，累签解锁洗练石与元宝"}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="activity.welfare.signin"
                    disabled={Boolean(wf?.signedToday)}
                    onClick={() => act("welfare_signin")}
                  >
                    {wf?.signedToday ? "今日已签 ✓" : "立即签到"}
                  </button>
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 6 }}>
                  {(wf?.milestones ?? []).map((m) => (
                    <div
                      key={m.days}
                      className={`xm-slot-card ${m.reached ? "selected" : ""}`}
                      style={{ flexDirection: "column", alignItems: "flex-start", gap: 3 }}
                    >
                      <span style={{ fontSize: 12, fontWeight: 700 }}>
                        累签 {m.days} 天 {m.reached ? "✓" : ""}
                      </span>
                      <span style={{ fontSize: 10.5, color: "var(--xm-muted)" }}>
                        {m.contents || "元宝与洗练石"}
                      </span>
                    </div>
                  ))}
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "repeat(10, 1fr)", gap: 4 }}>
                  {Array.from({ length: wf?.signMonthDays ?? 30 }, (_, idx) => {
                    const day = idx + 1;
                    const signed = Boolean((wf?.signMask ?? 0) & (1 << idx));
                    const isToday = day === (wf?.signToday ?? 0);
                    return (
                      <button
                        key={day}
                        type="button"
                        className={`xm-btn ${signed ? "xm-btn-jade" : isToday ? "xm-btn-gold" : ""}`}
                        data-hud-id={`activity.sign_day.${day}`}
                        style={{ minHeight: 30, padding: 0, fontSize: 11 }}
                        onClick={() => isToday && !signed && act("welfare_signin")}
                      >
                        {day}
                        {signed ? "✓" : isToday ? "今" : ""}
                      </button>
                    );
                  })}
                </div>

                <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                  本周活动元宝：{wf?.weekItemGold ?? 0}/{wf?.weekItemGoldCap ?? 500} · 账号领奖角色：
                  {wf?.accountClaimers ?? 0}/{wf?.accountClaimersMax ?? 2}
                  {wf?.atLevelCap ? ` · 满级经验自动转化元神 (${wf.expPerNumen}经验/点)` : ""}
                </div>
              </>
            )}

            {curTab === "weekly" && (
              <>
                <div style={{ fontSize: 12.5, fontWeight: 700, color: "var(--xm-gold)" }}>
                  本周活跃度：{wk?.weekPoints ?? 0} / 700（每周一 00:00 重置）
                </div>
                <div style={{ display: "flex", gap: 8, flexWrap: "wrap" }}>
                  {(wk?.chests ?? [0, 1, 2].map((t) => ({
                    tier: t,
                    pointsRequired: [300, 500, 700][t],
                    claimed: false,
                    claimable: false,
                    contents: "",
                  }))).map((ch) => (
                    <button
                      key={ch.tier}
                      type="button"
                      className={`xm-btn ${ch.claimable ? "xm-btn-gold" : ""}`}
                      data-hud-id={`activity.weekly.${ch.tier}`}
                      onClick={() => act("welfare_weekly_chest", "", ch.tier)}
                    >
                      🏆 {ch.pointsRequired}周宝箱{" "}
                      {ch.claimed ? "(已领)" : ch.claimable ? "(可领)" : ""}
                    </button>
                  ))}
                </div>

                <div className="xm-slot-card" style={{ minHeight: 46 }}>
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>
                      {wk?.seasonName ?? "第一赛季"} · 免费仙途战令 Lv.{wk?.seasonLevel ?? 0}/
                      {wk?.seasonLevelMax ?? 50}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                      里程碑产出：升级宝石 · 神器碎片 · 强化保护 · 专属称号
                    </div>
                  </div>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="activity.season_claim_all"
                    disabled={(wk?.claimableSeasonLevels ?? 0) === 0}
                    onClick={() => act("activity_season_claim_all")}
                  >
                    {(wk?.claimableSeasonLevels ?? 0) > 0
                      ? `一键领取(${wk!.claimableSeasonLevels})`
                      : "暂无待领"}
                  </button>
                </div>

                {(wk?.achievements ?? []).map((a) => (
                  <div key={a.id} className="xm-slot-card" style={{ minHeight: 40 }}>
                    <div>
                      <div style={{ fontSize: 12.5, fontWeight: 700 }}>
                        {a.name} ({a.progress}/{a.target})
                      </div>
                      <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                        {a.desc} · 奖励：{a.contents}
                      </div>
                    </div>
                    {a.achieved && !a.claimed ? (
                      <button
                        type="button"
                        className="xm-btn xm-btn-gold"
                        data-hud-id={`activity.achievement.${a.id}`}
                        onClick={() => act("activity_achievement_claim", a.id)}
                      >
                        领取
                      </button>
                    ) : (
                      <span style={{ fontSize: 11, color: a.claimed ? "var(--xm-jade)" : "var(--xm-muted)" }}>
                        {a.claimed ? "已领取" : "进行中"}
                      </span>
                    )}
                  </div>
                ))}
              </>
            )}

            {curTab === "dungeon" && (
              <>
                <div className="xm-slot-card" style={{ minHeight: 54 }}>
                  <div>
                    <div style={{ fontSize: 13.5, fontWeight: 800, color: "var(--xm-gold)" }}>
                      🏯 通天塔 · 周常爬塔挑战
                      {dg?.towerTopFloor ? `（共 ${dg.towerTopFloor} 层）` : ""}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-jade)", marginTop: 2 }}>
                      核心产出：洗练石 · 升级宝石 · 神器碎片（10/20/30层）· 每日首层 +10 活跃
                    </div>
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id="activity.spirit_exchange"
                      onClick={() => {
                        act("activity_ambassador", "spirit");
                        onClose();
                      }}
                    >
                      灵兽使者兑换
                    </button>
                    <button
                      type="button"
                      className="xm-btn xm-btn-gold"
                      data-hud-id="activity.tower_enter"
                      onClick={() => {
                        act("activity_ambassador", "tower");
                        onClose();
                      }}
                    >
                      入塔 / 扫荡 ▸
                    </button>
                  </div>
                </div>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
                  {trialCards.map((tc) => {
                    const selDiff = dg?.trialDifficulty?.[tc.idx] ?? 0;
                    const sReward = dg?.trials?.[tc.idx]?.topGradeContents || "";
                    return (
                      <div
                        key={tc.idx}
                        style={{
                          background: "rgba(255,255,255,0.03)",
                          border: "1px solid rgba(236,198,116,0.22)",
                          borderRadius: 10,
                          padding: 10,
                          display: "flex",
                          flexDirection: "column",
                          gap: 6,
                        }}
                      >
                        <div style={{ fontSize: 13, fontWeight: 800, color: "var(--xm-gold)" }}>
                          {tc.title}
                        </div>
                        <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>{tc.subtitle}</div>
                        <div style={{ display: "flex", gap: 5 }}>
                          {diffLabels.map((dl, di) => (
                            <button
                              key={di}
                              type="button"
                              className={`xm-btn ${selDiff === di ? "xm-btn-gold" : ""}`}
                              data-hud-id={`activity.trial.${tc.idx}.diff.${di}`}
                              style={{ flex: 1, minHeight: 28, fontSize: 11 }}
                              onClick={() => act("activity_trial_diff", "", tc.idx, di)}
                            >
                              {dl}
                            </button>
                          ))}
                        </div>
                        {sReward && (
                          <div style={{ fontSize: 11, color: "var(--xm-jade)" }}>
                            S级奖励：{sReward}
                          </div>
                        )}
                        <button
                          type="button"
                          className="xm-btn xm-btn-gold"
                          data-hud-id={`activity.trial.${tc.idx}.enter`}
                          style={{ minHeight: 32 }}
                          onClick={() => {
                            act("activity_trial_enter", "", tc.idx);
                            onClose();
                          }}
                        >
                          进入挑战（{diffLabels[selDiff] ?? "普通"}）
                        </button>
                      </div>
                    );
                  })}
                </div>
              </>
            )}

            {curTab === "calendar" && (
              <>
                <div style={{ fontSize: 12.5, fontWeight: 700, color: "var(--xm-gold)" }}>
                  今日定时活动时间轴
                </div>
                {(actData.calendar ?? []).length === 0 ? (
                  <div style={{ fontSize: 12, color: "var(--xm-muted)" }}>正在同步活动日程…</div>
                ) : (
                  (actData.calendar ?? []).map((ev, idx) => (
                    <div key={idx} className="xm-slot-card" style={{ minHeight: 40 }}>
                      <div>
                        <span style={{ fontWeight: 700, fontSize: 12.5, color: "var(--xm-gold)" }}>
                          {ev.hours} · {ev.name}
                        </span>
                        <span style={{ fontSize: 11.5, color: "var(--xm-muted)", marginLeft: 8 }}>
                          地点：{ev.place}
                        </span>
                      </div>
                      <span
                        style={{
                          fontSize: 11.5,
                          color: ev.statusLabel === "进行中" ? "var(--xm-jade)" : "var(--xm-muted)",
                          fontWeight: 700,
                        }}
                      >
                        {ev.statusLabel}
                      </span>
                    </div>
                  ))
                )}
              </>
            )}
          </div>
        )}
      </MobileSheet>
    );
  }

  if (kind === "mail") {
    const mb = snap.mailbox!;
    return (
      <MobileSheet
        hudId="sheet.mail"
        title="飞鸽传书 · 邮箱"
        headerRight={
          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="mail.claim_all"
              style={{ minHeight: 30, fontSize: 11.5 }}
              disabled={!mb.canClaimAll}
              onClick={() => act("mail_claim_all")}
            >
              一键领取
            </button>
            <button
              type="button"
              className="xm-btn"
              data-hud-id="mail.del_read"
              style={{ minHeight: 30, fontSize: 11.5 }}
              disabled={!mb.canDeleteRead}
              onClick={() => act("mail_del_read")}
            >
              清理已读
            </button>
          </div>
        }
        onClose={onClose}
      >
        <div className="xm-pane xm-scroll" style={{ width: "42%", gap: 5 }}>
          {mb.rows.length === 0 ? (
            <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>暂无信件</div>
          ) : (
            mb.rows.map((r) => (
              <div
                key={r.id}
                className={`xm-slot-card ${r.selected ? "selected" : ""}`}
                data-hud-id={`mail.row.${r.id}`}
                style={{ minHeight: 44 }}
                onClick={() => act("mail_select", String(r.id))}
              >
                <div>
                  <div style={{ fontSize: 12.5, fontWeight: 700 }}>{r.title}</div>
                  <div style={{ fontSize: 10.5, color: "var(--xm-muted)" }}>{r.time}</div>
                </div>
                {r.claimable && <span style={{ color: "var(--xm-gold)", fontSize: 12 }}>🎁</span>}
              </div>
            ))
          )}
        </div>
        <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
          {mb.detail ? (
            <>
              <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
                <div style={{ fontSize: 14, fontWeight: 800, color: "var(--xm-gold)" }}>{mb.detail.title}</div>
                <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
                  发件人：{mb.detail.sender} · {mb.detail.time}
                </div>
                <div style={{ fontSize: 12.5, lineHeight: 1.5 }}>{mb.detail.body}</div>
                <div style={{ display: "flex", flexWrap: "wrap", gap: 5 }}>
                  {mb.detail.rewards.map((rw, idx) => (
                    <span key={idx} className="xm-buff-chip">{rw}</span>
                  ))}
                </div>
              </div>
              {mb.detail.claimable && (
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="mail.claim"
                  onClick={() => act("mail_claim", String(mb.detail!.id))}
                >
                  领取附件奖励
                </button>
              )}
            </>
          ) : (
            <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>请选择左侧信件阅读</div>
          )}
        </div>
      </MobileSheet>
    );
  }

  if (kind === "assistant") {
    const asst = snap.assistant!;
    const exKind = asst.exchangeKind ?? 0;
    const learnDisc = asst.learningDiscipline ?? 0;
    const runChecked = Boolean(asst.runCheckboxChecked);

    return (
      <MobileSheet
        hudId="sheet.assistant"
        title="仙侣内丹助手"
        tabs={[
          { id: "basic", label: "基础" },
          { id: "skills", label: "武学" },
          { id: "filters", label: "过滤" },
          { id: "med", label: "吃药" },
          { id: "items", label: "物品" },
          { id: "tasks", label: "任务" },
          { id: "stats", label: "统计" },
        ]}
        activeTab={asstTab}
        onSelectTab={(id) => setAsstTab(id as typeof asstTab)}
        headerRight={
          <div style={{ display: "flex", gap: 5, alignItems: "center" }}>
            <button
              type="button"
              className={`xm-btn ${asst.dirty ? "xm-btn-gold" : ""}`}
              data-hud-id="assistant.header_apply"
              style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
              disabled={Boolean(asst.saving)}
              onClick={() => act("assistant_apply")}
            >
              {asst.saving ? "保存中" : asst.dirty ? "💾 保存" : "✓ 已存"}
            </button>
            <button
              type="button"
              className={`xm-btn ${runChecked ? "xm-btn-jade" : ""}`}
              data-hud-id="assistant.run_check"
              style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
              onClick={() => {
                if (asst.dirty && !asst.saving) act("assistant_apply");
                act("assistant_run", "", runChecked ? 0 : 1);
              }}
            >
              {runChecked ? "☑ 勾选" : "☐ 勾选"}
            </button>
            <button
              type="button"
              className={`xm-btn ${asst.running ? "xm-btn-danger" : "xm-btn-gold"}`}
              data-hud-id="assistant.toggle_run"
              style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
              onClick={() => {
                if (asst.dirty && !asst.saving) act("assistant_apply");
                act("autoplay");
              }}
            >
              {asst.running ? "■ 停止" : "▶ 启动"}
            </button>
          </div>
        }
        onClose={() => {
          if (asst.dirty && !asst.saving) act("assistant_apply");
          onClose();
        }}
      >
        <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 8 }}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: 12, color: "var(--xm-jade)" }}>
            <span>
              状态：{asst.running ? `运行中 (${asst.phase}) · 击败 ${asst.statsKills ?? asst.kills}` : "待命"}
              {asst.exchanging ? " · 正在自动兑换奖励" : ""}
            </span>
            {asst.feedback && <span style={{ color: "var(--xm-gold)" }}>{asst.feedback}</span>}
          </div>

          {asstTab === "basic" && (
            <>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 6 }}>
                {[
                  ["attack", "自动战斗", asst.autoAttack],
                  ["pickup", "自动拾取", asst.autoPickup],
                  ["eat", "自动服药", asst.autoEat],
                  ["sit", "空闲打坐", asst.autoSit],
                  ["gather", "自动采集", asst.autoGather],
                  ["dig", "自动挖矿", asst.autoDig],
                  ["peel", "自动剥取", asst.autoPeel],
                  ["escape", "遇敌逃跑", Boolean(asst.autoEscape)],
                ].map(([key, label, on]) => (
                  <div
                    key={key as string}
                    className={`xm-slot-card ${on ? "selected" : ""}`}
                    data-hud-id={`assistant.opt.${key as string}`}
                    style={{ minHeight: 34, fontSize: 11.5 }}
                    onClick={() => act("assistant_opt", key as string)}
                  >
                    <span>{on ? "☑" : "☐"} {label}</span>
                  </div>
                ))}
                {[
                  ["team", "自动组队", Boolean(asst.autoTeam)],
                  ["repair", "自动修理", Boolean(asst.autoRepair)],
                  ["identify", "自动鉴定", Boolean(asst.autoIdentify)],
                  ["package", "自动开包", Boolean(asst.autoOpenPackage)],
                ].map(([key, label, on]) => (
                  <div
                    key={key as string}
                    className={`xm-slot-card ${on ? "selected" : ""}`}
                    data-hud-id={`assistant.basic.${key as string}`}
                    style={{ minHeight: 34, fontSize: 11.5 }}
                    onClick={() => act("assistant_basic", key as string, on ? 0 : 1)}
                  >
                    <span>{on ? "☑" : "☐"} {label}</span>
                  </div>
                ))}
              </div>

              {/* 兑换助手（自动兑换谪仙露 / 自动兑换魔魄 / 自动兑换试炼石） */}
              <div
                style={{
                  background: "rgba(255,255,255,0.03)",
                  border: "1px solid rgba(236,198,116,0.25)",
                  borderRadius: 9,
                  padding: 8,
                  display: "flex",
                  flexDirection: "column",
                  gap: 6,
                }}
              >
                <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
                  🎁 兑换助手（杭州城藏仙 / 试炼仙子自动跑腿换奖）
                </div>
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                  {[
                    [0, "自动兑换谪仙露"],
                    [1, "自动兑换魔魄"],
                    [2, "自动兑换试炼石"],
                  ].map(([k, label]) => (
                    <button
                      key={k as number}
                      type="button"
                      className={`xm-btn ${exKind === k ? "xm-btn-gold" : ""}`}
                      data-hud-id={`assistant.exchange.kind.${k as number}`}
                      style={{ minHeight: 30, fontSize: 11.5 }}
                      onClick={() => act("assistant_exchange_select", "", k as number)}
                    >
                      {label as string}
                    </button>
                  ))}
                  <button
                    type="button"
                    className="xm-btn xm-btn-jade"
                    data-hud-id="assistant.exchange.start"
                    style={{ minHeight: 30, fontSize: 11.5 }}
                    onClick={() => act("assistant_exchange", "", exKind)}
                  >
                    ▶ 开始兑换
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-danger"
                    data-hud-id="assistant.exchange.stop"
                    style={{ minHeight: 30, fontSize: 11.5 }}
                    onClick={() => act("assistant_exchange", "", -1)}
                  >
                    ■ 停止兑换
                  </button>
                </div>
              </div>

              {/* 学习助手与快捷配置 */}
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                <span style={{ fontSize: 11.5, color: "var(--xm-muted)" }}>学习助手：</span>
                {[
                  [0, "释家"],
                  [1, "儒家"],
                  [2, "道家"],
                  [3, "生活"],
                ].map(([d, label]) => (
                  <button
                    key={d as number}
                    type="button"
                    className={`xm-btn ${learnDisc === d ? "xm-btn-gold" : ""}`}
                    data-hud-id={`assistant.learn.${d as number}`}
                    style={{ minHeight: 28, fontSize: 11 }}
                    onClick={() => act("assistant_learn", "", d as number)}
                  >
                    {label as string}
                  </button>
                ))}
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="assistant.skill_enable_0"
                  style={{ minHeight: 28, fontSize: 11 }}
                  onClick={() => act("assistant_skill_cfg", "attack:enable", 0, 1)}
                >
                  启用F1自动轮放
                </button>
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="assistant.apply"
                  style={{ minHeight: 28, fontSize: 11 }}
                  onClick={() => act("assistant_apply")}
                >
                  应用设置
                </button>
              </div>
            </>
          )}

          {asstTab === "skills" && (
            <div style={{ display: "grid", gridTemplateColumns: "1.2fr 1fr", gap: 8 }}>
              <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
                  攻击技能轮放（F1–F6）
                </div>
                {(asst.attackSkills ?? []).map((row) => (
                  <div key={row.idx} className="xm-slot-card" style={{ minHeight: 36, gap: 6 }}>
                    <button
                      type="button"
                      className={`xm-btn ${row.enabled ? "xm-btn-gold" : ""}`}
                      data-hud-id={`assistant.skill.attack.${row.idx}.toggle`}
                      style={{ minHeight: 26, fontSize: 11 }}
                      onClick={() =>
                        act("assistant_skill_cfg", "attack:enable", row.idx, row.enabled ? 0 : 1)
                      }
                    >
                      {row.enabled ? "☑" : "☐"} 攻{row.idx + 1} ({row.label})
                    </button>
                    <div style={{ display: "flex", gap: 4 }}>
                      {[1, 3, 5].map((sec) => (
                        <button
                          key={sec}
                          type="button"
                          className={`xm-btn ${row.intervalSec === sec ? "xm-btn-jade" : ""}`}
                          data-hud-id={`assistant.skill.attack.${row.idx}.sec.${sec}`}
                          style={{ minHeight: 24, padding: "0 6px", fontSize: 10.5 }}
                          onClick={() => act("assistant_skill_cfg", "attack:interval", row.idx, sec)}
                        >
                          {sec}秒
                        </button>
                      ))}
                    </div>
                  </div>
                ))}
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-jade)" }}>
                  辅助增益技能（F7–F10）
                </div>
                {(asst.supportSkills ?? []).map((row) => (
                  <div key={row.idx} className="xm-slot-card" style={{ minHeight: 36, gap: 6 }}>
                    <button
                      type="button"
                      className={`xm-btn ${row.enabled ? "xm-btn-jade" : ""}`}
                      data-hud-id={`assistant.skill.support.${row.idx}.toggle`}
                      style={{ minHeight: 26, fontSize: 11 }}
                      onClick={() =>
                        act("assistant_skill_cfg", "support:enable", row.idx, row.enabled ? 0 : 1)
                      }
                    >
                      {row.enabled ? "☑" : "☐"} 辅{row.idx + 1} ({row.label})
                    </button>
                    <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>{row.intervalSec}秒</span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {asstTab === "filters" && (
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              {(
                [
                  ["combat", "打怪过滤（只打指定怪物，每行一个）"],
                  ["pickup", "拾取过滤（只捡指定物品，每行一个）"],
                  ["gather", "采集过滤（只采指定药材，每行一个）"],
                  ["mine", "挖矿过滤（只挖指定矿石，每行一个）"],
                ] as const
              ).map(([fkey, title]) => {
                const cur = asst.filters?.[fkey] ?? { enabled: false, text: "" };
                const draft = filterDrafts[fkey] ?? cur.text;
                return (
                  <div
                    key={fkey}
                    style={{
                      background: "rgba(255,255,255,0.03)",
                      borderRadius: 9,
                      padding: 8,
                      display: "flex",
                      flexDirection: "column",
                      gap: 5,
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                      <span style={{ fontSize: 11.5, fontWeight: 700, color: "var(--xm-gold)" }}>
                        {title}
                      </span>
                      <button
                        type="button"
                        className={`xm-btn ${cur.enabled ? "xm-btn-gold" : ""}`}
                        data-hud-id={`assistant.filter.${fkey}.toggle`}
                        style={{ minHeight: 26, fontSize: 11, padding: "0 8px" }}
                        onClick={() =>
                          act("assistant_filter_cfg", `${fkey}:${draft}`, cur.enabled ? 0 : 1)
                        }
                      >
                        {cur.enabled ? "☑ 已启用" : "☐ 未启用"}
                      </button>
                    </div>
                    <textarea
                      className="xm-input"
                      data-hud-id={`assistant.filter.${fkey}.input`}
                      style={{ height: 54, fontSize: 11.5, padding: 6, resize: "none" }}
                      placeholder="输入名称（每行一个）…"
                      value={draft}
                      onInput={(e) =>
                        setFilterDrafts((prev) => ({
                          ...prev,
                          [fkey]: (e.target as HTMLTextAreaElement).value,
                        }))
                      }
                    />
                    <button
                      type="button"
                      className="xm-btn xm-btn-jade"
                      data-hud-id={`assistant.filter.${fkey}.apply`}
                      style={{ minHeight: 26, fontSize: 11 }}
                      onClick={() => act("assistant_filter_cfg", `${fkey}:${draft}`, 1)}
                    >
                      保存并启用过滤
                    </button>
                  </div>
                );
              })}
            </div>
          )}

          {asstTab === "med" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="assistant.med_life_70"
                  onClick={() => act("assistant_med_cfg", "life", 70, 1)}
                >
                  设气血 &lt; 70% 自动喝药
                </button>
                <button
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id="assistant.med_mana_60"
                  onClick={() => act("assistant_med_cfg", "mana", 60, 1)}
                >
                  设法力 &lt; 60% 自动补蓝
                </button>
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="assistant.med_pet_70"
                  onClick={() => act("assistant_med_cfg", "pet", 70, 1)}
                >
                  设宠血 &lt; 70% 自动喂宠
                </button>
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="assistant.prot_escape"
                  onClick={() => act("assistant_prot_cfg", "escape", asst.autoEscape ? 0 : 1)}
                >
                  {asst.autoEscape ? "☑ 遇强敌自动逃生" : "☐ 遇强敌自动逃生"}
                </button>
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="assistant.prot_mount"
                  onClick={() => act("assistant_prot_cfg", "mount", asst.autoMount ? 0 : 1)}
                >
                  {asst.autoMount ? "☑ 巡逻自动骑乘" : "☐ 巡逻自动骑乘"}
                </button>
              </div>
              <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 6 }}>
                {(
                  [
                    ["green", "遇绿怪逃跑", Boolean(asst.escapeGreen)],
                    ["blue", "遇蓝怪逃跑", Boolean(asst.escapeBlue)],
                    ["purple", "遇紫怪逃跑", Boolean(asst.escapePurple)],
                    ["gold", "遇金怪逃跑", Boolean(asst.escapeGold)],
                  ] as const
                ).map(([ckey, clabel, checked]) => (
                  <button
                    key={ckey}
                    type="button"
                    className={`xm-btn ${checked ? "xm-btn-gold" : ""}`}
                    data-hud-id={`assistant.escape.${ckey}`}
                    style={{ minHeight: 30, fontSize: 11 }}
                    onClick={() => act("assistant_prot_cfg", ckey, checked ? 0 : 1)}
                  >
                    {checked ? "☑" : "☐"} {clabel}
                  </button>
                ))}
              </div>
              {(asst.medicine ?? []).map((m) => (
                <div key={m.key} className="xm-slot-card" style={{ minHeight: 38, gap: 6 }}>
                  <span style={{ fontSize: 12 }}>
                    {m.enabled ? "☑" : "☐"} {m.label} &lt; <b>{m.threshold}%</b> 使用{" "}
                    <b style={{ color: "var(--xm-gold)" }}>{m.itemName || "默认药品"}</b>（间隔 {m.intervalSec}s）
                  </span>
                  <div style={{ display: "flex", gap: 4 }}>
                    {(m.choices ?? []).slice(0, 2).map((chName, ci) => (
                      <button
                        key={ci}
                        type="button"
                        className="xm-btn"
                        data-hud-id={`assistant.med.${m.key}.item.${ci}`}
                        style={{ minHeight: 24, fontSize: 10.5, padding: "0 6px" }}
                        onClick={() => act("assistant_med_cfg", `${m.key}:${chName}`)}
                      >
                        选 {chName}
                      </button>
                    ))}
                  </div>
                </div>
              ))}
            </div>
          )}

          {asstTab === "items" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <div style={{ display: "flex", gap: 6, flexWrap: "wrap", alignItems: "center" }}>
                {[
                  [1, "包裹栏"],
                  [0, "装备栏"],
                  [2, "仓库栏"],
                ].map(([ci, label]) => (
                  <button
                    key={ci as number}
                    type="button"
                    className={`xm-btn ${(asst.items?.container ?? 1) === ci ? "xm-btn-gold" : ""}`}
                    data-hud-id={`assistant.items.container.${ci as number}`}
                    style={{ minHeight: 28, fontSize: 11.5 }}
                    onClick={() => act("assistant_items_op", "container", ci as number)}
                  >
                    {label as string}
                  </button>
                ))}
                <button
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id="assistant.items.use"
                  style={{ minHeight: 28, fontSize: 11.5 }}
                  onClick={() => act("assistant_items_op", "use", -1)}
                >
                  使用选中物品
                </button>
                <button
                  type="button"
                  className="xm-btn xm-btn-danger"
                  data-hud-id="assistant.items.sell"
                  style={{ minHeight: 28, fontSize: 11.5 }}
                  onClick={() => act("assistant_items_op", "sell", -1)}
                >
                  远程出售物品
                </button>
              </div>
              {(asst.items?.rows ?? []).length === 0 ? (
                <div style={{ fontSize: 12, color: "var(--xm-muted)" }}>当前栏位无物品</div>
              ) : (
                (asst.items?.rows ?? []).map((r) => (
                  <div
                    key={r.idx}
                    className={`xm-slot-card ${r.selected ? "selected" : ""}`}
                    data-hud-id={`assistant.items.row.${r.idx}`}
                    style={{ minHeight: 36 }}
                    onClick={() => act("assistant_items_op", "select", r.idx)}
                  >
                    <span style={{ fontSize: 12 }}>
                      {r.name} ×{r.qty}（{r.kindLabel}）
                    </span>
                    <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>价值：{r.priceLabel}</span>
                  </div>
                ))
              )}
            </div>
          )}

          {asstTab === "tasks" && (
            <div style={{ display: "grid", gridTemplateColumns: "1.3fr 1fr", gap: 8 }}>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>
                  本图任务名录（{asst.tasks?.listedMap || snap.hero?.map}）
                </div>
                {(asst.tasks?.rows ?? []).map((r, ri) => (
                  <div key={ri} className="xm-slot-card" style={{ minHeight: 34, fontSize: 11.5 }}>
                    <span>
                      Lv.{r.level} {r.name}
                    </span>
                    <span style={{ color: "var(--xm-jade)" }}>{r.npc}</span>
                  </div>
                ))}
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id="assistant.tasks.refresh"
                    style={{ minHeight: 28, fontSize: 11 }}
                    onClick={() => act("assistant_tasks_op", "refresh")}
                  >
                    刷新列表
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="assistant.tasks.navigate"
                    style={{ minHeight: 28, fontSize: 11 }}
                    disabled={!asst.tasks?.selectedNpc}
                    onClick={() => {
                      act("assistant_tasks_op", `nav:${asst.tasks?.selectedNpc ?? ""}`);
                      onClose();
                    }}
                  >
                    🧭 寻路前往
                  </button>
                </div>
                {(asst.tasks?.npcs ?? []).map((npcName, ni) => (
                  <div
                    key={ni}
                    className={`xm-slot-card ${asst.tasks?.selectedNpc === npcName ? "selected" : ""}`}
                    data-hud-id={`assistant.tasks.npc.${ni}`}
                    style={{ minHeight: 32, fontSize: 12 }}
                    onClick={() => act("assistant_tasks_op", `select:${npcName}`)}
                  >
                    <span>{npcName}</span>
                  </div>
                ))}
              </div>
            </div>
          )}

          {asstTab === "stats" && (
            <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
              <div style={{ display: "flex", gap: 6 }}>
                <input
                  className="xm-input"
                  data-hud-id="assistant.chat_input"
                  style={{ height: 34, flex: 1 }}
                  value={asstChatText}
                  onInput={(e) => setAsstChatText((e.target as HTMLInputElement).value)}
                />
                <button
                  type="button"
                  className="xm-btn xm-btn-gold"
                  data-hud-id="assistant.chat_apply"
                  style={{ minHeight: 34 }}
                  onClick={() => act("assistant_chat_cfg", asstChatText, asst.autoChat ? 0 : 1, 20)}
                >
                  {asst.autoChat ? "关闭自动喊话" : "开启自动喊话"}
                </button>
              </div>
              <div className="xm-slot-card">
                <span style={{ fontSize: 12 }}>
                  击杀：<b>{asst.statsKills ?? asst.kills}</b> · 经验：<b>{asst.statsExp ?? 0}</b> · 元神：
                  <b>{asst.statsNumen ?? 0}</b> · 拾取：<b>{asst.statsPickups ?? 0}</b>
                </span>
                <div style={{ display: "flex", gap: 6 }}>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id="assistant.stats_refresh"
                    style={{ minHeight: 28, fontSize: 11 }}
                    onClick={() => act("assistant_stats", "refresh")}
                  >
                    刷新统计
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-danger"
                    data-hud-id="assistant.stats_clear"
                    style={{ minHeight: 28, fontSize: 11 }}
                    onClick={() => act("assistant_stats", "clear")}
                  >
                    清零统计
                  </button>
                </div>
              </div>
              {((asst.namedItems?.length ?? 0) > 0 || (asst.namedUses?.length ?? 0) > 0) && (
                <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
                  {(asst.namedItems ?? []).map((it, idx) => (
                    <span key={`i-${idx}`} className="xm-buff-chip">
                      战利品：{it.name} ×{it.amount}
                    </span>
                  ))}
                  {(asst.namedUses ?? []).map((it, idx) => (
                    <span key={`u-${idx}`} className="xm-buff-chip">
                      消耗：{it.name} ×{it.amount}
                    </span>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>
      </MobileSheet>
    );
  }

  if (kind === "ranking") {
    const rk = snap.ranking!;
    const cats = ["等级榜", "元神榜", "财富榜", "好感榜", "杀手榜", "帮派榜"];
    return (
      <MobileSheet
        hudId="sheet.ranking"
        title="仙侣风云榜"
        tabs={cats.map((label, idx) => ({ id: String(idx), label }))}
        activeTab={String(rk.category)}
        onSelectTab={(id) => act("ranking_open", "", Number(id))}
        onClose={onClose}
      >
        <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 4 }}>
          <div style={{ display: "grid", gridTemplateColumns: "52px 1fr 1fr 1fr 1fr", fontSize: 11.5, color: "var(--xm-gold)", padding: "4px 8px", fontWeight: 700 }}>
            <span>名次</span>
            {rk.columns.map((c, i) => (
              <span key={i}>{c}</span>
            ))}
          </div>
          {rk.rows.map((cells, idx) => (
            <div
              key={idx}
              style={{
                display: "grid",
                gridTemplateColumns: "52px 1fr 1fr 1fr 1fr",
                fontSize: 12,
                padding: "6px 8px",
                borderRadius: 7,
                background: idx < 3 ? "rgba(236,198,116,0.1)" : "rgba(255,255,255,0.03)",
              }}
            >
              <b style={{ color: idx < 3 ? "var(--xm-gold)" : "var(--xm-muted)" }}>#{idx + 1}</b>
              {cells.map((v, j) => (
                <span key={j}>{v}</span>
              ))}
            </div>
          ))}
        </div>
      </MobileSheet>
    );
  }

  if (kind === "log") {
    const pl = snap.playerLog ?? { filter: 0, loading: false, total: 0, rows: [] };
    const logCats = ["全部", "战斗", "掉落", "物品", "强化", "交易", "任务", "升级", "死亡", "金钱", "系统"];
    return (
      <MobileSheet
        hudId="sheet.log"
        title="江湖纪事 · 个人日志"
        onClose={onClose}
      >
        <div className="xm-pane" style={{ flex: 1, gap: 8 }}>
          <div style={{ display: "flex", gap: 5, flexWrap: "wrap" }}>
            {logCats.map((lbl, idx) => (
              <button
                key={idx}
                type="button"
                className={`xm-tab ${pl.filter === idx ? "active" : ""}`}
                data-hud-id={`log.cat.${idx}`}
                style={{ height: 28, fontSize: 11.5 }}
                onClick={() => act("log_filter", "", idx)}
              >
                {lbl}
              </button>
            ))}
          </div>
          <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 4 }}>
            {pl.rows.length === 0 ? (
              <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
                {pl.loading ? "正在读取江湖日志…" : "当前分类暂无记录"}
              </div>
            ) : (
              pl.rows.map((r) => (
                <div key={r.seq} className="xm-slot-card" style={{ minHeight: 34 }}>
                  <span style={{ fontSize: 11, color: "var(--xm-jade)", marginRight: 8 }}>[{r.cat}] {r.time}</span>
                  <span style={{ fontSize: 12, flex: 1 }}>{r.text}</span>
                </div>
              ))
            )}
          </div>
        </div>
      </MobileSheet>
    );
  }

  // Settings
  const st = snap.settings!;
  const curLocale = st.locale || "zh";
  return (
    <MobileSheet hudId="sheet.settings" title="系统设置 · 画面与账号" onClose={onClose}>
      <div className="xm-pane xm-scroll" style={{ width: "62%", gap: 8 }}>
        <div>
          <div style={{ fontSize: 12.5, fontWeight: 700, color: "var(--xm-gold)", marginBottom: 6 }}>
            游戏世界视野缩放（保持严格 1:1 像素不拉伸）
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(6, 1fr)", gap: 5 }}>
            {[50, 60, 70, 80, 90, 100].map((pct) => (
              <button
                key={pct}
                type="button"
                className={`xm-btn ${st.zoomPct === pct ? "xm-btn-gold" : ""}`}
                data-hud-id={`settings.zoom.${pct}`}
                style={{ minHeight: 34, padding: 0, fontSize: 12 }}
                onClick={() => act("set_zoom", "", pct)}
              >
                {pct}%
              </button>
            ))}
          </div>
        </div>

        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <span style={{ fontSize: 12, color: "var(--xm-gold)", fontWeight: 700 }}>界面语言 / Language:</span>
          <button
            type="button"
            className={`xm-btn ${curLocale === "zh" ? "xm-btn-gold" : ""}`}
            data-hud-id="settings.locale.zh"
            style={{ minHeight: 30, padding: "0 10px", fontSize: 11.5 }}
            onClick={() => act("set_locale", "zh")}
          >
            简体中文
          </button>
          <button
            type="button"
            className={`xm-btn ${curLocale === "en" ? "xm-btn-gold" : ""}`}
            data-hud-id="settings.locale.en"
            style={{ minHeight: 30, padding: "0 10px", fontSize: 11.5 }}
            onClick={() => act("set_locale", "en")}
          >
            English
          </button>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          {st.options.slice(0, 12).map((opt) => (
            <div
              key={opt.idx}
              className={`xm-slot-card ${opt.checked ? "selected" : ""}`}
              data-hud-id={`settings.opt.${opt.idx}`}
              style={{ minHeight: 36 }}
              onClick={() => act("toggle_opt", "", opt.idx)}
            >
              <span style={{ fontSize: 12 }}>{opt.checked ? "☑" : "☐"} {opt.label}</span>
            </div>
          ))}
        </div>
      </div>

      <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
        <div style={{ fontSize: 12, color: "var(--xm-muted)", lineHeight: 1.5 }}>
          当前角色：<b style={{ color: "var(--xm-text)" }}>{snap.hero?.name}</b>
          <br />
          所在地图：{snap.hero?.map}
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <button
            type="button"
            className="xm-btn xm-btn-jade"
            data-hud-id="settings.rest"
            onClick={() => {
              act("rest");
              onClose();
            }}
          >
            🧘 原地打坐调息
          </button>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="settings.trust"
            onClick={() => {
              act("logout", "trust");
              onClose();
            }}
          >
            🌙 离线托管挂机
          </button>
          <button
            type="button"
            className="xm-btn xm-btn-danger"
            data-hud-id="settings.logout"
            onClick={() => {
              act("logout", "login");
              onClose();
            }}
          >
            返回登录界面
          </button>
        </div>
      </div>
    </MobileSheet>
  );
}

export function PromptModal({
  prompt,
}: {
  prompt: NonNullable<MobileSnapshot["prompt"]>;
}) {
  const [val, setVal] = useState(prompt.draft || "");

  return (
    <div className="xm-backdrop" data-hit="1" style={{ zIndex: 30 }}>
      <div className="xm-login-card" data-hud-id="sheet.prompt" style={{ width: 350 }}>
        <div className="xm-card-head">
          <h2>{prompt.title}</h2>
        </div>
        <div style={{ fontSize: 13, lineHeight: 1.5, color: "var(--xm-text)" }}>{prompt.msg}</div>
        {prompt.kind === "input" && (
          <input
            className="xm-input"
            data-hud-id="prompt.input"
            value={val}
            onInput={(e) => setVal((e.target as HTMLInputElement).value)}
          />
        )}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8, marginTop: 4 }}>
          {prompt.kind === "server_invite" ? (
            <>
              <button
                type="button"
                className="xm-btn"
                data-hud-id="prompt.reject"
                onClick={() => act("prompt_decide", `${prompt.subKind}:${prompt.target}`, 0)}
              >
                婉拒
              </button>
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="prompt.accept"
                onClick={() => act("prompt_decide", `${prompt.subKind}:${prompt.target}`, 1)}
              >
                同意
              </button>
            </>
          ) : (
            <>
              <button
                type="button"
                className="xm-btn"
                data-hud-id="prompt.cancel"
                onClick={() => act("modal_cancel")}
              >
                取消
              </button>
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="prompt.confirm"
                onClick={() =>
                  prompt.kind === "input" ? act("modal_input", val) : act("modal_confirm")
                }
              >
                确定
              </button>
            </>
          )}
        </div>
      </div>
    </div>
  );
}
