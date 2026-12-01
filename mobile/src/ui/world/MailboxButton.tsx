// 邮箱 button in the menu row, right after 日常. The server pushes the
// mailbox status on login and whenever a mail arrives, so the button knows
// about new mail without the panel being open: while rewards wait or mail
// is unread (`attention`) it shows the letter icon, blinks (touch.css,
// still under prefers-reduced-motion) and carries a red count badge;
// otherwise it shows the closed box.

import type { MailboxView } from '../../generated/facade/xlqy_web_facade.js';
import emptyIcon from './mailbox/mailbox-empty-128.png';
import fullIcon from './mailbox/mailbox-full-128.png';

/** The fields of the facade's MailboxView the button reads. */
export type MailboxBadge = Pick<MailboxView, 'attention' | 'unclaimed' | 'unread'>;

/** The badge number: mails to claim, else unread mails; 0 hides the badge. */
export function mailBadgeCount(mailbox: MailboxBadge | undefined): number {
  if (!mailbox?.attention) return 0;
  return mailbox.unclaimed > 0 ? mailbox.unclaimed : mailbox.unread;
}

export function MailboxButton({ mailbox, onOpen }: { mailbox?: MailboxBadge; onOpen: () => void }) {
  const attention = Boolean(mailbox?.attention);
  const count = mailBadgeCount(mailbox);
  return (
    <button
      type="button"
      class={attention ? 't-mail attention' : 't-mail'}
      data-menu="mailbox"
      data-attention={attention ? '1' : '0'}
      aria-label={count > 0 ? `邮箱，${count}封待处理` : '邮箱'}
      onClick={onOpen}
    >
      <img src={attention ? fullIcon : emptyIcon} alt="" draggable={false} />
      <span class="t-label">邮箱</span>
      {count > 0 && (
        <i class="t-badge" data-mail-badge>
          {count > 99 ? '99+' : count}
        </i>
      )}
    </button>
  );
}
