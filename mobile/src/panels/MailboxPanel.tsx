// 邮箱 panel (menu row 邮箱 button): the mails the server keeps for this
// character, newest first. Activity rewards arrive as attachments and wait
// here until 领取 (one mail) or 一键领取; 删除已读 clears read mails with
// nothing left to claim. The server owns every rule and answers each request
// with one complete status (play.mailbox); the panel only sends requests.
//
// Review hooks: data-mail-id on rows and the 领取 button, data-action
// mail-claim / mail-claim-all / mail-delete-read, data-mail-empty,
// data-mail-message.

import { useEffect, useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';
import './mailbox.css';

export interface MailboxPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

interface MailRow {
  id: number;
  title: string;
  body: string;
  sender: string;
  sentMs: number;
  read: boolean;
  claimed: boolean;
  claimable: boolean;
  rewards: string[];
}

/** `MM-DD HH:mm` in local time; empty for a missing time. */
export function mailDate(ms: number): string {
  if (!(ms > 0)) return '';
  const d = new Date(ms);
  const two = (n: number) => String(n).padStart(2, '0');
  return `${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

export function MailboxPanel({ driver, snap, onClose }: MailboxPanelProps) {
  const mailbox = snap.view.play?.mailbox;
  const [selectedId, setSelectedId] = useState<number | null>(null);

  useEffect(() => {
    driver.act((f) => f.mailbox_open());
  }, [driver]);

  const ids = Array.from(mailbox?.mail_ids ?? []);
  const mails: MailRow[] = ids.map((id, i) => ({
    id,
    title: mailbox!.mail_titles[i] ?? '',
    body: mailbox!.mail_bodies[i] ?? '',
    sender: mailbox!.mail_senders[i] ?? '',
    sentMs: mailbox!.mail_sent_ms[i] ?? 0,
    read: (mailbox!.mail_read[i] ?? 0) === 1,
    claimed: (mailbox!.mail_claimed[i] ?? 0) === 1,
    claimable: (mailbox!.mail_claimable[i] ?? 0) === 1,
    rewards: (mailbox!.mail_rewards[i] ?? '').split('、').filter(Boolean),
  }));
  const selected = mails.find((m) => m.id === selectedId) ?? null;
  const pending = mailbox?.pending ?? false;
  const unclaimed = mailbox?.unclaimed ?? 0;
  const unread = mailbox?.unread ?? 0;
  const deletable = mails.some((m) => m.read && !m.claimable);

  const open = (mail: MailRow) => {
    setSelectedId(mail.id);
    if (!mail.read) driver.act((f) => f.mailbox_read(mail.id));
  };

  return (
    <div className="panel-backdrop" data-panel="mailbox" onClick={onClose}>
      <div className="panel-window ti-sheet mailbox" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">邮箱</span>
            <span className="tabular mail-counts" data-mail-counts>
              未读 {unread} · 待领取 {unclaimed}
            </span>
          </div>
          <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="panel-body">
          <div className="scroll-col mail-list" data-mail-list>
            {mails.length === 0 ? (
              <div className="mail-empty" data-mail-empty>
                {mailbox?.loaded || !pending ? '暂无邮件' : '正在读取邮件…'}
              </div>
            ) : (
              mails.map((m) => (
                <button
                  key={m.id}
                  type="button"
                  className={`ti-card mail-row${m.id === selectedId ? ' selected' : ''}${m.read ? ' read' : ''}`}
                  data-mail-id={m.id}
                  data-unread={m.read ? undefined : '1'}
                  onClick={() => open(m)}
                >
                  <span className="mail-row-title">
                    {!m.read && <i className="mail-dot" aria-label="未读" />}
                    {m.title}
                  </span>
                  <span className="mail-row-meta">
                    <span className="tabular">{mailDate(m.sentMs)}</span>
                    {m.claimable ? (
                      <span className="mail-tag gift" data-claimable>
                        附件
                      </span>
                    ) : m.claimed && m.rewards.length > 0 ? (
                      <span className="mail-tag">已领取</span>
                    ) : null}
                  </span>
                </button>
              ))
            )}
          </div>

          <div className="ti-card mail-detail" data-mail-detail>
            {selected ? (
              <>
                <div className="mail-detail-title">{selected.title}</div>
                <div className="mail-detail-meta">
                  {selected.sender && <span>发件人：{selected.sender}</span>}
                  <span className="tabular">{mailDate(selected.sentMs)}</span>
                </div>
                <div className="scroll-col mail-detail-body">{selected.body}</div>
                {selected.rewards.length > 0 && (
                  <div className="mail-rewards" data-mail-rewards>
                    <span className="mail-rewards-label">附件</span>
                    {selected.rewards.map((label, i) => (
                      <span key={`${label}-${i}`} className={`mail-chip${selected.claimable ? '' : ' claimed'}`}>
                        {label}
                      </span>
                    ))}
                  </div>
                )}
                {selected.rewards.length > 0 && (
                  <button
                    type="button"
                    className={`ti-btn ${selected.claimable ? 'ti-btn-primary' : ''} mail-claim`}
                    data-action="mail-claim"
                    data-mail-id={selected.id}
                    disabled={!selected.claimable || pending}
                    onClick={() => driver.act((f) => f.mailbox_claim(selected.id))}
                  >
                    {selected.claimable ? '领取' : '已领取'}
                  </button>
                )}
              </>
            ) : (
              <div className="mail-hint">
                {mails.length === 0 ? '活动奖励会以邮件发到这里' : `共 ${mails.length} 封邮件，点击左侧邮件查看`}
              </div>
            )}
          </div>
        </div>

        <div className="mail-footer">
          <span className="mail-message" data-mail-message>
            {mailbox?.message ?? ''}
          </span>
          <button
            type="button"
            className="ti-btn"
            data-action="mail-delete-read"
            disabled={!deletable || pending}
            onClick={() => driver.act((f) => f.mailbox_delete_read())}
          >
            删除已读
          </button>
          <button
            type="button"
            className={`ti-btn ${unclaimed > 0 ? 'ti-btn-primary' : ''}`}
            data-action="mail-claim-all"
            disabled={unclaimed === 0 || pending}
            onClick={() => driver.act((f) => f.mailbox_claim_all())}
          >
            一键领取
          </button>
        </div>
      </div>
    </div>
  );
}
