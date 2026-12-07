import { useEffect, useRef, useState } from "preact/hooks";
import {
  act,
  getCachedAssetUrl,
  HERO_FRAME_COUNTS,
  heroFrameRef,
  NativeUpdaterState,
  preloadHeroArchetype,
  SessionSnap,
  useAssetUrl,
} from "./bridge";

const updaterListeners = new Set<(st: NativeUpdaterState) => void>();
if (typeof window !== "undefined") {
  window.__xlqySetUpdaterState = (st: NativeUpdaterState) => {
    window.__xlqyUpdaterState = st;
    for (const cb of updaterListeners) cb(st);
  };
}

function useUpdaterState(): NativeUpdaterState | undefined {
  const [st, setSt] = useState<NativeUpdaterState | undefined>(
    typeof window !== "undefined" ? window.__xlqyUpdaterState : undefined,
  );
  useEffect(() => {
    const fn = (next: NativeUpdaterState) => setSt(next);
    updaterListeners.add(fn);
    if (window.__xlqyUpdaterState) setSt(window.__xlqyUpdaterState);
    return () => {
      updaterListeners.delete(fn);
    };
  }, []);
  return st;
}

function pageReleaseLabel(updater?: NativeUpdaterState): string {
  if (updater?.release) return updater.release;
  try {
    const rel = window.XlqyUpdater?.currentRelease?.();
    if (rel) return rel;
  } catch {
    // ignore native bridge lookup errors
  }
  const meta = document
    .querySelector('meta[name="xlqy-sentry-release"]')
    ?.getAttribute("content")
    ?.trim();
  return meta || "xlqy@mobile";
}

function isOutdatedStatus(status: string): boolean {
  const s = (status || "").trim();
  const lower = s.toLowerCase();
  return (
    s.includes("版本已经过期") ||
    s.includes("版本已过期") ||
    s.includes("更新客户端") ||
    lower.includes("outdated") ||
    lower.includes("update your client")
  );
}

const SECTS = [
  {
    prof: 0,
    keyPrefix: "warrior",
    name: "释家 · 武士",
    tag: "近战爆发 · 金刚护体",
    desc: "外功刚猛，气血雄厚，冲锋陷阵一夫当关。",
    bars: [92, 40, 90, 68],
  },
  {
    prof: 1,
    keyPrefix: "mage",
    name: "儒家 · 法师",
    tag: "五行群攻 · 呼风唤雨",
    desc: "执掌火电冰三系玄法，远程范围毁天灭地。",
    bars: [38, 96, 52, 70],
  },
  {
    prof: 2,
    keyPrefix: "taoist",
    name: "道家 · 道士",
    tag: "御剑召唤 · 济世疗伤",
    desc: "通晓符咒剑术与灵兽召唤，攻守兼备续战无双。",
    bars: [64, 82, 76, 78],
  },
];

const POETIC_NAMES = [
  "云起沧澜", "剑指天涯", "清风揽月", "醉卧星河", "烟雨江南",
  "凌霄剑客", "墨染青衫", "听雪寻梅", "逍遥书生", "明月松间",
  "青鸾踏雪", "紫霞仙子", "洛水惊鸿", "星河入梦", "素手抚琴",
];

function AnimatedHeroStage({
  archetype,
  caption,
  hint,
  onTapHero,
}: {
  archetype: string;
  caption: string;
  hint: string;
  onTapHero?: () => void;
}) {
  const [frameUrl, setFrameUrl] = useState<string | null>(null);
  const actionStartRef = useRef<number>(Date.now());
  const prevArchRef = useRef<string>("");

  useEffect(() => {
    let cancelled = false;
    if (prevArchRef.current !== archetype) {
      prevArchRef.current = archetype;
      actionStartRef.current = Date.now();
    }
    preloadHeroArchetype(archetype, () => cancelled).then(() => {
      if (!cancelled) {
        actionStartRef.current = Date.now();
      }
    });
    const timer = window.setInterval(() => {
      const counts = HERO_FRAME_COUNTS[archetype] ?? { standing: 10, action: 20 };
      const now = Date.now();
      const elapsedAction = now - actionStartRef.current;
      const actionTotalMs = counts.action * 80;
      let ref: string;
      if (elapsedAction >= 0 && elapsedAction < actionTotalMs) {
        const idx = Math.min(counts.action - 1, Math.floor(elapsedAction / 80));
        ref = heroFrameRef(archetype, "action", idx);
      } else {
        const standIdx = Math.floor(now / 160) % counts.standing;
        ref = heroFrameRef(archetype, "standing", standIdx);
      }
      const url = getCachedAssetUrl(ref) ?? getCachedAssetUrl(heroFrameRef(archetype, "standing", 0));
      if (url) setFrameUrl(url);
    }, 65);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [archetype]);

  const triggerAction = () => {
    actionStartRef.current = Date.now();
    act("session_hero_voice", archetype);
    onTapHero?.();
  };

  return (
    <div
      className="xm-hero-stage xm-hit"
      data-hit="1"
      data-hud-id="pregame.hero_stage"
      onClick={triggerAction}
    >
      <div className="xm-stage-caption">{caption}</div>
      {frameUrl ? (
        <img className="xm-hero-sprite" src={frameUrl} alt={archetype} />
      ) : (
        <div style={{ fontSize: 13, color: "var(--xm-gold)" }}>正在唤出侠客真身…</div>
      )}
      <div className="xm-hero-pedestal" />
      <div className="xm-stage-hint">{hint}</div>
    </div>
  );
}

export function PregameScreens({ session }: { session: SessionSnap }) {
  const updater = useUpdaterState();
  const isOutdated =
    session.versionGate === "outdated" || isOutdatedStatus(session.status);

  // Strict rule: outdated clients or active in-app hot updates NEVER render the login screen.
  if (isOutdated || updater?.phase === "updating") {
    return <OutdatedUpdateScreen session={session} updater={updater} />;
  }
  if (session.versionGate === "checking") {
    return <VersionCheckingScreen updater={updater} />;
  }
  if (session.screen === "select" || session.screen === "entering") {
    return <CharacterSelectScreen session={session} />;
  }
  if (session.screen === "create") {
    return <CharacterCreateScreen session={session} />;
  }
  return <LoginScreen session={session} updater={updater} />;
}

function VersionCheckingScreen({ updater }: { updater?: NativeUpdaterState }) {
  const bgUrl = useAssetUrl("assets/ui/session/login-background-generated.png");
  const rel = pageReleaseLabel(updater);
  return (
    <div className="xm-pregame" data-hit="1" data-hud-id="version.checking_panel">
      {bgUrl && <img className="xm-pregame-bg" src={bgUrl} alt="" />}
      <div className="xm-pregame-scrim" />
      <div className="xm-pregame-content">
        <div className="xm-brand-col">
          <div className="xm-brand-badge">✦ 统一原生渲染引擎 · 移动触控版</div>
          <h1 className="xm-brand-title">仙侣奇缘 · 贰</h1>
          <div className="xm-brand-sub">正在与服务器核验客户端版本…</div>
          <div style={{ marginTop: 10, fontSize: 12, color: "var(--xm-muted)" }}>
            当前构建：{rel}
          </div>
        </div>
      </div>
    </div>
  );
}

function OutdatedUpdateScreen({
  session,
  updater,
}: {
  session: SessionSnap;
  updater?: NativeUpdaterState;
}) {
  const bgUrl = useAssetUrl("assets/ui/session/login-background-generated.png");
  const autoTriggeredRef = useRef(false);

  useEffect(() => {
    if (autoTriggeredRef.current) return;
    autoTriggeredRef.current = true;
    if (window.XlqyUpdater?.startOnlineUpdate) {
      window.XlqyUpdater.startOnlineUpdate(true);
    }
  }, []);

  const rel = pageReleaseLabel(updater);
  const reason =
    session.outdatedReason ||
    (isOutdatedStatus(session.status) ? session.status : "") ||
    "客户端版本已经过期，请在线更新后进入游戏";
  const isUpdating = updater?.phase === "updating" || updater?.phase === "checking";
  const pct = Math.max(0, Math.min(100, Math.round(updater?.pct ?? 0)));

  const triggerOnlineUpdate = () => {
    if (window.XlqyUpdater?.startOnlineUpdate) {
      window.XlqyUpdater.startOnlineUpdate(true);
    } else {
      window.location.reload();
    }
  };

  return (
    <div className="xm-pregame" data-hit="1" data-hud-id="version.outdated_panel">
      {bgUrl && <img className="xm-pregame-bg" src={bgUrl} alt="" />}
      <div className="xm-pregame-scrim" />
      <div className="xm-pregame-content">
        <div className="xm-brand-col">
          <div className="xm-brand-badge">✦ 在线热更新 · 版本门禁保护</div>
          <h1 className="xm-brand-title">仙侣奇缘 · 贰</h1>
          <div className="xm-brand-sub">检测到新版本协议，更新后即可直接进入江湖</div>
        </div>

        <div className="xm-login-card" data-hud-id="version.card">
          <div className="xm-card-head">
            <h2>{isUpdating ? "正在在线更新客户端" : "需要更新客户端"}</h2>
            <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>
              {updater?.remoteRelease ? `→ ${updater.remoteRelease}` : rel}
            </span>
          </div>

          <div
            style={{
              fontSize: 13,
              lineHeight: 1.5,
              color: "#ffe8a0",
              padding: "8px 10px",
              borderRadius: 8,
              background: "rgba(222,184,92,0.12)",
              border: "1px solid rgba(222,184,92,0.35)",
            }}
            data-hud-id="version.reason"
          >
            {reason}
          </div>

          <div style={{ fontSize: 11, color: "var(--xm-muted)" }}>
            当前版本：{rel}（仅增量下载引擎与变更索引，复用本地 1GB 离线美术包）
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 6, marginTop: 4 }}>
            <div className="xm-bar-track" style={{ height: 12, borderRadius: 6 }}>
              <div
                className="xm-bar-fill"
                style={{
                  width: `${isUpdating ? Math.max(pct, 6) : pct}%`,
                  background: "linear-gradient(90deg, #9c7330, #deb85c)",
                  transition: "width 0.18s linear",
                }}
              />
            </div>
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                fontSize: 12,
                color: "var(--xm-text)",
              }}
              data-hud-id="version.progress_detail"
            >
              <span>{updater?.detail || (isUpdating ? "正在连接更新源…" : "等待开始更新")}</span>
              {isUpdating && <span>{pct}%</span>}
            </div>
          </div>

          <div style={{ display: "flex", gap: 8, marginTop: 6 }}>
            <button
              type="button"
              className="xm-btn xm-btn-gold"
              style={{ flex: 1, minHeight: 42, fontSize: 14 }}
              disabled={isUpdating}
              data-hud-id="version.update_now"
              onClick={triggerOnlineUpdate}
            >
              {isUpdating ? "正在在线更新…" : "立即在线更新"}
            </button>
            <button
              type="button"
              className="xm-btn"
              style={{ minHeight: 42, padding: "0 12px", fontSize: 12 }}
              disabled={isUpdating}
              data-hud-id="version.recheck"
              onClick={() => act("session_recheck_version")}
            >
              重新检测
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

function LoginScreen({
  session,
  updater,
}: {
  session: SessionSnap;
  updater?: NativeUpdaterState;
}) {
  const bgUrl = useAssetUrl("assets/ui/session/login-background-generated.png");
  const [account, setAccount] = useState(session.account);
  const [password, setPassword] = useState(session.password);
  const [showPwd, setShowPwd] = useState(false);

  useEffect(() => {
    setAccount(session.account);
  }, [session.account]);

  useEffect(() => {
    setPassword(session.password);
  }, [session.password]);

  const onAccountInput = (val: string) => {
    setAccount(val);
    act("session_account", val);
  };
  const onPasswordInput = (val: string) => {
    setPassword(val);
    act("session_password", val);
  };
  const submitLogin = () => {
    act("session_login");
  };
  const submitRegister = () => {
    act("session_register");
  };

  return (
    <div className="xm-pregame" data-hit="1">
      {bgUrl && <img className="xm-pregame-bg" src={bgUrl} alt="" />}
      <div className="xm-pregame-scrim" />
      <div className="xm-pregame-content">
        <div className="xm-brand-col">
          <div className="xm-brand-badge">✦ 统一原生渲染引擎 · 移动触控版</div>
          <h1 className="xm-brand-title">仙侣奇缘 · 贰</h1>
          <div className="xm-brand-sub">九州云起 · 仗剑长歌 · 指尖重逢</div>
          <div style={{ marginTop: 8, display: "flex", gap: 8, alignItems: "center", fontSize: 11, color: "var(--xm-muted)" }}>
            <span data-hud-id="login.release_tag">{pageReleaseLabel(updater)}</span>
            {window.XlqyUpdater && (
              <button
                type="button"
                className="xm-btn"
                data-hud-id="login.check_update"
                style={{ minHeight: 24, padding: "0 8px", fontSize: 10 }}
                onClick={() => window.XlqyUpdater?.startOnlineUpdate(false)}
              >
                {updater?.phase === "checking" ? "检测中…" : "↻ 检查更新"}
              </button>
            )}
          </div>
          {updater?.detail && updater.phase !== "idle" && (
            <div style={{ marginTop: 4, fontSize: 11, color: "var(--xm-gold)" }}>
              {updater.detail}
            </div>
          )}
        </div>

        <div className="xm-login-card" data-hud-id="login.panel">
          <div className="xm-card-head">
            <h2>江湖通行证</h2>
            <span style={{ fontSize: 11, color: "var(--xm-jade)" }}>● 专线畅通</span>
          </div>

          <div className="xm-field-row">
            <span className="xm-field-label">账号</span>
            <input
              className="xm-input"
              data-hud-id="login.account"
              type="text"
              maxLength={30}
              disabled={session.busy}
              placeholder="输入通行证账号"
              value={account}
              onInput={(e) => onAccountInput((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => e.key === "Enter" && !session.busy && submitLogin()}
            />
          </div>

          <div className="xm-field-row">
            <span className="xm-field-label">密码</span>
            <input
              className="xm-input"
              data-hud-id="login.password"
              type={showPwd ? "text" : "password"}
              maxLength={30}
              disabled={session.busy}
              placeholder="输入登录密码"
              style={{ paddingRight: 44 }}
              value={password}
              onInput={(e) => onPasswordInput((e.target as HTMLInputElement).value)}
              onKeyDown={(e) => e.key === "Enter" && !session.busy && submitLogin()}
            />
            <button
              type="button"
              className="xm-btn"
              style={{
                position: "absolute",
                right: 5,
                minHeight: 30,
                padding: "0 8px",
                fontSize: 11,
              }}
              onClick={() => setShowPwd(!showPwd)}
            >
              {showPwd ? "隐藏" : "显示"}
            </button>
          </div>

          <div className="xm-check-row">
            <div
              className={`xm-check-pill ${session.rememberAccount ? "on" : ""}`}
              data-hud-id="login.remember"
              onClick={() => !session.busy && act("session_toggle_remember")}
            >
              <span>{session.rememberAccount ? "☑" : "☐"}</span>
              <span>记住账号</span>
            </div>
            <div
              className={`xm-check-pill ${session.rememberLogin ? "on" : ""}`}
              data-hud-id="login.remember_login"
              onClick={() => !session.busy && act("session_toggle_remember_login")}
            >
              <span>{session.rememberLogin ? "☑" : "☐"}</span>
              <span>下次自动登录</span>
            </div>
          </div>

          <button
            type="button"
            className="xm-btn xm-btn-gold"
            data-hud-id="login.submit"
            style={{ minHeight: 44, fontSize: 15 }}
            disabled={session.busy}
            onClick={submitLogin}
          >
            {session.busy ? "正在连接服务器…" : "踏入江湖 · 登录"}
          </button>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
            <button
              type="button"
              className="xm-btn xm-btn-jade"
              data-hud-id="login.register"
              disabled={session.busy}
              onClick={submitRegister}
            >
              注册新账号
            </button>
            {session.busy ? (
              <button
                type="button"
                className="xm-btn xm-btn-danger"
                data-hud-id="login.cancel"
                onClick={() => act("session_back_login")}
              >
                取消连接
              </button>
            ) : (
              <button
                type="button"
                className="xm-btn"
                data-hud-id="login.clear"
                onClick={() => {
                  setAccount("");
                  setPassword("");
                  act("session_clear");
                }}
              >
                清空输入
              </button>
            )}
          </div>

          {session.status && <div className="xm-status-line">{session.status}</div>}
        </div>
      </div>
    </div>
  );
}

function CharacterSelectScreen({ session }: { session: SessionSnap }) {
  const bgUrl = useAssetUrl("assets/ui/session/character-background.jpg");
  const selectedChar = session.characters[session.selected] ?? session.characters[0];
  const [delName, setDelName] = useState("");

  return (
    <div className="xm-pregame" data-hit="1">
      {bgUrl && <img className="xm-pregame-bg" src={bgUrl} alt="" />}
      <div className="xm-pregame-scrim" />
      <div className="xm-pregame-content">
        {selectedChar ? (
          <AnimatedHeroStage
            archetype={selectedChar.archetype}
            caption={`${selectedChar.name} · Lv.${selectedChar.level} ${selectedChar.sectLabel} · ${selectedChar.map || "杭州城"}`}
            hint="轻触侠客预览武学招式"
          />
        ) : (
          <div className="xm-hero-stage">
            <div className="xm-stage-caption">尚无角色 · 请在右侧创建侠客</div>
          </div>
        )}

        <div className="xm-side-card" data-hud-id="select.panel">
          <div className="xm-card-head">
            <h2>选择侠客</h2>
            <span style={{ fontSize: 11, color: "var(--xm-muted)" }}>
              {session.characters.length} / 4 位
            </span>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
            {[0, 1, 2, 3].map((slot) => {
              const ch = session.characters[slot];
              if (!ch) {
                return (
                  <div
                    key={slot}
                    className="xm-slot-card empty"
                    data-hud-id={`select.create_slot.${slot}`}
                    onClick={() => act("session_open_create")}
                  >
                    ＋ 创建新角色
                  </div>
                );
              }
              const isSel = session.selected === slot;
              return (
                <div
                  key={slot}
                  className={`xm-slot-card ${isSel ? "selected" : ""}`}
                  data-hud-id={`select.slot.${slot}`}
                  onClick={() => act("session_select_char", "", slot)}
                >
                  <div>
                    <div style={{ fontSize: 14, fontWeight: 700, color: "#fff6e0" }}>
                      {ch.name}
                    </div>
                    <div style={{ fontSize: 11, color: "var(--xm-muted)", marginTop: 2 }}>
                      {ch.sectLabel} · {ch.genderLabel} · {ch.map || "初入江湖"}
                    </div>
                  </div>
                  <div
                    style={{
                      padding: "3px 8px",
                      borderRadius: 8,
                      background: "rgba(236, 198, 116, 0.16)",
                      color: "var(--xm-gold)",
                      fontSize: 12,
                      fontWeight: 700,
                    }}
                  >
                    Lv.{ch.level}
                  </div>
                </div>
              );
            })}
          </div>

          <button
            type="button"
            className="xm-btn xm-btn-gold"
            data-hud-id="select.enter"
            style={{ minHeight: 44, fontSize: 15, marginTop: 2 }}
            disabled={!selectedChar || session.busy}
            onClick={() => act("session_enter_char")}
          >
            {session.busy ? "正在踏入江湖…" : "进入江湖"}
          </button>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 6 }}>
            <button
              type="button"
              className="xm-btn xm-btn-jade"
              data-hud-id="select.create"
              disabled={session.characters.length >= 4}
              onClick={() => act("session_open_create")}
            >
              新建
            </button>
            <button
              type="button"
              className="xm-btn xm-btn-danger"
              data-hud-id="select.delete"
              disabled={!selectedChar}
              onClick={() => {
                setDelName("");
                act("session_open_delete");
              }}
            >
              删除
            </button>
            <button
              type="button"
              className="xm-btn"
              data-hud-id="select.back"
              onClick={() => act("session_back_login")}
            >
              返回
            </button>
          </div>

          {session.status && <div className="xm-status-line">{session.status}</div>}
        </div>
      </div>

      {session.deletePrompt !== null && selectedChar && (
        <div className="xm-backdrop" onClick={() => act("session_delete_cancel")}>
          <div
            className="xm-login-card"
            data-hud-id="delete.modal"
            style={{ width: 340 }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="xm-card-head">
              <h2>确认删除角色</h2>
            </div>
            <div style={{ fontSize: 12, color: "var(--xm-muted)", lineHeight: 1.5 }}>
              请输入要删除的角色昵称「<b style={{ color: "var(--xm-gold)" }}>{selectedChar.name}</b>」以确认：
            </div>
            <input
              className="xm-input"
              data-hud-id="delete.input"
              type="text"
              value={delName}
              placeholder={selectedChar.name}
              onInput={(e) => {
                const v = (e.target as HTMLInputElement).value;
                setDelName(v);
                act("session_delete_name", v);
              }}
            />
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              <button
                type="button"
                className="xm-btn"
                data-hud-id="delete.cancel"
                onClick={() => act("session_delete_cancel")}
              >
                取消
              </button>
              <button
                type="button"
                className="xm-btn xm-btn-danger"
                data-hud-id="delete.confirm"
                onClick={() => act("session_delete_submit")}
              >
                确认删除
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function CharacterCreateScreen({ session }: { session: SessionSnap }) {
  const bgUrl = useAssetUrl("assets/ui/character-creation/background-generated-v3.png");
  const cloud1Url = useAssetUrl("assets/ui/character-creation/images/cloud-1_f000.png");
  const cloud2Url = useAssetUrl("assets/ui/character-creation/images/cloud-2_f000.png");

  const arch = session.archetype || "warrior-male";
  const isFemale = arch.endsWith("-female");
  const curPrefix = arch.split("-")[0] || "warrior";
  const curSect = SECTS.find((s) => s.keyPrefix === curPrefix) ?? SECTS[0];
  const [name, setName] = useState(session.newCharacterName);

  useEffect(() => {
    setName(session.newCharacterName);
  }, [session.newCharacterName]);

  const pickSectAndGender = (prefix: string, female: boolean) => {
    const key = `${prefix}-${female ? "female" : "male"}`;
    act("session_archetype", key);
  };

  const rollRandomName = () => {
    const base = POETIC_NAMES[Math.floor(Math.random() * POETIC_NAMES.length)];
    const suffix = Math.floor(10 + Math.random() * 89);
    const next = `${base}${suffix}`;
    setName(next);
    act("session_char_name", next);
  };

  const submitCreate = () => {
    act("session_create_submit");
  };

  return (
    <div className="xm-pregame" data-hit="1">
      {bgUrl && <img className="xm-pregame-bg" src={bgUrl} alt="" />}
      {cloud1Url && <img className="xm-cloud" src={cloud1Url} alt="" />}
      {cloud2Url && <img className="xm-cloud c2" src={cloud2Url} alt="" />}
      <div className="xm-pregame-scrim" />

      <div className="xm-pregame-content">
        {/* Left: Sect & Gender Touch Picker */}
        <div
          className="xm-side-card"
          style={{ width: "min(242px, 31vw)" }}
          data-hud-id="create.sect_panel"
        >
          <div className="xm-card-head">
            <h2>选择门派</h2>
          </div>
          {SECTS.map((sect) => {
            const active = sect.keyPrefix === curPrefix;
            return (
              <div
                key={sect.keyPrefix}
                className={`xm-sect-card ${active ? "selected" : ""}`}
                data-hud-id={`create.sect.${sect.keyPrefix}`}
                onClick={() => pickSectAndGender(sect.keyPrefix, isFemale)}
              >
                <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                  <span style={{ fontSize: 14, fontWeight: 700, color: active ? "var(--xm-gold)" : "#fff" }}>
                    {sect.name}
                  </span>
                  {active && <span style={{ fontSize: 11, color: "var(--xm-gold)" }}>✦ 已选</span>}
                </div>
                <span style={{ fontSize: 11, color: "var(--xm-jade)" }}>{sect.tag}</span>
              </div>
            );
          })}

          <div className="xm-seg-row" style={{ marginTop: 2 }}>
            <button
              type="button"
              className={`xm-btn ${!isFemale ? "xm-btn-gold" : ""}`}
              data-hud-id="create.gender.male"
              onClick={() => pickSectAndGender(curPrefix, false)}
            >
              ♂ 男侠
            </button>
            <button
              type="button"
              className={`xm-btn ${isFemale ? "xm-btn-gold" : ""}`}
              data-hud-id="create.gender.female"
              onClick={() => pickSectAndGender(curPrefix, true)}
            >
              ♀ 女侠
            </button>
          </div>
        </div>

        {/* Center: Animated 1:1 Hero Showcase */}
        <AnimatedHeroStage
          archetype={arch}
          caption={`${curSect.name} · ${isFemale ? "女侠" : "男侠"}`}
          hint="点击侠客施展门派绝学"
        />

        {/* Right: Lore, Stats, Name Input & Create CTA */}
        <div
          className="xm-side-card"
          style={{ width: "min(266px, 34vw)" }}
          data-hud-id="create.info_panel"
        >
          <div className="xm-card-head">
            <h2>门派真解</h2>
          </div>
          <div style={{ fontSize: 12, color: "var(--xm-text)", lineHeight: 1.45 }}>
            {curSect.desc}
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "5px 10px", padding: "4px 0" }}>
            {[
              ["外功", curSect.bars[0], "#ef5348"],
              ["内功", curSect.bars[1], "#4ba0f5"],
              ["生存", curSect.bars[2], "#52d1ac"],
              ["机动", curSect.bars[3], "#ecc674"],
            ].map(([label, pct, color]) => (
              <div key={label as string} style={{ display: "flex", flexDirection: "column", gap: 3 }}>
                <div style={{ display: "flex", justifyContent: "space-between", fontSize: 10, color: "var(--xm-muted)" }}>
                  <span>{label}</span>
                  <span>{pct}</span>
                </div>
                <div className="xm-bar-track">
                  <div className="xm-bar-fill" style={{ width: `${pct}%`, background: color as string }} />
                </div>
              </div>
            ))}
          </div>

          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <input
              className="xm-input"
              data-hud-id="create.name"
              type="text"
              maxLength={14}
              placeholder="输入侠客名号"
              value={name}
              onInput={(e) => {
                const v = (e.target as HTMLInputElement).value;
                setName(v);
                act("session_char_name", v);
              }}
              onKeyDown={(e) => e.key === "Enter" && submitCreate()}
            />
            <button
              type="button"
              className="xm-btn"
              data-hud-id="create.random_name"
              style={{ padding: "0 10px", minHeight: 42 }}
              title="随机侠名"
              onClick={rollRandomName}
            >
              🎲
            </button>
          </div>

          <button
            type="button"
            className="xm-btn xm-btn-gold"
            data-hud-id="create.submit"
            style={{ minHeight: 43, fontSize: 15 }}
            onClick={submitCreate}
          >
            踏入江湖
          </button>
          <button
            type="button"
            className="xm-btn"
            data-hud-id="create.cancel"
            style={{ minHeight: 34, fontSize: 12 }}
            onClick={() => act("session_back_select")}
          >
            返回角色选择
          </button>

          {session.status && <div className="xm-status-line">{session.status}</div>}
        </div>
      </div>
    </div>
  );
}
