import { ComponentChildren } from "preact";
import { useState } from "preact/hooks";
import { act, ItemDto, MobileSnapshot, SkillDto } from "../bridge";
import { ActiveSheet, AssetImg } from "../hud";

export function MobileSheet({
  hudId,
  title,
  tabs,
  activeTab,
  onSelectTab,
  headerRight,
  onClose,
  children,
}: {
  hudId: string;
  title: string;
  tabs?: { id: string; label: string }[];
  activeTab?: string;
  onSelectTab?: (id: string) => void;
  headerRight?: ComponentChildren;
  onClose: () => void;
  children: ComponentChildren;
}) {
  return (
    <div className="xm-backdrop" data-hit="1" onClick={onClose}>
      <div
        className="xm-sheet"
        data-hud-id={hudId}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="xm-sheet-header">
          <div style={{ display: "flex", alignItems: "center", gap: 12, minWidth: 0 }}>
            <span className="xm-sheet-title">{title}</span>
            {tabs && onSelectTab && (
              <div className="xm-tabs">
                {tabs.map((t) => (
                  <button
                    key={t.id}
                    type="button"
                    className={`xm-tab ${activeTab === t.id ? "active" : ""}`}
                    data-hud-id={`${hudId}.tab.${t.id}`}
                    onClick={() => onSelectTab(t.id)}
                  >
                    {t.label}
                  </button>
                ))}
              </div>
            )}
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            {headerRight}
            <button
              type="button"
              className="xm-close-btn"
              data-hud-id={`${hudId}.close`}
              onClick={onClose}
            >
              ✕
            </button>
          </div>
        </div>
        <div className="xm-sheet-body">{children}</div>
      </div>
    </div>
  );
}

/* ─── 1. 任务界面 (TasksSheet) ─────────────────────────────────────────── */
export function TasksSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const [tab, setTab] = useState<"active" | "query">("active");
  const [selIdx, setSelIdx] = useState(0);

  const quests = snap.tasks?.quests ?? [];
  const queryRows = snap.tasks?.query ?? [];
  const activeQuest = quests[Math.min(selIdx, Math.max(0, quests.length - 1))] ?? null;

  return (
    <MobileSheet
      hudId="sheet.tasks"
      title="江湖榜文 · 任务"
      tabs={[
        { id: "active", label: `当前任务 (${quests.length})` },
        { id: "query", label: "可接任务查询" },
      ]}
      activeTab={tab}
      onSelectTab={(id) => {
        if (id === "query") act("request_task_query");
        setTab(id as "active" | "query");
      }}
      onClose={onClose}
    >
      {tab === "active" ? (
        <>
          <div className="xm-pane xm-scroll" style={{ width: "38%", gap: 6 }}>
            {quests.length === 0 ? (
              <div style={{ color: "var(--xm-muted)", fontSize: 12, textAlign: "center", marginTop: 30 }}>
                当前暂无进行中的任务
                <div style={{ marginTop: 10 }}>
                  <button
                    type="button"
                    className="xm-btn xm-btn-jade"
                    onClick={() => {
                      act("request_task_query");
                      setTab("query");
                    }}
                  >
                    查看可接任务
                  </button>
                </div>
              </div>
            ) : (
              quests.map((q, i) => (
                <div
                  key={q.id || i}
                  className={`xm-slot-card ${i === selIdx ? "selected" : ""}`}
                  data-hud-id={`tasks.row.${i}`}
                  style={{ minHeight: 46 }}
                  onClick={() => setSelIdx(i)}
                >
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontSize: 13, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {q.title}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-jade)", marginTop: 2 }}>
                      {q.category || "主线/支线"} {q.npc ? `· ${q.npc}` : ""}
                    </div>
                  </div>
                </div>
              ))
            )}
          </div>

          <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
            {activeQuest ? (
              <>
                <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 8 }}>
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "baseline" }}>
                    <span style={{ fontSize: 15, fontWeight: 800, color: "var(--xm-gold)" }}>
                      {activeQuest.title}
                    </span>
                    {activeQuest.npc && (
                      <span style={{ fontSize: 12, color: "var(--xm-jade)" }}>
                        相关人物：{activeQuest.npc}
                      </span>
                    )}
                  </div>

                  {activeQuest.text && (
                    <div style={{ fontSize: 12.5, lineHeight: 1.55, color: "var(--xm-text)", background: "rgba(255,255,255,0.03)", padding: 8, borderRadius: 8 }}>
                      {activeQuest.text}
                    </div>
                  )}

                  {activeQuest.desc && activeQuest.desc !== activeQuest.text && (
                    <div style={{ fontSize: 12, lineHeight: 1.5, color: "var(--xm-muted)" }}>
                      {activeQuest.desc}
                    </div>
                  )}

                  {activeQuest.objectives.length > 0 && (
                    <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                      <div style={{ fontSize: 11, color: "var(--xm-gold)", fontWeight: 700 }}>任务目标</div>
                      {activeQuest.objectives.map((o, idx) => (
                        <div
                          key={idx}
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            fontSize: 12,
                            padding: "4px 8px",
                            borderRadius: 6,
                            background: "rgba(255,255,255,0.04)",
                            color: o.complete ? "var(--xm-jade)" : "var(--xm-text)",
                          }}
                        >
                          <span>{o.target}</span>
                          <span>
                            {o.progress} / {o.required} {o.complete ? "✓" : ""}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}

                  {(activeQuest.exp > 0 || activeQuest.gold > 0 || activeQuest.rewardText || activeQuest.items.length > 0) && (
                    <div style={{ display: "flex", flexWrap: "wrap", gap: 6, marginTop: 2 }}>
                      {activeQuest.exp > 0 && <span className="xm-buff-chip">经验 +{activeQuest.exp}</span>}
                      {activeQuest.gold > 0 && <span className="xm-buff-chip">银两 +{activeQuest.gold}</span>}
                      {activeQuest.items.map(([iname, icount], idx) => (
                        <span key={idx} className="xm-buff-chip">
                          {iname} ×{icount}
                        </span>
                      ))}
                      {activeQuest.rewardText && (
                        <span style={{ fontSize: 11.5, color: "var(--xm-gold)" }}>{activeQuest.rewardText}</span>
                      )}
                    </div>
                  )}
                </div>

                <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
                  <button
                    type="button"
                    className="xm-btn"
                    data-hud-id="tasks.hint"
                    onClick={() => act("task_hint", "", activeQuest.idx)}
                  >
                    任务提示
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-danger"
                    data-hud-id="tasks.abandon"
                    onClick={() =>
                      activeQuest.activity
                        ? act("activity_abandon", activeQuest.id, activeQuest.revision ?? 0)
                        : act("abandon_task", "", activeQuest.idx)
                    }
                  >
                    放弃任务
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="tasks.autofind"
                    onClick={() => {
                      act("auto_find_task", "", activeQuest.idx);
                      onClose();
                    }}
                  >
                    🧭 自动寻路前往
                  </button>
                </div>
              </>
            ) : (
              <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
                请选择左侧任务查看详情
              </div>
            )}
          </div>
        </>
      ) : (
        <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 6 }}>
          {queryRows.length === 0 ? (
            <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
              正在查询当前等级可接任务…
            </div>
          ) : (
            queryRows.map((row) => (
              <div
                key={row.idx}
                className="xm-slot-card"
                style={{ minHeight: 46 }}
              >
                <div>
                  <div style={{ fontSize: 13, fontWeight: 700, color: "#fff5dc" }}>
                    {row.task} <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>Lv.{row.level}</span>
                  </div>
                  <div style={{ fontSize: 11, color: "var(--xm-muted)", marginTop: 2 }}>
                    发布人：{row.npc} {row.map ? `· ${row.map} (${row.x},${row.y})` : ""}
                  </div>
                </div>
                <button
                  type="button"
                  className={`xm-btn ${row.taken ? "" : "xm-btn-jade"}`}
                  data-hud-id={`tasks.query_go.${row.idx}`}
                  onClick={() => {
                    act("auto_find_query", "", row.idx);
                    onClose();
                  }}
                >
                  {row.taken ? "已接·寻路" : "前往接取"}
                </button>
              </div>
            ))
          )}
        </div>
      )}
    </MobileSheet>
  );
}

/* ─── 2. 角色界面 (CharacterSheet) ─────────────────────────────────────── */
export function CharacterSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const hero = snap.hero!;
  const ch = snap.character!;

  return (
    <MobileSheet
      hudId="sheet.character"
      title="侠客属性 · 命格潜能"
      headerRight={
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <span style={{ fontSize: 11.5, color: "var(--xm-muted)" }}>PK模式:</span>
          {[
            [0, "和平"],
            [1, "切磋"],
            [2, "仇杀"],
          ].map(([m, label]) => (
            <button
              key={m}
              type="button"
              className={`xm-tab ${hero.pkMode === m ? "active" : ""}`}
              data-hud-id={`char.pk.${m}`}
              style={{ height: 28, padding: "0 9px" }}
              onClick={() => act("set_pk", "", m as number)}
            >
              {label}
            </button>
          ))}
        </div>
      }
      onClose={onClose}
    >
      {/* Left Column: Hero Identity & Vital Bars */}
      <div className="xm-pane" style={{ width: "33%", gap: 7, justifyContent: "space-between" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <div className="xm-avatar-wrap" style={{ width: 52, height: 52 }}>
            <AssetImg assetRef={hero.portraitUri} fallback={hero.name} />
          </div>
          <div style={{ minWidth: 0 }}>
            <div style={{ fontSize: 15, fontWeight: 800, color: "#fff6df" }}>{hero.name}</div>
            <div style={{ fontSize: 11.5, color: "var(--xm-gold)", marginTop: 2 }}>
              Lv.{hero.level} · {hero.prof || "散修"} · {hero.gender}
            </div>
            <div style={{ fontSize: 11, color: "var(--xm-muted)", marginTop: 2 }}>
              {ch.guildName ? `帮派：${ch.guildName}` : "暂无帮派"}
            </div>
          </div>
        </div>

        <div style={{ display: "flex", gap: 6 }}>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="char.portrait_prev"
            style={{ flex: 1, minHeight: 30, fontSize: 11 }}
            onClick={() => act("set_portrait", "", (hero.portrait + 50) % 51)}
          >
            ◀ 上一头像
          </button>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="char.portrait_next"
            style={{ flex: 1, minHeight: 30, fontSize: 11 }}
            onClick={() => act("set_portrait", "", (hero.portrait + 1) % 51)}
          >
            下一头像 ▶
          </button>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 5, fontSize: 11.5 }}>
          {[
            ["气血", `${hero.hp[0]} / ${hero.hp[1]}`, "#ef5348"],
            ["法力", `${hero.mp[0]} / ${hero.mp[1]}`, "#4ba0f5"],
            ["体力", `${hero.thew[0]} / ${hero.thew[1]}`, "#52d1ac"],
            ["经验", hero.expLabel, "#ecc674"],
          ].map(([k, v, col]) => (
            <div
              key={k}
              style={{
                display: "flex",
                justifyContent: "space-between",
                padding: "4px 8px",
                borderRadius: 6,
                background: "rgba(255,255,255,0.04)",
              }}
            >
              <span style={{ color: "var(--xm-muted)" }}>{k}</span>
              <span style={{ color: col, fontWeight: 700 }}>{v}</span>
            </div>
          ))}
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4, fontSize: 11, color: "var(--xm-muted)" }}>
          <span>元神: <b style={{ color: "var(--xm-text)" }}>{ch.numen}</b></span>
          <span>声望: <b style={{ color: "var(--xm-text)" }}>{ch.fame}</b></span>
          <span>攻行: <b style={{ color: "var(--xm-gold)" }}>{ch.attackWuXing}</b></span>
          <span>防行: <b style={{ color: "var(--xm-jade)" }}>{ch.defendWuXing}</b></span>
        </div>
      </div>

      {/* Center Column: Touch Stat Allocation */}
      <div className="xm-pane" style={{ width: "36%", justifyContent: "space-between", gap: 6 }}>
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
          <span style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)" }}>潜能加点</span>
          <span className="xm-buff-chip" style={{ fontSize: 11.5 }}>
            可用潜能：{ch.potential}
          </span>
        </div>

        <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
          {ch.stats.map((st) => (
            <div
              key={st.key}
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                padding: "6px 8px",
                borderRadius: 9,
                background: "rgba(255,255,255,0.04)",
                border: "1px solid rgba(186,152,92,0.2)",
              }}
            >
              <div>
                <div style={{ fontSize: 13, fontWeight: 700 }}>
                  {st.label}{" "}
                  <span style={{ color: "var(--xm-gold)" }}>{st.value}</span>
                  {st.pending > 0 && (
                    <span style={{ color: "var(--xm-jade)", marginLeft: 4 }}>+{st.pending}</span>
                  )}
                </div>
                <div style={{ fontSize: 10, color: "var(--xm-muted)" }}>{st.desc}</div>
              </div>
              <div style={{ display: "flex", gap: 4 }}>
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id={`char.alloc.${st.key}`}
                  style={{ minHeight: 32, padding: "0 9px", fontSize: 12 }}
                  disabled={ch.potential < 1}
                  onClick={() => act("alloc_stat", st.key, 1)}
                >
                  +1
                </button>
                <button
                  type="button"
                  className="xm-btn"
                  style={{ minHeight: 32, padding: "0 8px", fontSize: 12 }}
                  disabled={ch.potential < 1}
                  onClick={() => act("alloc_stat", st.key, Math.min(5, ch.potential))}
                >
                  +5
                </button>
              </div>
            </div>
          ))}
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 6 }}>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="char.reset_alloc"
            disabled={ch.staged <= 0}
            onClick={() => act("cancel_alloc")}
          >
            重置暂存
          </button>
          <button
            type="button"
            className="xm-btn xm-btn-gold"
            data-hud-id="char.confirm_alloc"
            disabled={ch.staged <= 0}
            onClick={() => act("confirm_alloc")}
          >
            确认加点
          </button>
        </div>
      </div>

      {/* Right Column: Combat, Elemental Stats & Emotes */}
      <div className="xm-pane xm-scroll" style={{ flex: 1, gap: 5 }}>
        <div style={{ fontSize: 13, fontWeight: 700, color: "var(--xm-gold)", marginBottom: 2 }}>
          战斗与五行抗性
        </div>
        {[
          ["外功攻 / 防", `${ch.phys[0]} / ${ch.phys[1]}`],
          ["内功攻 / 防", `${ch.magic[0]} / ${ch.magic[1]}`],
          ["命中 / 闪避", `${ch.accuracy} / ${ch.dodge}`],
          ["火系攻 / 抗", `${ch.fire[0]} / ${ch.fire[1]}`],
          ["电系攻 / 抗", `${ch.thunder[0]} / ${ch.thunder[1]}`],
          ["冰系攻 / 抗", `${ch.ice[0]} / ${ch.ice[1]}`],
          ["毒系攻 / 抗", `${ch.poison[0]} / ${ch.poison[1]}`],
        ].map(([label, val]) => (
          <div
            key={label}
            style={{
              display: "flex",
              justifyContent: "space-between",
              padding: "5px 8px",
              borderRadius: 7,
              background: "rgba(255,255,255,0.035)",
              fontSize: 12,
            }}
          >
            <span style={{ color: "var(--xm-muted)" }}>{label}</span>
            <span style={{ fontWeight: 700 }}>{val}</span>
          </div>
        ))}
        <div style={{ fontSize: 11.5, color: "var(--xm-gold)", marginTop: 4, fontWeight: 700 }}>
          江湖礼仪动作
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 4 }}>
          {["抱拳", "行礼", "大笑", "挑衅"].map((lbl, idx) => (
            <button
              key={idx}
              type="button"
              className="xm-btn"
              data-hud-id={`char.emote.${idx}`}
              style={{ minHeight: 28, padding: 0, fontSize: 11 }}
              onClick={() => {
                act("emote_action", "", idx);
                onClose();
              }}
            >
              {lbl}
            </button>
          ))}
        </div>
      </div>
    </MobileSheet>
  );
}

/* ─── 3. 武学技能界面 (SkillsSheet — 1-Tap Quick-Bar Binding!) ─────────── */
export function SkillsSheet({
  snap,
  onClose,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
}) {
  const skillsData = snap.skills!;
  const [page, setPage] = useState(0);
  const [selId, setSelId] = useState<string>("");

  const pageSkills = skillsData.list.filter((s) => s.page === page);
  const selected: SkillDto | null =
    pageSkills.find((s) => s.id === selId) ?? pageSkills[0] ?? null;

  return (
    <MobileSheet
      hudId="sheet.skills"
      title="门派绝学 · 武功秘籍"
      tabs={skillsData.tabs.map((label, idx) => ({ id: String(idx), label }))}
      activeTab={String(page)}
      onSelectTab={(id) => setPage(Number(id))}
      headerRight={
        <div style={{ display: "flex", gap: 6 }}>
          <span className="xm-buff-chip">战斗点: {skillsData.fightPts}</span>
          <span className="xm-buff-chip">生活点: {skillsData.livePts}</span>
        </div>
      }
      onClose={onClose}
    >
      {/* Left: Touch Skill Grid */}
      <div
        className="xm-pane xm-scroll"
        style={{
          width: "50%",
          display: "grid",
          gridTemplateColumns: "1fr 1fr",
          alignContent: "start",
          gap: 7,
        }}
      >
        {pageSkills.map((sk) => {
          const isSel = selected?.id === sk.id;
          return (
            <div
              key={sk.id}
              className={`xm-slot-card ${isSel ? "selected" : ""}`}
              data-hud-id={`skills.card.${sk.id}`}
              style={{ opacity: sk.learned ? 1 : 0.68, padding: "7px 9px", gap: 8, justifyContent: "flex-start" }}
              onClick={() => setSelId(sk.id)}
            >
              <div
                style={{
                  width: 38,
                  height: 38,
                  borderRadius: 9,
                  background: "rgba(0,0,0,0.5)",
                  border: "1px solid var(--xm-border)",
                  display: "flex",
                  alignItems: "center",
                  justifyContent: "center",
                  flex: "none",
                  overflow: "hidden",
                }}
              >
                <AssetImg assetRef={sk.id} fallback={sk.name} />
              </div>
              <div style={{ minWidth: 0, flex: 1 }}>
                <div style={{ fontSize: 12.5, fontWeight: 700, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                  {sk.name}
                </div>
                <div style={{ fontSize: 11, color: sk.learned ? "var(--xm-gold)" : "var(--xm-muted)", marginTop: 2 }}>
                  {sk.learned ? `Lv.${sk.level}/${sk.maxLevel}` : `未习得 (需Lv.${sk.nextReqLevel})`}
                  {sk.boundSlot >= 0 ? ` · F${sk.boundSlot + 1}` : ""}
                </div>
              </div>
            </div>
          );
        })}
      </div>

      {/* Right: Skill Detail + Upgrade + 1-Tap Bind to F1–F8 */}
      <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 8 }}>
        {selected ? (
          <>
            <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 7 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <div
                  style={{
                    width: 46,
                    height: 46,
                    borderRadius: 11,
                    border: "1.5px solid var(--xm-gold)",
                    background: "rgba(0,0,0,0.5)",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    overflow: "hidden",
                  }}
                >
                  <AssetImg assetRef={selected.id} fallback={selected.name} />
                </div>
                <div>
                  <div style={{ fontSize: 15, fontWeight: 800, color: "var(--xm-gold)" }}>
                    {selected.name}
                  </div>
                  <div style={{ fontSize: 11.5, color: "var(--xm-jade)", marginTop: 2 }}>
                    {selected.isLife ? "生活技艺" : selected.isPassive ? "被动心法" : "主动武学"} · 等级 {selected.level}/{selected.maxLevel}
                  </div>
                </div>
              </div>

              <div style={{ display: "flex", flexWrap: "wrap", gap: 6, fontSize: 11 }}>
                {selected.castMana > 0 && <span className="xm-buff-chip">耗蓝 {selected.castMana}</span>}
                {selected.castThew > 0 && <span className="xm-buff-chip">耗体 {selected.castThew}</span>}
                {selected.wuXing && <span className="xm-buff-chip">五行：{selected.wuXing}</span>}
                <span className="xm-buff-chip">进阶需等级 Lv.{selected.nextReqLevel} · 消耗 {selected.nextCost} 点</span>
              </div>

              <div style={{ fontSize: 12, lineHeight: 1.5, color: "var(--xm-text)", background: "rgba(255,255,255,0.035)", padding: 8, borderRadius: 8 }}>
                {selected.desc || "潜心修习可大幅提升威力。"}
              </div>

              {selected.learned && !selected.isLife && !selected.isPassive && (
                <div style={{ display: "flex", flexDirection: "column", gap: 5, marginTop: 2 }}>
                  <div style={{ fontSize: 11.5, color: "var(--xm-gold)", fontWeight: 700 }}>
                    一键装配至右下角技能轮盘（无需拖拽）：
                  </div>
                  <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: 5 }}>
                    {[0, 1, 2, 3, 4, 5, 6, 7].map((slot) => {
                      const isBound = selected.boundSlot === slot;
                      return (
                        <button
                          key={slot}
                          type="button"
                          className={`xm-btn ${isBound ? "xm-btn-gold" : ""}`}
                          data-hud-id={`skills.bind.${slot}`}
                          style={{ minHeight: 32, padding: "0 4px", fontSize: 11.5 }}
                          onClick={() => act("bind_skill", selected.id, slot)}
                        >
                          F{slot + 1} {isBound ? "✓" : ""}
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>

            <div style={{ display: "flex", gap: 8, justifyContent: "flex-end" }}>
              {selected.boundSlot >= 0 && (
                <button
                  type="button"
                  className="xm-btn"
                  data-hud-id="skills.unbind"
                  onClick={() => act("clear_quick_skill", selected.id)}
                >
                  卸下快捷
                </button>
              )}
              {selected.learned && !selected.isLife && !selected.isPassive && (
                <button
                  type="button"
                  className="xm-btn xm-btn-jade"
                  data-hud-id="skills.cast"
                  onClick={() => {
                    act("cast_skill", selected.id);
                    onClose();
                  }}
                >
                  立即施放
                </button>
              )}
              <button
                type="button"
                className="xm-btn xm-btn-gold"
                data-hud-id="skills.upgrade"
                disabled={!selected.canAdvance}
                onClick={() => act("upgrade_skill", selected.id)}
              >
                {selected.learned ? "升级武学" : "研习武学"}
              </button>
            </div>
          </>
        ) : (
          <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
            请选择一门武学查看详情
          </div>
        )}
      </div>
    </MobileSheet>
  );
}

/* ─── 4. 背包与装备界面 (BagEquipSheet) ────────────────────────────────── */
export function BagEquipSheet({
  snap,
  onClose,
  onOpenSheet,
}: {
  snap: MobileSnapshot;
  onClose: () => void;
  onOpenSheet: (s: ActiveSheet) => void;
}) {
  const hero = snap.hero!;
  const equip = snap.equip ?? [];
  const bag = snap.bag!;
  const [cat, setCat] = useState<string>("all");
  const [selectedRef, setSelectedRef] = useState<{ from: "bag" | "equip"; item: ItemDto; slotIdx: number } | null>(null);
  const [lockPwd, setLockPwd] = useState("");
  const [showLockBox, setShowLockBox] = useState(false);
  const [petNewName, setPetNewName] = useState("");
  const [showPetRename, setShowPetRename] = useState(false);

  const filteredBag = bag.items.filter((it) => cat === "all" || it.category === cat);

  // Keep selected item fresh against latest snapshot
  const activeSel = (() => {
    if (!selectedRef) {
      if (filteredBag[0]) return { from: "bag" as const, item: filteredBag[0], slotIdx: filteredBag[0].slot };
      const eqFirst = equip.find((e) => e.item !== null);
      if (eqFirst?.item) return { from: "equip" as const, item: eqFirst.item, slotIdx: eqFirst.slotIdx };
      return null;
    }
    if (selectedRef.from === "bag") {
      const latest = bag.items.find((i) => i.slot === selectedRef.slotIdx);
      return latest ? { from: "bag" as const, item: latest, slotIdx: latest.slot } : null;
    }
    const latestEq = equip.find((e) => e.slotIdx === selectedRef.slotIdx)?.item;
    return latestEq ? { from: "equip" as const, item: latestEq, slotIdx: selectedRef.slotIdx } : null;
  })();

  return (
    <MobileSheet
      hudId="sheet.bag"
      title="行囊与披挂"
      tabs={[
        { id: "all", label: "全部" },
        { id: "equip", label: "装备" },
        { id: "usable", label: "消耗品" },
        { id: "material", label: "材料宝石" },
        { id: "task", label: "任务" },
      ]}
      activeTab={cat}
      onSelectTab={setCat}
      headerRight={
        <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
          <span className="xm-buff-chip" style={{ color: "var(--xm-gold)", borderColor: "var(--xm-border)" }}>
            银两 {hero.gold}
          </span>
          {hero.itemGold > 0 && (
            <span className="xm-buff-chip">元宝 {hero.itemGold}</span>
          )}
          <button
            type="button"
            className="xm-btn"
            data-hud-id="bag.lock_toggle"
            style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
            onClick={() => setShowLockBox(!showLockBox)}
          >
            {bag.locked ? "🔒 已加锁" : "🔓 财产锁"}
          </button>
        </div>
      }
      onClose={onClose}
    >
      {/* Left: 2x5 Paper-Doll Equipment Slots */}
      <div className="xm-pane" style={{ width: "26%", justifyContent: "space-between", gap: 5 }}>
        <div style={{ fontSize: 12, fontWeight: 700, color: "var(--xm-gold)" }}>已穿戴披挂</div>
        <div className="xm-scroll" style={{ flex: 1 }}>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4 }}>
            {equip.map((eq) => {
              const isSel = activeSel?.from === "equip" && activeSel.slotIdx === eq.slotIdx;
              return (
                <div
                  key={eq.slotIdx}
                  className={`xm-cell ${isSel ? "selected" : ""}`}
                  data-hud-id={`bag.equip.${eq.slotIdx}`}
                  style={{ aspectRatio: "auto", height: 39, minHeight: 39 }}
                  onClick={() => eq.item && setSelectedRef({ from: "equip", item: eq.item, slotIdx: eq.slotIdx })}
                >
                  {eq.item ? (
                    <>
                      <AssetImg assetRef={eq.item.icon} fallback={eq.item.name} />
                      {eq.item.enchant > 0 && <span className="xm-cell-star">+{eq.item.enchant}</span>}
                    </>
                  ) : (
                    <span style={{ fontSize: 10.5, color: "var(--xm-muted)" }}>{eq.label}</span>
                  )}
                </div>
              );
            })}
          </div>
        </div>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 5 }}>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="bag.sort"
            style={{ minHeight: 31, fontSize: 11.5, padding: 0 }}
            onClick={() => act("sort_bag")}
          >
            整理行囊
          </button>
          <button
            type="button"
            className="xm-btn"
            style={{ minHeight: 31, fontSize: 11.5, padding: 0 }}
            onClick={() => {
              act("recycle_open");
              onOpenSheet("craft");
            }}
          >
            批量回收
          </button>
        </div>
      </div>

      {/* Center: 5-Column Touch-Scrollable Bag Grid */}
      <div className="xm-pane xm-scroll" style={{ width: "41%" }}>
        {filteredBag.length === 0 ? (
          <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
            该分类下暂无物品
          </div>
        ) : (
          <div className="xm-item-grid">
            {filteredBag.map((it) => {
              const isSel = activeSel?.from === "bag" && activeSel.slotIdx === it.slot;
              return (
                <div
                  key={it.slot}
                  className={`xm-cell ${isSel ? "selected" : ""}`}
                  data-hud-id={`bag.slot.${it.slot}`}
                  onClick={() => setSelectedRef({ from: "bag", item: it, slotIdx: it.slot })}
                >
                  <AssetImg assetRef={it.icon} fallback={it.name} />
                  {it.enchant > 0 && <span className="xm-cell-star">+{it.enchant}</span>}
                  {it.qty > 1 && <span className="xm-cell-badge">{it.qty}</span>}
                </div>
              );
            })}
          </div>
        )}
      </div>

      {/* Right: Item Detail Inspector & 1-Tap Actions */}
      <div className="xm-pane" style={{ flex: 1, justifyContent: "space-between", gap: 7 }}>
        {showLockBox && (
          <div style={{ display: "flex", gap: 5, alignItems: "center", padding: 6, borderRadius: 8, background: "rgba(236,198,116,0.1)" }}>
            <input
              className="xm-input"
              data-hud-id="bag.lock_input"
              style={{ height: 30, flex: 1, fontSize: 11.5 }}
              type="password"
              placeholder={bag.locked ? "输入密码解锁…" : "设行囊锁密码…"}
              value={lockPwd}
              onInput={(e) => setLockPwd((e.target as HTMLInputElement).value)}
            />
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              data-hud-id="bag.lock_submit"
              style={{ minHeight: 30, padding: "0 8px", fontSize: 11 }}
              onClick={() => {
                if (bag.locked) {
                  act("bag_unlock", lockPwd);
                } else {
                  act("bag_lock", lockPwd);
                }
                setLockPwd("");
                setShowLockBox(false);
              }}
            >
              {bag.locked ? "解锁" : "加锁"}
            </button>
          </div>
        )}
        {activeSel ? (
          <>
            <div className="xm-scroll" style={{ flex: 1, display: "flex", flexDirection: "column", gap: 6 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <div className="xm-cell" style={{ width: 42, height: 42, minHeight: 42, flex: "none" }}>
                  <AssetImg assetRef={activeSel.item.icon} fallback={activeSel.item.name} />
                </div>
                <div style={{ minWidth: 0 }}>
                  <div style={{ fontSize: 14, fontWeight: 800, color: "var(--xm-gold)" }}>
                    {activeSel.item.petName || activeSel.item.name}
                    {activeSel.item.enchant > 0 ? ` +${activeSel.item.enchant}` : ""}
                  </div>
                  <div style={{ fontSize: 11, color: activeSel.item.reqMet ? "var(--xm-muted)" : "#ff7b72" }}>
                    {activeSel.item.reqLevel > 0 ? `需求等级 Lv.${activeSel.item.reqLevel}` : "无等级限制"}
                    {activeSel.item.bound ? " · 已绑定" : ""}
                    {activeSel.item.unidentified ? " · 未鉴定" : ""}
                  </div>
                </div>
              </div>

              {activeSel.item.stats.length > 0 && (
                <div style={{ display: "flex", flexDirection: "column", gap: 3, padding: "5px 8px", borderRadius: 7, background: "rgba(255,255,255,0.04)" }}>
                  {activeSel.item.stats.map((line, i) => (
                    <div key={i} style={{ fontSize: 11.5, color: "var(--xm-jade)" }}>{line}</div>
                  ))}
                </div>
              )}

              {activeSel.item.desc && (
                <div style={{ fontSize: 11.5, lineHeight: 1.45, color: "var(--xm-muted)" }}>
                  {activeSel.item.desc}
                </div>
              )}

              {activeSel.from === "bag" && activeSel.item.usable && (
                <div style={{ display: "flex", gap: 4, alignItems: "center", flexWrap: "wrap" }}>
                  <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>设快捷栏:</span>
                  {[0, 1, 2].map((qSlot) => (
                    <button
                      key={qSlot}
                      type="button"
                      className="xm-btn"
                      data-hud-id={`bag.bind_quick.${qSlot}`}
                      style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
                      onClick={() => act("bind_quick_item", "", activeSel.item.slot, qSlot)}
                    >
                      药栏{qSlot + 1}
                    </button>
                  ))}
                </div>
              )}

              {(snap.quickItems ?? []).some((q) => q !== null) && (
                <div style={{ display: "flex", gap: 4, alignItems: "center", flexWrap: "wrap" }}>
                  <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>卸下药栏:</span>
                  {(snap.quickItems ?? []).map((q, qSlot) =>
                    q ? (
                      <button
                        key={qSlot}
                        type="button"
                        className="xm-btn"
                        data-hud-id={`bag.unbind_quick.${qSlot}`}
                        style={{ minHeight: 26, padding: "0 6px", fontSize: 10.5 }}
                        onClick={() => act("unbind_quick_item", "", qSlot)}
                      >
                        {q.name.slice(0, 3)} ✕
                      </button>
                    ) : null,
                  )}
                </div>
              )}

              {(activeSel.item.equipSlot === 9 || (activeSel.item.petLevel ?? 0) > 0) && (
                <div style={{ display: "flex", gap: 4, alignItems: "center" }}>
                  {showPetRename ? (
                    <>
                      <input
                        className="xm-input"
                        data-hud-id="bag.pet_rename_input"
                        style={{ height: 28, flex: 1, fontSize: 11.5 }}
                        placeholder="新灵宠名号"
                        value={petNewName}
                        onInput={(e) => setPetNewName((e.target as HTMLInputElement).value)}
                      />
                      <button
                        type="button"
                        className="xm-btn xm-btn-gold"
                        data-hud-id="bag.pet_rename_submit"
                        style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
                        onClick={() => {
                          act(
                            "pet_rename",
                            petNewName,
                            activeSel.slotIdx,
                            activeSel.from === "equip" ? 2 : 0,
                          );
                          setPetNewName("");
                          setShowPetRename(false);
                        }}
                      >
                        保存
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id="bag.pet_rename"
                      style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
                      onClick={() => setShowPetRename(true)}
                    >
                      灵宠改名
                    </button>
                  )}
                </div>
              )}
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 5 }}>
              {activeSel.from === "equip" ? (
                <>
                  <button
                    type="button"
                    className="xm-btn xm-btn-jade"
                    data-hud-id="bag.go_enhance"
                    onClick={() => {
                      act("craft_stage_equip", "", activeSel.slotIdx);
                      onOpenSheet("craft");
                    }}
                  >
                    前往强化
                  </button>
                  <button
                    type="button"
                    className="xm-btn xm-btn-gold"
                    data-hud-id="bag.unequip"
                    onClick={() => act("unequip", "", activeSel.slotIdx)}
                  >
                    卸下装备
                  </button>
                </>
              ) : (
                <>
                  {activeSel.item.equippable && (
                    <button
                      type="button"
                      className="xm-btn xm-btn-gold"
                      data-hud-id="bag.equip_btn"
                      onClick={() => act("equip_bag", "", activeSel.item.slot)}
                    >
                      穿戴装备
                    </button>
                  )}
                  {activeSel.item.usable && (
                    <button
                      type="button"
                      className="xm-btn xm-btn-gold"
                      data-hud-id="bag.use_btn"
                      onClick={() => act("use_bag", "", activeSel.item.slot)}
                    >
                      使用物品
                    </button>
                  )}
                  {activeSel.item.qty > 1 && (
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id="bag.split_btn"
                      onClick={() => act("split_bag", "", activeSel.item.slot, 1)}
                    >
                      拆分1个
                    </button>
                  )}
                  {activeSel.item.equippable && !activeSel.item.bound && (
                    <button
                      type="button"
                      className="xm-btn"
                      data-hud-id="bag.bind_btn"
                      onClick={() => act("bind_item", "", activeSel.item.slot, 0)}
                    >
                      认主绑定
                    </button>
                  )}
                  <button
                    type="button"
                    className="xm-btn xm-btn-danger"
                    data-hud-id="bag.drop_btn"
                    onClick={() => act("drop_bag", "", activeSel.item.slot)}
                  >
                    丢弃
                  </button>
                </>
              )}
            </div>
          </>
        ) : (
          <div style={{ color: "var(--xm-muted)", fontSize: 12, margin: "auto" }}>
            点击物品查看属性与操作
          </div>
        )}
      </div>
    </MobileSheet>
  );
}
