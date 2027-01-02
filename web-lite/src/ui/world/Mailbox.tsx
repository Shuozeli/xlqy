import { useEffect, useState } from 'preact/hooks';
import type { PlayView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { Sheet } from './Sheets';

/** 邮箱: mail list, read, claim attachments, claim all and delete read. */
export function MailboxSheet({ driver, play, onClose }: { driver: GameDriver; play: PlayView; onClose: () => void }) {
  const mail = play.mailbox;
  const [expanded, setExpanded] = useState<number | null>(null);
  useEffect(() => {
    if (!mail.loaded && !mail.pending) driver.act((f) => f.mailbox_open());
  }, []);
  const count = mail.mail_ids.length;
  return (
    <Sheet name="mailbox" title={`邮箱${mail.unclaimed ? ` · 待领 ${mail.unclaimed}` : ''}`} onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class="chip" data-action="mail-refresh" disabled={mail.pending} onClick={() => driver.act((f) => f.mailbox_open())}>刷新</button>
        <button class="chip on" data-action="mail-claim-all" disabled={mail.pending || mail.unclaimed === 0} onClick={() => driver.act((f) => f.mailbox_claim_all())}>一键领取</button>
        <button class="chip" data-action="mail-delete-read" disabled={mail.pending} onClick={() => driver.act((f) => f.mailbox_delete_read())}>删除已读</button>
      </div>
      {mail.message && <p class="meta" data-mail-message>{mail.message}</p>}
      {!mail.loaded && mail.pending && <p class="meta">读取中…</p>}
      {mail.loaded && count === 0 && <p class="meta">邮箱是空的</p>}
      {Array.from(mail.mail_ids, (id, i) => {
        const read = mail.mail_read[i] === 1;
        const claimable = mail.mail_claimable[i] === 1;
        const rewards = mail.mail_rewards[i] ?? '';
        const isOpen = expanded === id;
        return (
          <article key={id} class="quest" data-mail-id={id}>
            <header>
              <button
                class="tracker-text"
                style={{ background: 'transparent', border: 'none', padding: 0 }}
                onClick={() => {
                  setExpanded(isOpen ? null : id);
                  if (!read) driver.act((f) => f.mailbox_read(id));
                }}
              >
                <b>{read ? '' : '● '}{mail.mail_titles[i]}</b>
                <span class="meta">
                  {mail.mail_senders[i]} · {claimable ? '可领取' : read ? '已读' : '未读'}
                </span>
              </button>
              {claimable && (
                <button class="chip on" data-action="mail-claim" disabled={mail.pending} onClick={() => driver.act((f) => f.mailbox_claim(id))}>
                  领取
                </button>
              )}
            </header>
            {isOpen && (
              <>
                <p>{mail.mail_bodies[i]}</p>
                {rewards && <p class="meta">附件：{rewards}</p>}
              </>
            )}
          </article>
        );
      })}
    </Sheet>
  );
}
