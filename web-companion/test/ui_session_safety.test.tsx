// @vitest-environment happy-dom
import { cleanup, fireEvent, screen, within } from '@testing-library/react';
import { afterEach, expect, it } from 'vitest';
import { fakeAssistantConfig, fakePlay, freeable } from './support/fakes';
import { fakeItem, fakeSheet, renderWorld } from './support/world';

afterEach(cleanup);

function tab(label: RegExp) {
  return screen.getAllByRole('button', { name: label })[0];
}

async function confirmDrop() {
  const world = renderWorld({ sheet: fakeSheet({ bag: [fakeItem({ discard_guard: '1' })] }) });
  await world.user.click(tab(/背包/));
  await world.user.click(screen.getByRole('listitem', { name: /馒头/ }));
  await world.user.click(screen.getByRole('button', { name: '丢弃' }));
  return world;
}

it('rejects even an identical replacement stack after the dialog opens', async () => {
  const { publish, user, facade } = await confirmDrop();
  publish({ sheet: fakeSheet({ bag: [fakeItem({ discard_guard: '2' })] }) });
  await user.click(within(screen.getByRole('dialog', { name: '丢弃物品' })).getByRole('button', { name: '丢弃' }));
  expect(facade.calls.some((call) => call.startsWith('drop:'))).toBe(false);
});

it('closes old confirmations after leaving the character', async () => {
  const { publish, facade } = await confirmDrop();
  publish({ screen: 0, sheet: undefined, play: undefined });
  publish({ screen: 4, sheet: fakeSheet({ name: '另一角色' }), play: fakePlay() });
  expect(screen.queryByRole('dialog', { name: '丢弃物品' })).toBeNull();
  expect(facade.calls.some((call) => call.startsWith('drop:'))).toBe(false);
});

it('keeps a failed private message on tab change and preserves the reading position', async () => {
  const play = () => fakePlay({ chat: ['甲', '乙'], chat_sequence: 2 });
  const { user, publish, facade } = renderWorld({ play: play() });
  await user.click(tab(/聊天/));
  const list = screen.getByLabelText('聊天记录');
  list.scrollTop = 12;
  publish({ play: play(), sheet: fakeSheet({ level: 31 }) });
  expect(list.scrollTop).toBe(12);
  fireEvent.change(screen.getByLabelText('频道'), { target: { value: '5' } });
  await user.type(screen.getByLabelText('内容'), 'hello');
  await user.click(tab(/发送/));
  expect(facade.calls.some((call) => call.startsWith('chat:'))).toBe(false);
  await user.click(tab(/背包/));
  await user.click(tab(/聊天/));
  expect((screen.getByLabelText('内容') as HTMLInputElement).value).toBe('hello');
});

it('disables start until the server has accepted the settings', async () => {
  const assistant = freeable({ synchronized: true, running: false, status: '', statistics: [],
    config: fakeAssistantConfig({ synchronized: true, saving: true, dirty: true }) });
  const { user, facade } = renderWorld({ play: fakePlay({ assistant }) });
  await user.click(tab(/助手/));
  expect(tab(/开始挂机/).hasAttribute('disabled')).toBe(true);
  await user.click(tab(/开始挂机/));
  expect(facade.calls).not.toContain('assistant-start');
});

it('lets the player bind an eligible learned skill to a specific shortcut', async () => {
  const assistant = freeable({ synchronized: true, running: false, status: '', statistics: [],
    config: fakeAssistantConfig({ synchronized: true, editable: true }) });
  const learned = [freeable({ id: 'skill', name: '剑术', pick_refusal: '' })];
  const { user, facade } = renderWorld({ play: fakePlay({ assistant, learned }) });
  await user.click(tab(/助手/));
  await user.click(screen.getByRole('tab', {name: '技能'}));
  fireEvent.change(screen.getByLabelText('已学技能'), { target: { value: 'skill' } });
  fireEvent.change(screen.getByLabelText('快捷键'), { target: { value: '2' } });
  await user.click(tab(/绑定到 F3/));
  expect(facade.calls).toContain('bind:skill:2');
});

it('presents mail attachments and claims by mail id', async () => {
  const mailbox = freeable({ loaded: true, pending: false, attention: true, unclaimed: 1, unread: 0,
    mail_ids: [41], mail_titles: ['试炼奖励'], mail_bodies: ['通关'], mail_senders: ['系统'],
    mail_read: [1], mail_claimable: [1], mail_rewards: ['元神'] });
  const { user, facade } = renderWorld({ play: fakePlay({ mailbox }) });
  await user.click(tab(/福利/));
  await user.click(tab(/邮箱/));
  await user.click(screen.getByText(/试炼奖励/));
  await user.click(tab(/领取附件/));
  expect(facade.calls).toContain('mail:claim:41');
});

it('rejects 300 points without silently allocating 255 and accepts 255 exactly', async () => {
  const sheet = fakeSheet({ attributes: [freeable({ label: '潜能点', value: '500' })] });
  const { user, facade } = renderWorld({ sheet });
  await user.click(tab(/人物/));
  const field = screen.getByLabelText('点数');
  fireEvent.change(field, { target: { value: '300' } });
  expect(tab(/^确定$/).hasAttribute('disabled')).toBe(true);
  await user.click(tab(/^确定$/));
  expect(screen.queryByRole('dialog', { name: '加点' })).toBeNull();
  expect(facade.calls.some((call) => call.startsWith('allocate_points:'))).toBe(false);
  fireEvent.change(field, { target: { value: '255' } });
  await user.click(tab(/^确定$/));
  await user.click(within(screen.getByRole('dialog', { name: '加点' })).getByRole('button', { name: '加点' }));
  expect(facade.calls).toContain('allocate_points:0:255');
});

it('keeps private drafts out of other conversations and public channels', async () => {
  const { user } = renderWorld();
  await user.click(tab(/聊天/));
  const field = () => screen.getByLabelText('内容') as HTMLInputElement;
  const channel = (value: string) => fireEvent.change(screen.getByLabelText('频道'), { target: { value } });
  const recipient = (value: string) => fireEvent.change(screen.getByLabelText('对方'), { target: { value } });
  channel('5');
  recipient('甲');
  await user.type(field(), 'private');
  channel('0');
  expect(field().value).toBe('');
  await user.type(field(), 'public');
  channel('5');
  expect(field().value).toBe('private');
  recipient('乙');
  expect(field().value).toBe('');
  recipient('甲');
  expect(field().value).toBe('private');
  channel('0');
  expect(field().value).toBe('public');
});

it('pages sparse slots and keeps global addresses after a cross-page search', async () => {
  const bag = [fakeItem(), fakeItem({ slot: 999, slot_label: '第1000格', name: '还魂丹' })];
  const { user, facade } = renderWorld({ sheet: fakeSheet({ bag }) });
  await user.click(tab(/背包/));
  expect(screen.queryByRole('listitem', { name: /还魂丹/ })).toBeNull();
  fireEvent.change(screen.getByLabelText('背包页码'), { target: { value: '24' } });
  expect(screen.getByRole('listitem', { name: /第1000格/ })).toBeTruthy();
  await user.type(screen.getByLabelText('搜索物品'), '还魂');
  await user.click(screen.getByRole('listitem', { name: /还魂丹/ }));
  await user.click(tab(/^移动$/));
  const input = screen.getByLabelText(/移到第几格/);
  fireEvent.change(input, { target: { value: '1001' } });
  expect(tab(/^确定$/).hasAttribute('disabled')).toBe(true);
  fireEvent.change(input, { target: { value: '257' } });
  await user.click(tab(/^确定$/));
  expect(facade.calls).toContain('move_item:999:256');
});

it('keeps a cross-page selection and submits one guarded warehouse withdrawal', async () => {
  const warehouse = [
    fakeItem({ discard_guard: '36' }),
    fakeItem({ slot: 1999, slot_label: '第2000格', name: '还魂丹', discard_guard: '18446744073709551615' }),
  ];
  const { user, facade } = renderWorld({ sheet: fakeSheet({ warehouse }), play: fakePlay({ warehouse_open: true }) });
  await user.click(tab(/背包/));
  await user.click(tab(/^批量取出$/));
  await user.click(tab(/^全选本页$/));
  fireEvent.change(screen.getByLabelText('仓库页码'), { target: { value: '49' } });
  await user.click(screen.getByRole('listitem', { name: /第2000格/ }));
  await user.click(tab(/^取出 2\/40$/));
  expect(facade.calls.some((call) => call.startsWith('batch:'))).toBe(false);
  await user.click(tab(/^确认取出$/));
  expect(facade.calls).toContain('batch:false:3,1999:36,18446744073709551615');
});

it('refuses a partial select-page and shows a stale selection before confirmation', async () => {
  const warehouse = Array.from({ length: 41 }, (_, slot) =>
    fakeItem({ slot, slot_label: '第' + (slot + 1) + '格', discard_guard: String(slot + 1) }));
  const { user, publish } = renderWorld({ sheet: fakeSheet({ warehouse }), play: fakePlay({ warehouse_open: true }) });
  await user.click(tab(/背包/));
  await user.click(tab(/^批量取出$/));
  const page = screen.getByLabelText('仓库页码');
  fireEvent.change(page, { target: { value: '1' } });
  await user.click(tab(/^全选本页$/));
  fireEvent.change(page, { target: { value: '0' } });
  expect((tab(/^全选本页$/) as HTMLButtonElement).disabled).toBe(true);
  expect(screen.getByText(/请逐个选择/)).toBeTruthy();
  publish({ sheet: fakeSheet({ warehouse: warehouse.slice(0, 40) }) });
  expect(screen.getByText(/所选物品已变化/)).toBeTruthy();
  expect((tab(/^取出 1\/40$/) as HTMLButtonElement).disabled).toBe(true);
});
