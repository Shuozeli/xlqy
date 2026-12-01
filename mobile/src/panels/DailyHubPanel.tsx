// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade. Wired into the HUD in M3.
// Five-tab daily activity hub and quest log panel.

import { useEffect, useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';

export interface DailyHubPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

type DailyTab = 'overview' | 'sign' | 'commissions' | 'quests' | 'offline';

export function DailyHubPanel({ driver, snap, onClose }: DailyHubPanelProps) {
  const [tab, setTab] = useState<DailyTab>('overview');
  const welfare = snap.view.play?.welfare;
  const afk = snap.view.play?.afk;
  const tasks = snap.view.play?.tasks;

  useEffect(() => {
    driver.act((f) => {
      f.welfare_open();
      f.afk_open();
    });
  }, [driver]);

  const points = welfare?.points ?? 0;
  const signedIn = Boolean(welfare?.signed_today);
  const ratio = Math.max(0, Math.min(1, points / 100));

  const chests = Array.from(welfare?.chest_points ?? []).map((req, tier) => ({
    tier,
    req,
    state: welfare?.chest_states[tier] ?? 0,
    reward: welfare?.chest_contents[tier] ?? '活跃宝箱',
  }));

  const handleClaimChest = (tier: number) => driver.act((f) => f.welfare_claim_chest(tier));
  const handleSignIn = () => driver.act((f) => f.welfare_sign_in());

  return (
    <div className="panel-backdrop" data-panel="daily" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">每日活动</span>
            <div className="panel-tabs">
              {(
                [
                  ['overview', '今日总览'],
                  ['sign', '每日签到'],
                  ['commissions', '每日委托'],
                  ['quests', '活跃任务'],
                  ['offline', '离线收益'],
                ] as const
              ).map(([id, label]) => (
                <button
                  key={id}
                  type="button"
                  className={`panel-tab ${tab === id ? 'active' : ''}`}
                  onClick={() => setTab(id)}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
          <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="panel-body">
          {tab === 'overview' && (
            <>
              <div className="ti-card" style={{ width: 210, padding: 16, display: 'flex', flexDirection: 'column', alignItems: 'center', justifyContent: 'center', gap: 10 }}>
                <svg width="112" height="112" viewBox="0 0 120 120">
                  <circle cx="60" cy="60" r="48" fill="none" stroke="rgba(255,255,255,0.08)" strokeWidth="10" />
                  <circle
                    cx="60"
                    cy="60"
                    r="48"
                    fill="none"
                    stroke="#66a684"
                    strokeWidth="10"
                    strokeLinecap="round"
                    strokeDasharray={`${ratio * 301.6} 301.6`}
                    transform="rotate(-90 60 60)"
                  />
                  <text x="60" y="57" textAnchor="middle" fill="#eceef2" fontSize="24" fontWeight="700">
                    {points}
                  </text>
                  <text x="60" y="75" textAnchor="middle" fill="#9fa5b2" fontSize="11">
                    今日活跃度 / 100
                  </text>
                </svg>
                <button
                  type="button"
                  className={`ti-btn ${signedIn ? '' : 'ti-btn-primary'}`}
                  disabled={signedIn}
                  onClick={handleSignIn}
                  style={{ width: '100%' }}
                >
                  {signedIn ? '今日已签到' : '立即每日签到'}
                </button>
              </div>
              <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8 }}>
                <div style={{ fontSize: 11.5, color: 'var(--ink-secondary)', fontWeight: 600 }}>阶段活跃宝箱</div>
                {chests.map((c) => (
                  <div
                    key={c.tier}
                    className="ti-card"
                    style={{ padding: '10px 12px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 10 }}
                  >
                    <div>
                      <div style={{ fontWeight: 600 }}>
                        <span className="tabular" style={{ color: 'var(--accent-sage)' }}>{c.req} 活跃</span> · {c.reward}
                      </div>
                      <div style={{ fontSize: 11, color: 'var(--ink-secondary)' }}>
                        {c.state === 2 ? '已领取' : c.state === 1 ? '已达成，点击立即领取' : `还差 ${Math.max(0, c.req - points)} 点`}
                      </div>
                    </div>
                    <button
                      type="button"
                      className={`ti-btn ${c.state === 1 ? 'ti-btn-primary' : ''}`}
                      disabled={c.state !== 1}
                      onClick={() => handleClaimChest(c.tier)}
                    >
                      {c.state === 2 ? '已领' : c.state === 1 ? '领取' : '未达成'}
                    </button>
                  </div>
                ))}
              </div>
            </>
          )}

          {tab === 'sign' && (
            <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 12, justifyContent: 'center', alignItems: 'center' }}>
              <div style={{ fontSize: 16, fontWeight: 700 }}>本月累计签到</div>
              <div style={{ color: 'var(--ink-secondary)', fontSize: 12.5 }}>
                每日签到即可领取活跃度、银两与洗练材料。
              </div>
              <button
                type="button"
                className={`ti-btn ${signedIn ? '' : 'ti-btn-primary'}`}
                disabled={signedIn}
                onClick={handleSignIn}
                style={{ height: 40, padding: '0 28px', fontSize: 14 }}
              >
                {signedIn ? '今日已完成签到' : '点击今日签到'}
              </button>
            </div>
          )}

          {tab === 'commissions' && (
            <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {Array.from(afk?.commission_targets ?? []).map((target, i) => ({
                target,
                map: afk?.commission_maps[i] ?? '',
                progress: afk?.commission_progress[i] ?? 0,
                required: afk?.commission_required[i] ?? 1,
                reward: afk?.commission_rewards[i] ?? '',
              })              ).map((c, i) => (
                <div key={i} className="ti-card" style={{ padding: '10px 14px', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <div>
                    <div style={{ fontWeight: 600 }}>{c.target} <span style={{ color: 'var(--ink-secondary)', fontWeight: 400 }}>· {c.map}</span></div>
                    <div style={{ fontSize: 11, color: 'var(--accent-sand)', marginTop: 2 }}>{c.reward}</div>
                  </div>
                  <span className="tabular" style={{ fontWeight: 700, color: c.progress >= c.required ? 'var(--accent-sage)' : 'var(--ink-primary)' }}>
                    {c.progress} / {c.required}
                  </span>
                </div>
              ))}
            </div>
          )}

          {tab === 'quests' && (
            <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 8 }}>
              {(tasks?.titles ?? []).map((title, i) => ({
                title,
                objective: tasks?.objectives[i] ?? '',
                npc: tasks?.npcs[i] ?? '',
              })              ).map((q, i) => (
                <div key={i} className="ti-card" style={{ padding: '10px 14px', display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <div>
                    <div style={{ fontWeight: 600 }}>{q.title}</div>
                    <div style={{ fontSize: 11.5, color: 'var(--ink-secondary)', marginTop: 2 }}>{q.objective}</div>
                  </div>
                  {q.npc && <span style={{ fontSize: 11, color: 'var(--accent-blue)' }}>{q.npc}</span>}
                </div>
              ))}
            </div>
          )}

          {tab === 'offline' && (
            <div style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 12, justifyContent: 'center', alignItems: 'center' }}>
              <div style={{ fontSize: 15, fontWeight: 700 }}>离线挂机收益</div>
              <div style={{ fontSize: 12.5, color: 'var(--ink-secondary)' }}>
                {afk?.offline_enabled
                    ? `离线挂机开启中 · 每小时 ${afk.gold_per_hour} 金钱`
                    : '开启后下线期间将按当前练级效率自动结算经验与金钱'}
              </div>
              <button
                type="button"
                className="ti-btn ti-btn-primary"
                onClick={() => driver.act((f) => f.afk_set_offline(!(afk?.offline_enabled ?? false)))}
              >
                {afk?.offline_enabled ? '关闭离线挂机' : '开启离线挂机'}
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
