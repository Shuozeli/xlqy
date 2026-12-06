import { useEffect, useRef, useState } from "preact/hooks";
import { act, MobileSnapshot } from "./bridge";

const CHANNELS = [
  { id: -1, label: "全部" },
  { id: 0, label: "世界" },
  { id: 2, label: "附近" },
  { id: 3, label: "组队" },
  { id: 4, label: "帮派" },
  { id: 5, label: "私聊" },
  { id: 6, label: "系统" },
];

const QUICK_PHRASES = ["组队刷怪啦！", "求大侠带过任务", "收强化宝石", "杭州城集合"];

export function ChatDrawer({
  chat,
  onClose,
}: {
  chat: NonNullable<MobileSnapshot["chat"]>;
  onClose: () => void;
}) {
  const [filterCh, setFilterCh] = useState<number>(-1);
  const [sendCh, setSendCh] = useState<number>(chat.channelId <= 5 ? chat.channelId : 0);
  const [target, setTarget] = useState<string>(chat.target || "");
  const [draft, setDraft] = useState<string>("");
  const listRef = useRef<HTMLDivElement | null>(null);

  const visibleLines = chat.lines.filter((line) => {
    if (filterCh === -1) return true;
    if (filterCh === 6) return line.ch >= 6;
    return line.ch === filterCh;
  });

  useEffect(() => {
    if (listRef.current) {
      listRef.current.scrollTop = listRef.current.scrollHeight;
    }
  }, [visibleLines.length, filterCh]);

  const sendMessage = (textToSend?: string) => {
    const msg = (textToSend ?? draft).trim();
    if (!msg) return;
    if (sendCh === 5 && target.trim()) {
      act("chat_target", target.trim());
    }
    act("chat_send", msg, sendCh);
    if (textToSend === undefined) {
      setDraft("");
    }
  };

  return (
    <div className="xm-backdrop" data-hit="1" onClick={onClose}>
      <div
        className="xm-chat-drawer"
        data-hud-id="sheet.chat"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="xm-sheet-header">
          <span className="xm-sheet-title">江湖传音</span>
          <div className="xm-tabs">
            {CHANNELS.map((ch) => (
              <button
                key={ch.id}
                type="button"
                className={`xm-tab ${filterCh === ch.id ? "active" : ""}`}
                data-hud-id={`chat.tab.${ch.id}`}
                onClick={() => {
                  setFilterCh(ch.id);
                  if (ch.id >= 0 && ch.id <= 5) setSendCh(ch.id);
                }}
              >
                {ch.label}
              </button>
            ))}
          </div>
          <div style={{ display: "flex", gap: 6, alignItems: "center" }}>
            <button
              type="button"
              className="xm-btn"
              data-hud-id="chat.clear"
              style={{ minHeight: 28, padding: "0 8px", fontSize: 11 }}
              onClick={() => act("chat_clear")}
            >
              清屏
            </button>
            <button
              type="button"
              className="xm-close-btn"
              data-hud-id="chat.close"
              onClick={onClose}
            >
              ✕
            </button>
          </div>
        </div>

        <div
          ref={listRef}
          className="xm-scroll"
          style={{ flex: 1, padding: "8px 12px", display: "flex", flexDirection: "column", gap: 6 }}
        >
          {visibleLines.length === 0 ? (
            <div style={{ color: "var(--xm-muted)", fontSize: 12, textAlign: "center", marginTop: 24 }}>
              当前频道暂无消息
            </div>
          ) : (
            visibleLines.map((line, i) => (
              <div
                key={i}
                style={{
                  fontSize: 12.5,
                  lineHeight: 1.45,
                  padding: "5px 8px",
                  borderRadius: 8,
                  background: "rgba(255,255,255,0.035)",
                  wordBreak: "break-word",
                }}
              >
                <span
                  style={{
                    color: line.ch >= 6 ? "#f3b36b" : "var(--xm-gold)",
                    fontWeight: 700,
                    marginRight: 5,
                  }}
                >
                  [{line.chTag}]
                </span>
                {line.from && (
                  <span
                    style={{ color: "var(--xm-jade)", fontWeight: 600, marginRight: 5, cursor: "pointer" }}
                    onClick={() => {
                      setSendCh(5);
                      setTarget(line.from);
                    }}
                  >
                    {line.from}:
                  </span>
                )}
                <span>{line.text}</span>
              </div>
            ))
          )}
        </div>

        {/* Quick Phrases */}
        <div style={{ display: "flex", gap: 5, padding: "4px 10px", overflowX: "auto", flex: "none" }}>
          {QUICK_PHRASES.map((phrase) => (
            <button
              key={phrase}
              type="button"
              className="xm-tab"
              style={{ height: 25, fontSize: 11 }}
              onClick={() => sendMessage(phrase)}
            >
              {phrase}
            </button>
          ))}
        </div>

        {/* Input Row */}
        <div
          style={{
            padding: "8px 10px",
            borderTop: "1px solid rgba(224,188,112,0.18)",
            display: "flex",
            gap: 6,
            alignItems: "center",
            flex: "none",
          }}
        >
          <select
            value={sendCh}
            data-hud-id="chat.send_ch"
            onChange={(e) => setSendCh(Number((e.target as HTMLSelectElement).value))}
            style={{
              height: 38,
              borderRadius: 8,
              background: "rgba(18,24,32,0.95)",
              color: "var(--xm-gold)",
              border: "1px solid var(--xm-border)",
              padding: "0 6px",
              fontSize: 12,
            }}
          >
            <option value={0}>世界</option>
            <option value={1}>本图</option>
            <option value={2}>附近</option>
            <option value={3}>组队</option>
            <option value={4}>帮派</option>
            <option value={5}>私聊</option>
          </select>

          {sendCh === 5 && (
            <input
              className="xm-input"
              data-hud-id="chat.target"
              style={{ width: 88, height: 38, padding: "0 8px", fontSize: 12 }}
              placeholder="私聊对象"
              value={target}
              onInput={(e) => setTarget((e.target as HTMLInputElement).value)}
            />
          )}

          <input
            className="xm-input"
            data-hud-id="chat.input"
            style={{ flex: 1, height: 38 }}
            placeholder="输入聊天内容…"
            value={draft}
            onInput={(e) => setDraft((e.target as HTMLInputElement).value)}
            onKeyDown={(e) => e.key === "Enter" && sendMessage()}
          />

          <button
            type="button"
            className="xm-btn xm-btn-gold"
            data-hud-id="chat.send"
            style={{ minHeight: 38, padding: "0 14px" }}
            onClick={() => sendMessage()}
          >
            发送
          </button>
        </div>
      </div>
    </div>
  );
}
