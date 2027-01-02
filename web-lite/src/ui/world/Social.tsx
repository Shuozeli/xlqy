import { useEffect, useState } from 'preact/hooks';
import type { PlayView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Sheet } from './Sheets';

type SocialTab = 'friends' | 'team' | 'guild' | 'nearby';

/** 社交: 好友, 队伍, 帮派, 附近玩家 & 交易. */
export function SocialSheet({
  driver,
  play,
  sheet,
  extras,
  initialTab = 'friends',
  onWhisper,
  onOpenVending,
  onClose,
}: {
  driver: GameDriver;
  play: PlayView;
  sheet: SheetView;
  extras?: ExtrasData | null;
  initialTab?: SocialTab;
  onWhisper: (name: string) => void;
  onOpenVending?: () => void;
  onClose: () => void;
}) {
  const [tab, setTab] = useState<SocialTab>(initialTab);
  useEffect(() => setTab(initialTab), [initialTab]);
  const [nameInput, setNameInput] = useState('');
  const [guildName, setGuildName] = useState('');
  const [noticeText, setNoticeText] = useState('');
  const [donateGold, setDonateGold] = useState('');
  const [reason, setReason] = useState('');
  const [rankInputs, setRankInputs] = useState<Record<number, string>>({});
  const [titleInputs, setTitleInputs] = useState<Record<number, string>>({});
  const social = play.social;
  const team = social.team;
  const guild = social.guild;
  const trade = social.trade;
  const reqCount =
    social.friend_requests.length +
    team.invitations.length +
    team.applications.length +
    guild.invitations.length +
    guild.applications.length +
    trade.invitations.length;

  return (
    <Sheet name="social" title={`社交${reqCount ? ` (${reqCount})` : ''}`} onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'friends' ? 'chip on' : 'chip'} data-tab="friends" onClick={() => setTab('friends')}>
          好友 {sheet.friends.length}
        </button>
        <button class={tab === 'team' ? 'chip on' : 'chip'} data-tab="team" onClick={() => setTab('team')}>
          队伍 {team.members.length}
        </button>
        <button class={tab === 'guild' ? 'chip on' : 'chip'} data-tab="guild" onClick={() => setTab('guild')}>
          帮派
        </button>
        <button class={tab === 'nearby' ? 'chip on' : 'chip'} data-tab="nearby" onClick={() => setTab('nearby')}>
          附近 {social.nearby_players.length}
        </button>
      </div>

      {tab === 'friends' && (
        <>
          <form
            class="choices"
            style={{ marginBottom: '8px' }}
            onSubmit={(e) => {
              e.preventDefault();
              if (!nameInput.trim()) return;
              driver.act((f) => f.friend_add(nameInput.trim()));
              setNameInput('');
            }}
          >
            <input class="chip" style={{ flex: 1 }} name="friend-name" placeholder="输入角色名加好友" value={nameInput} onInput={(e) => setNameInput(e.currentTarget.value)} />
            <button class="chip" type="submit" data-action="friend-add">添加</button>
          </form>
          {social.friend_requests.map((req) => (
            <div key={req} class="quest" data-friend-request={req}>
              <p>{req} 请求加你为好友</p>
              <div class="choices">
                <button class="chip on" data-action="friend-accept" onClick={() => driver.act((f) => f.friend_decision(req, true))}>同意</button>
                <button class="chip" data-action="friend-reject" onClick={() => driver.act((f) => f.friend_decision(req, false))}>拒绝</button>
              </div>
            </div>
          ))}
          {sheet.friends.length === 0 && <p class="meta">暂无好友</p>}
          {sheet.friends.map((fr) => (
            <div key={fr.name} class="list row" data-friend={fr.name} style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
              <span style={{ flex: 1 }}>
                <span class="name">{fr.name}</span>
                <span class="meta"> · {fr.presence}</span>
              </span>
              <button class="chip" data-action="friend-whisper" onClick={() => onWhisper(fr.name)}>私聊</button>
              <button class="chip" data-action="friend-invite" onClick={() => driver.act((f) => f.team_invite(fr.name))}>邀队</button>
              <button class="chip" onClick={() => driver.act((f) => f.friend_extra(fr.name, 0, true))}>查</button>
              <button class="chip" data-action="friend-remove" onClick={() => driver.act((f) => f.friend_remove(fr.name))}>删</button>
            </div>
          ))}
          <div class="choices" style={{ marginTop: '8px' }}>
            <button class="chip" disabled={!nameInput.trim()} onClick={() => { driver.act((f) => f.friend_extra(nameInput.trim(), 0, true)); }}>查询</button>
            <button class="chip" disabled={!nameInput.trim()} onClick={() => { driver.act((f) => f.friend_extra(nameInput.trim(), 1, true)); setNameInput(''); }}>记仇</button>
            <button class="chip" disabled={!nameInput.trim()} onClick={() => { driver.act((f) => f.friend_extra(nameInput.trim(), 2, true)); setNameInput(''); }}>拉黑</button>
          </div>
          {extras && extras.enemies.length > 0 && (
            <>
              <p class="meta" style={{ marginTop: '8px' }}><b>仇人（{extras.enemies.length}）</b></p>
              {extras.enemies.map((e) => (
                <div key={e.name} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
                  <span style={{ flex: 1 }} class="name">{e.name} <span class="meta">{e.presence}</span></span>
                  <button class="chip" onClick={() => driver.act((f) => f.friend_extra(e.name, 1, false))}>移出</button>
                </div>
              ))}
            </>
          )}
          {extras && extras.blocked.length > 0 && (
            <>
              <p class="meta" style={{ marginTop: '8px' }}><b>黑名单（{extras.blocked.length}）</b></p>
              {extras.blocked.map((b) => (
                <div key={b.name} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
                  <span style={{ flex: 1 }} class="name">{b.name} <span class="meta">{b.presence}</span></span>
                  <button class="chip" onClick={() => driver.act((f) => f.friend_extra(b.name, 2, false))}>解除</button>
                </div>
              ))}
            </>
          )}
        </>
      )}

      {tab === 'team' && (
        <>
          {team.invitations.map((leader) => (
            <div key={leader} class="quest" data-team-invite={leader}>
              <p>{leader} 邀请你入队</p>
              <div class="choices">
                <button class="chip on" onClick={() => driver.act((f) => f.team_decision(leader, true))}>同意</button>
                <button class="chip" onClick={() => driver.act((f) => f.team_decision(leader, false))}>拒绝</button>
              </div>
            </div>
          ))}
          {team.applications.map((app) => (
            <div key={app} class="quest" data-team-app={app}>
              <p>{app} 申请入队</p>
              <div class="choices">
                <button class="chip on" onClick={() => driver.act((f) => f.team_application_decision(app, true))}>同意</button>
                <button class="chip" onClick={() => driver.act((f) => f.team_application_decision(app, false))}>拒绝</button>
              </div>
            </div>
          ))}
          <form
            class="choices"
            style={{ marginBottom: '8px' }}
            onSubmit={(e) => {
              e.preventDefault();
              if (!nameInput.trim()) return;
              driver.act((f) => f.team_invite(nameInput.trim()));
              setNameInput('');
            }}
          >
            <input class="chip" style={{ flex: 1 }} name="team-invite-name" placeholder="输入角色名邀队" value={nameInput} onInput={(e) => setNameInput(e.currentTarget.value)} />
            <button class="chip" type="submit" data-action="team-invite">邀请</button>
          </form>
          {!team.in_team ? (
            <div class="choices">
              <button class="primary" data-action="team-create" onClick={() => driver.act((f) => f.team_create())}>创建队伍</button>
              <button class="chip" disabled={!nameInput.trim()} onClick={() => { driver.act((f) => f.team_extra(0, nameInput.trim(), 0)); setNameInput(''); }}>申请入队</button>
            </div>
          ) : (
            <>
              <div class="choices" style={{ marginBottom: '6px' }}>
                <button class="chip" onClick={() => driver.act((f) => f.team_extra(1, '', 0))}>经验独享</button>
                <button class="chip" onClick={() => driver.act((f) => f.team_extra(1, '', 1))}>经验共享</button>
                <button class="chip" onClick={() => driver.act((f) => f.team_extra(2, '', 0))}>物品个人</button>
                <button class="chip" onClick={() => driver.act((f) => f.team_extra(2, '', 1))}>物品自由</button>
                <button class="chip" onClick={() => driver.act((f) => f.team_extra(2, '', 2))}>物品轮流</button>
              </div>
              {team.members.map((m, i) => (
                <div key={m.name} class="quest" data-team-member={m.name}>
                  <header>
                    <b>{m.name}</b>
                    <span class="meta">{m.level}级{m.presence ? ` · ${m.presence}` : ''}{m.note ? ` · ${m.note}` : ''}</span>
                  </header>
                  {m.name !== sheet.name && (
                    <div class="choices">
                      <button class="chip" onClick={() => driver.act((f) => f.team_extra(3, m.name, 0))}>属性</button>
                      <button class="chip" onClick={() => driver.act((f) => f.team_extra(4, m.name, 0))}>坐标</button>
                      <button class="chip" onClick={() => driver.act((f) => f.team_extra(5, m.name, 0))}>装备</button>
                      {team.is_leader && (
                        <>
                          <button class="chip" data-action="team-transfer" onClick={() => driver.act((f) => f.team_transfer(i))}>转队长</button>
                          <button class="chip" data-action="team-kick" onClick={() => driver.act((f) => f.team_kick(i))}>踢出</button>
                        </>
                      )}
                    </div>
                  )}
                </div>
              ))}
              <button class="ghost" style={{ marginTop: '8px' }} data-action="team-leave" onClick={() => driver.act((f) => f.team_leave())}>离开队伍</button>
            </>
          )}
        </>
      )}

      {tab === 'guild' && (
        <>
          {guild.invitations.map((gName) => (
            <div key={gName} class="quest" data-guild-invite={gName}>
              <p>帮派「{gName}」邀请你加入</p>
              <div class="choices">
                <button class="chip on" onClick={() => driver.act((f) => f.guild_invitation_decision(gName, true))}>同意</button>
                <button class="chip" onClick={() => driver.act((f) => f.guild_invitation_decision(gName, false))}>拒绝</button>
              </div>
            </div>
          ))}
          {guild.applications.map((app) => (
            <div key={app} class="quest" data-guild-app={app}>
              <p>{app} 申请加入帮派</p>
              <div class="choices">
                <button class="chip on" onClick={() => driver.act((f) => f.guild_application_decision(app, true))}>同意</button>
                <button class="chip" onClick={() => driver.act((f) => f.guild_application_decision(app, false))}>拒绝</button>
              </div>
            </div>
          ))}
          {guild.result && <p class="meta" data-guild-result>{guild.result}</p>}
          {!guild.joined ? (
            <>
              <p class="meta">当前尚未加入帮派</p>
              <div class="choices" style={{ marginTop: '6px' }}>
                <input class="chip" style={{ flex: 1 }} placeholder="帮派名或官员名" value={guildName} onInput={(e) => setGuildName(e.currentTarget.value)} />
                <button class="chip on" disabled={!guildName.trim()} onClick={() => { driver.act((f) => f.guild_extra('create', guildName.trim(), '')); setGuildName(''); }}>创建帮派</button>
                <button class="chip" disabled={!guildName.trim()} onClick={() => { driver.act((f) => f.guild_extra('apply', guildName.trim(), '')); setGuildName(''); }}>申请入帮</button>
                <button class="chip" disabled={!guildName.trim()} onClick={() => driver.act((f) => f.guild_extra('inspect', guildName.trim(), ''))}>查询</button>
              </div>
            </>
          ) : (
            <>
              <div class="quest">
                <header><b>{guild.name}</b></header>
                {guild.info.map((row) => <p key={row.label} class="meta">{row.label}：{row.value}</p>)}
              </div>
              <div class="choices" style={{ marginBottom: '8px' }}>
                <input class="chip" style={{ flex: 1 }} name="guild-invite-name" placeholder="邀请玩家入帮" value={nameInput} onInput={(e) => setNameInput(e.currentTarget.value)} />
                <button class="chip" data-action="guild-invite" onClick={() => { if (nameInput.trim()) { driver.act((f) => f.guild_invite(nameInput.trim())); setNameInput(''); } }}>邀请</button>
              </div>
              <div class="choices" style={{ marginBottom: '8px' }}>
                <input class="chip" style={{ flex: 1 }} name="guild-donate" inputMode="numeric" placeholder="捐献银两" value={donateGold} onInput={(e) => setDonateGold(e.currentTarget.value.replace(/\D/g, ''))} />
                <button class="chip" data-action="guild-donate" disabled={!Number(donateGold)} onClick={() => { driver.act((f) => f.guild_donate(Number(donateGold))); setDonateGold(''); }}>捐献</button>
              </div>
              <p class="meta"><b>帮派公告</b></p>
              {guild.notices.map((n, i) => (
                <div key={i} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '6px' }}>
                  <span style={{ flex: 1 }}>{n}</span>
                  <button class="chip" onClick={() => driver.act((f) => f.guild_delete_notice(i))}>删</button>
                </div>
              ))}
              <div class="choices" style={{ margin: '8px 0' }}>
                <input class="chip" style={{ flex: 1 }} name="guild-notice" placeholder="发布新公告" value={noticeText} onInput={(e) => setNoticeText(e.currentTarget.value)} />
                <button class="chip" data-action="guild-publish" onClick={() => { if (noticeText.trim()) { driver.act((f) => f.guild_publish_notice(noticeText.trim())); setNoticeText(''); } }}>发布</button>
              </div>
              <p class="meta"><b>管理原因（可选）</b></p>
              <input class="chip" style={{ width: '100%', marginBottom: '8px' }} name="guild-reason" placeholder="踢出/转帮主/退帮原因" value={reason} onInput={(e) => setReason(e.currentTarget.value)} />
              <p class="meta"><b>成员（{guild.members.length}）</b></p>
              {guild.members.map((m, i) => (
                <div key={m.name} class="quest" data-guild-member={m.name}>
                  <header>
                    <b>{m.name}</b>
                    <span class="meta">{m.level}级 · {m.presence}{m.note ? ` · ${m.note}` : ''}</span>
                  </header>
                  <div class="choices">
                    <input class="chip" style={{ width: '82px' }} placeholder="职位" value={rankInputs[i] ?? ''} onInput={(e) => setRankInputs({ ...rankInputs, [i]: e.currentTarget.value })} />
                    <button class="chip" onClick={() => driver.act((f) => f.guild_assign_rank(i, rankInputs[i] ?? ''))}>设职</button>
                    <input class="chip" style={{ width: '82px' }} placeholder="称号" value={titleInputs[i] ?? ''} onInput={(e) => setTitleInputs({ ...titleInputs, [i]: e.currentTarget.value })} />
                    <button class="chip" onClick={() => driver.act((f) => f.guild_assign_title(i, titleInputs[i] ?? ''))}>称号</button>
                    <button class="chip" onClick={() => driver.act((f) => f.guild_transfer_master(i, reason))}>传帮主</button>
                    <button class="chip" onClick={() => driver.act((f) => f.guild_kick(i, reason))}>踢出</button>
                  </div>
                </div>
              ))}
              <div class="choices">
                <button class="ghost" data-action="guild-leave" onClick={() => driver.act((f) => f.guild_leave(reason))}>退出帮派</button>
                <button class="chip" style={{ color: 'var(--danger)' }} onClick={() => driver.act((f) => f.guild_extra('dissolve', '', reason))}>解散帮派</button>
              </div>
            </>
          )}
        </>
      )}

      {tab === 'nearby' && (
        <>
          {trade.invitations.map((req) => (
            <div key={req} class="quest" data-trade-invite={req}>
              <p>{req} 请求与你交易</p>
              <div class="choices">
                <button class="chip on" onClick={() => driver.act((f) => f.trade_decision(req, true))}>接受交易</button>
                <button class="chip" onClick={() => driver.act((f) => f.trade_decision(req, false))}>拒绝</button>
              </div>
            </div>
          ))}
          {social.nearby_players.length === 0 && <p class="meta">附近没有其他玩家</p>}
          {social.nearby_players.map((p, i) => {
            const baseName = p.name.replace(/\[[^\]]+\]$/, '');
            return (
              <div key={p.name} class="quest" data-nearby-player={p.name}>
                <header>
                  <b>{p.name}</b>
                  <span class="meta">{p.level}级</span>
                </header>
                <div class="choices">
                  <button class="chip" onClick={() => driver.act((f) => f.friend_add(baseName))}>加好友</button>
                  <button class="chip" onClick={() => driver.act((f) => f.team_invite(baseName))}>邀队</button>
                  <button class="chip" onClick={() => driver.act((f) => f.trade_request(i))}>交易</button>
                  <button class="chip" onClick={() => { driver.act((f) => f.vending_view_nearby(i)); onOpenVending?.(); }}>逛摊</button>
                </div>
              </div>
            );
          })}
        </>
      )}
    </Sheet>
  );
}

/** 面对面交易 window (auto-opens while `play.social.trade.active`). */
export function TradeSheet({ driver, play, sheet }: { driver: GameDriver; play: PlayView; sheet: SheetView }) {
  const trade = play.social.trade;
  const [gold, setGold] = useState('');
  return (
    <Sheet name="trade" title={`交易 · ${trade.partner}`} onClose={() => driver.act((f) => f.trade_cancel())}>
      {trade.reason && <p class="status">{trade.reason}</p>}
      <div class="quest">
        <header>
          <b>我方（{trade.mine.gold}）</b>
          <span class="meta">{trade.mine.confirmed ? '已确认' : trade.mine.locked ? '已锁定' : '编辑中'}</span>
        </header>
        {trade.mine.items.map((item) => (
          <div key={item.slot} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
            <span class="slot"><IconCanvas iconKey={`item:${item.icon_id || item.name}`} label={item.name} /></span>
            <span style={{ flex: 1 }}>{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</span>
            <button class="chip" disabled={trade.mine.locked} onClick={() => driver.act((f) => f.trade_remove_item(item.slot))}>撤下</button>
          </div>
        ))}
        <div class="choices" style={{ marginTop: '6px' }}>
          <input class="chip" style={{ flex: 1 }} name="trade-gold" inputMode="numeric" placeholder="交易银两" value={gold} onInput={(e) => setGold(e.currentTarget.value.replace(/\D/g, ''))} />
          <button class="chip" disabled={trade.mine.locked} onClick={() => driver.act((f) => f.trade_gold(Number(gold) || 0))}>设银两</button>
        </div>
      </div>
      <div class="quest">
        <header>
          <b>对方 {trade.partner}（{trade.theirs.gold}）</b>
          <span class="meta">{trade.theirs.confirmed ? '已确认' : trade.theirs.locked ? '已锁定' : '编辑中'}</span>
        </header>
        {trade.theirs.items.length === 0 && <p class="meta">暂未放入物品</p>}
        {trade.theirs.items.map((item) => (
          <p key={item.slot} class="meta">{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</p>
        ))}
      </div>
      <div class="choices" style={{ marginBottom: '8px' }}>
        {!trade.mine.locked ? (
          <button class="chip on" data-action="trade-lock" onClick={() => driver.act((f) => f.trade_lock())}>锁定</button>
        ) : (
          <button class="chip" data-action="trade-unlock" onClick={() => driver.act((f) => f.trade_unlock())}>解锁</button>
        )}
        <button class="primary" data-action="trade-confirm" disabled={!trade.mine.locked || !trade.theirs.locked || trade.mine.confirmed} onClick={() => driver.act((f) => f.trade_confirm())}>
          确认交易
        </button>
        <button class="ghost" data-action="trade-cancel" onClick={() => driver.act((f) => f.trade_cancel())}>取消</button>
      </div>
      {!trade.mine.locked && (
        <>
          <p class="meta">从背包添加物品</p>
          {sheet.bag.map((item) => (
            <div key={item.slot} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
              <span style={{ flex: 1 }} class="name">{item.name}{item.quantity > 1 ? ` ×${item.quantity}` : ''}</span>
              <button class="chip" onClick={() => driver.act((f) => f.trade_offer_item(item.slot))}>放入</button>
            </div>
          ))}
        </>
      )}
    </Sheet>
  );
}
