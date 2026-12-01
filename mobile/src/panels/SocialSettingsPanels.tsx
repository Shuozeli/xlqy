// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Landscape social / chat drawer and the settings panel.

import { useEffect, useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';

export interface SocialChatPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

const CHANNELS = [
  { id: 0, label: '世界' },
  { id: 2, label: '附近' },
  { id: 3, label: '队伍' },
  { id: 4, label: '帮派' },
];

export function SocialChatPanel({ driver, snap, onClose }: SocialChatPanelProps) {
  const [channel, setChannel] = useState(0);
  const [draft, setDraft] = useState('');
  const chatLines = snap.view.play?.chat ?? [];
  const friends = snap.view.sheet?.friends ?? [];
  const nearby = snap.view.play?.social.nearby_players ?? [];

  const handleSend = (ev: Event) => {
    ev.preventDefault();
    const text = draft.trim();
    if (!text) return;
    driver.act((f) => f.send_chat(channel, text, ''));
    setDraft('');
  };

  return (
    <div className="panel-backdrop" data-panel="social" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">江湖传音与社交</span>
            <div className="panel-tabs">
              {CHANNELS.map((ch) => (
                <button
                  key={ch.id}
                  type="button"
                  className={`panel-tab ${channel === ch.id ? 'active' : ''}`}
                  onClick={() => setChannel(ch.id)}
                >
                  {ch.label}
                </button>
              ))}
            </div>
          </div>
          <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="panel-body">
          {/* Chat log + input */}
          <div style={{ flex: 1.4, display: 'flex', flexDirection: 'column', gap: 8, minWidth: 0 }}>
            <div className="ti-card scroll-col" style={{ flex: 1, padding: 10, display: 'flex', flexDirection: 'column', gap: 5 }}>
              {chatLines.map((line, idx) => (
                <div key={idx} style={{ fontSize: 12, color: 'var(--ink-primary)' }}>
                  {line}
                </div>
              ))}
            </div>
            <form onSubmit={handleSend} style={{ display: 'flex', gap: 8 }}>
              <input
                className="ti-input"
                value={draft}
                onInput={(e) => setDraft((e.currentTarget as HTMLInputElement).value)}
                placeholder="输入聊天内容…"
              />
              <button
                type="submit"
                className="ti-btn ti-btn-primary"
                style={{ height: 36, padding: '0 16px', flexShrink: 0, whiteSpace: 'nowrap' }}
              >
                发送
              </button>
            </form>
          </div>

          {/* Friends & Nearby */}
          <div className="scroll-col" style={{ width: 210, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 6 }}>
            <div style={{ fontSize: 11.5, fontWeight: 600, color: 'var(--ink-secondary)' }}>
              好友与附近 ({friends.length + nearby.length})
            </div>
            {friends.map((fr, i) => (
              <div key={`f-${i}`} className="ti-card" style={{ padding: '7px 10px', display: 'flex', justifyContent: 'space-between' }}>
                <span>{fr.name}</span>
                <span style={{ fontSize: 10.5, color: 'var(--accent-sage)' }}>{fr.presence}</span>
              </div>
            ))}
            {nearby.map((nb, i) => (
              <div key={`n-${i}`} className="ti-card" style={{ padding: '7px 10px', display: 'flex', justifyContent: 'space-between' }}>
                <span>{nb.name}</span>
                <span style={{ fontSize: 10.5, color: 'var(--ink-secondary)' }}>附近</span>
              </div>
            ))}
            {friends.length === 0 && nearby.length === 0 && (
              <div style={{ fontSize: 11.5, color: 'var(--ink-muted)' }}>当前暂无在线好友或附近侠客</div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

export interface SettingsPanelProps {
  driver: GameDriver;
  /** Frame rate and one line of renderer status (page cache), read when the panel opens. */
  readStatus: () => { fps: number; status: string };
  onClose: () => void;
}

export function SettingsPanel({ driver, readStatus, onClose }: SettingsPanelProps) {
  const [{ fps, status }, setStatus] = useState(readStatus);
  useEffect(() => {
    const timer = window.setInterval(() => setStatus(readStatus()), 1000);
    return () => window.clearInterval(timer);
  }, [readStatus]);
  return (
    <div className="panel-backdrop" data-panel="settings" onClick={onClose}>
      <div className="panel-window ti-sheet" style={{ maxWidth: 560, height: 'auto', maxHeight: '86vh' }} onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <span className="panel-title">设置</span>
          <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="panel-body" style={{ flexDirection: 'column', gap: 12 }}>
          {/* No view zoom: the atlas is drawn 1:1 at the 0.84 render scale, and a wider
              view would raise the page working set past the device budget. The server URL is
              build configuration (src/app/config.ts), not an in-app setting. */}
          <div className="ti-card" style={{ padding: 12, display: 'flex', justifyContent: 'space-between', alignItems: 'center', fontSize: 11.5 }}>
            <div>
              <div style={{ fontWeight: 600, color: 'var(--accent-sage)' }}>● 资源状态（全部随安装包，无需下载）</div>
              <div className="tabular" data-settings-status style={{ color: 'var(--ink-secondary)', marginTop: 2 }}>
                {status ? `${status} · ` : ''}帧率：{fps} FPS
              </div>
            </div>
            <button
              type="button"
              className="ti-btn ti-btn-coral"
              data-action="logout"
              onClick={() => {
                driver.act((f) => f.logout());
                onClose();
              }}
            >
              退出登录
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
