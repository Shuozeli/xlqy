// 邮箱: the menu-row button shows the letter, blinks and counts while mail
// needs attention (the server pushes the status, so no panel has to be
// open), and the panel sends 查看 / 已读 / 领取 / 一键领取 / 删除已读.

import { render } from 'preact';
import { act } from 'preact/test-utils';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { MailboxPanel } from '../../src/panels/MailboxPanel';
import { MailboxButton, mailBadgeCount } from '../../src/ui/world/MailboxButton';
import { MenuBar, type PanelKey } from '../../src/ui/world/Panels';
import { fakeDriver, mailbox, snapshot, type FakeMail } from './fake_driver';

let root: HTMLDivElement;

beforeEach(() => {
  root = document.createElement('div');
  document.body.appendChild(root);
});

afterEach(() => {
  render(null, root);
  root.remove();
});

const mount = (node: preact.ComponentChild) => act(() => render(node, root));
const find = (selector: string) => {
  const el = root.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`no element ${selector}`);
  return el;
};
const click = (selector: string) => {
  const el = find(selector);
  act(() => el.click());
};

const TOWER: FakeMail = { id: 7, title: '通天塔通关奖励', body: '评分S', rewards: ['坐骑灵羽×4', '仙币×2000'] };
const WELCOME: FakeMail = { id: 3, title: '欢迎来到仙侣奇缘', read: true, claimed: true };
const OLD_REWARD: FakeMail = { id: 2, title: '御风台通关奖励', read: true, claimed: true, rewards: ['坐骑灵羽×2'] };

/** The mailbox panel over a snapshot holding `view` as play.mailbox. */
function openPanel(view: Record<string, unknown> | undefined) {
  const fake = fakeDriver(snapshot({ play: { mailbox: view } }));
  mount(<MailboxPanel driver={fake.driver} snap={fake.driver.snapshot} onClose={() => {}} />);
  fake.calls.length = 0;
  return fake;
}

describe('mailbox button', () => {
  it('blinks with the letter icon and counts the mails to claim', () => {
    // Arrange
    const view = mailbox([TOWER, { ...TOWER, id: 8 }, WELCOME]);

    // Act
    mount(<MailboxButton mailbox={view as never} onOpen={() => {}} />);

    // Assert
    const button = find('[data-menu="mailbox"]');
    expect(button.classList.contains('attention')).toBe(true);
    expect(button.getAttribute('data-attention')).toBe('1');
    expect(button.querySelector('img')?.getAttribute('src')).toContain('mailbox-full');
    expect(find('[data-mail-badge]').textContent).toBe('2');
  });

  it('counts unread mail when nothing waits to be claimed', () => {
    // Arrange
    const view = mailbox([{ ...WELCOME, read: false }, { ...WELCOME, id: 4, read: false }]);

    // Act
    mount(<MailboxButton mailbox={view as never} onOpen={() => {}} />);

    // Assert
    expect(find('[data-mail-badge]').textContent).toBe('2');
    expect(find('[data-menu="mailbox"]').classList.contains('attention')).toBe(true);
  });

  it('shows the closed box without blinking or a badge when all mail is handled', () => {
    // Arrange
    const view = mailbox([WELCOME, OLD_REWARD]);

    // Act
    mount(<MailboxButton mailbox={view as never} onOpen={() => {}} />);

    // Assert
    const button = find('[data-menu="mailbox"]');
    expect(button.classList.contains('attention')).toBe(false);
    expect(button.getAttribute('data-attention')).toBe('0');
    expect(button.querySelector('img')?.getAttribute('src')).toContain('mailbox-empty');
    expect(root.querySelector('[data-mail-badge]')).toBeNull();
  });

  it('has no badge before any status arrived', () => {
    // Arrange
    const view = undefined;

    // Act
    const count = mailBadgeCount(view);

    // Assert
    expect(count).toBe(0);
  });

  it('caps the badge at 99+', () => {
    // Arrange
    const view = { attention: true, unclaimed: 120, unread: 0 };

    // Act
    mount(<MailboxButton mailbox={view} onOpen={() => {}} />);

    // Assert
    expect(find('[data-mail-badge]').textContent).toBe('99+');
  });

  it('sits right after 日常 in the menu row and opens the mailbox panel', () => {
    // Arrange
    const opened: PanelKey[] = [];
    mount(<MenuBar onOpen={(key) => opened.push(key)} mailbox={mailbox([TOWER]) as never} />);

    // Act
    click('[data-menu="mailbox"]');

    // Assert
    const order = [...root.querySelectorAll('[data-menu]')].map((b) => b.getAttribute('data-menu'));
    expect(order.indexOf('mailbox')).toBe(order.indexOf('daily') + 1);
    expect(opened).toEqual(['mailbox']);
  });
});

describe('mailbox panel', () => {
  it('asks for the status when it opens', () => {
    // Arrange
    const fake = fakeDriver(snapshot({ play: { mailbox: mailbox([]) } }));

    // Act
    mount(<MailboxPanel driver={fake.driver} snap={fake.driver.snapshot} onClose={() => {}} />);

    // Assert
    expect(fake.calls).toEqual(['mailbox_open()']);
  });

  it('shows 暂无邮件 for an empty mailbox and offers nothing to claim or delete', () => {
    // Arrange
    const view = mailbox([]);

    // Act
    openPanel(view);

    // Assert
    expect(find('[data-mail-empty]').textContent).toBe('暂无邮件');
    expect((find('[data-action="mail-claim-all"]') as HTMLButtonElement).disabled).toBe(true);
    expect((find('[data-action="mail-delete-read"]') as HTMLButtonElement).disabled).toBe(true);
  });

  it('shows 暂无邮件 before any status arrived', () => {
    // Arrange
    const view = undefined;

    // Act
    openPanel(view);

    // Assert
    expect(find('[data-mail-empty]').textContent).toBe('暂无邮件');
  });

  it('lists mails newest first with unread dots and attachment markers', () => {
    // Arrange
    const view = mailbox([TOWER, WELCOME]);

    // Act
    openPanel(view);

    // Assert
    const rows = [...root.querySelectorAll('[data-mail-list] [data-mail-id]')];
    expect(rows.map((r) => r.getAttribute('data-mail-id'))).toEqual(['7', '3']);
    expect(rows[0].querySelector('.mail-dot')).not.toBeNull();
    expect(rows[0].querySelector('[data-claimable]')).not.toBeNull();
    expect(rows[1].querySelector('.mail-dot')).toBeNull();
    expect(find('[data-mail-counts]').textContent).toBe('未读 1 · 待领取 1');
  });

  it('marks an unread mail read when it is opened and shows its detail', () => {
    // Arrange
    const fake = openPanel(mailbox([TOWER, WELCOME]));

    // Act
    click('[data-mail-list] [data-mail-id="7"]');

    // Assert
    expect(fake.calls).toEqual(['mailbox_read(7)']);
    expect(find('[data-mail-detail]').textContent).toContain('评分S');
    expect([...root.querySelectorAll('[data-mail-rewards] .mail-chip')].map((c) => c.textContent)).toEqual(['坐骑灵羽×4', '仙币×2000']);
  });

  it('sends nothing when a read mail is opened', () => {
    // Arrange
    const fake = openPanel(mailbox([TOWER, WELCOME]));

    // Act
    click('[data-mail-list] [data-mail-id="3"]');

    // Assert
    expect(fake.calls).toEqual([]);
    expect(root.querySelector('[data-action="mail-claim"]')).toBeNull();
  });

  it('claims the open mail with 领取', () => {
    // Arrange
    const fake = openPanel(mailbox([{ ...TOWER, read: true }]));
    click('[data-mail-list] [data-mail-id="7"]');

    // Act
    click('[data-action="mail-claim"]');

    // Assert
    expect(fake.calls).toEqual(['mailbox_claim(7)']);
    expect(find('[data-action="mail-claim"]').getAttribute('data-mail-id')).toBe('7');
  });

  it('offers no 领取 for a mail already claimed', () => {
    // Arrange
    const fake = openPanel(mailbox([OLD_REWARD]));

    // Act
    click('[data-mail-list] [data-mail-id="2"]');

    // Assert
    const claim = find('[data-action="mail-claim"]') as HTMLButtonElement;
    expect(claim.disabled).toBe(true);
    expect(claim.textContent).toBe('已领取');
    expect(fake.calls).toEqual([]);
  });

  it('claims every mail with 一键领取', () => {
    // Arrange
    const fake = openPanel(mailbox([TOWER, { ...TOWER, id: 8 }]));

    // Act
    click('[data-action="mail-claim-all"]');

    // Assert
    expect(fake.calls).toEqual(['mailbox_claim_all()']);
  });

  it('deletes read mails with 删除已读', () => {
    // Arrange
    const fake = openPanel(mailbox([TOWER, WELCOME]));

    // Act
    click('[data-action="mail-delete-read"]');

    // Assert
    expect(fake.calls).toEqual(['mailbox_delete_read()']);
  });

  it('holds the buttons while a request is in flight', () => {
    // Arrange
    const fake = openPanel(mailbox([{ ...TOWER, read: true }, WELCOME], { pending: true }));

    // Act
    click('[data-mail-list] [data-mail-id="7"]');

    // Assert
    expect(fake.calls).toEqual([]);
    expect((find('[data-action="mail-claim"]') as HTMLButtonElement).disabled).toBe(true);
    expect((find('[data-action="mail-claim-all"]') as HTMLButtonElement).disabled).toBe(true);
    expect((find('[data-action="mail-delete-read"]') as HTMLButtonElement).disabled).toBe(true);
  });

  it('shows the answer of the last request', () => {
    // Arrange
    const view = mailbox([OLD_REWARD], { result: 1, message: '领取成功：坐骑灵羽×2' });

    // Act
    openPanel(view);

    // Assert
    expect(find('[data-mail-message]').textContent).toBe('领取成功：坐骑灵羽×2');
  });
});
