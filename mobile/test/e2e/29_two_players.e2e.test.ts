import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { setTimeout as sleep } from 'node:timers/promises';
import { GodotPeerClient, MobileDeviceHarness } from './harness';

const ME = '云游主人庚';
const PEER = '云游客人辛';
/** Where the peer sells: nobody may stand within 128 px of a stall. */
const STALL_X = 8420;
const at = (x: number) => ({ map: '杭州城', x, y: 7777 });
const hero = (id: string, name: string, x: number, bag: object[]) => ({
  id,
  password: { kind: 'test-default' },
  characters: [
    {
      id: `${id}-player`,
      name,
      archetype: 'fresh-character',
      profession: 'taoist',
      gender: 'female',
      level: 85,
      ascension: 3,
      fame: 50,
      currencies: { gold: 5000000 },
      location: at(x),
      equipment: [{ slot: 'weapon', item: '青霜剑' }],
      bag,
    },
  ],
});
const WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/two-players',
  random_seed: 260829,
  clock: { kind: 'system' },
  accounts: [
    hero('two-players-a', ME, 8142, []),
    hero('two-players-b', PEER, 8196, [{ slot: 0, item: '益元丹', quantity: 5 }]),
  ],
  guilds: [
    {
      id: 'two-players-guild',
      name: '四海一家',
      level: 2,
      treasury: 10000,
      members: [{ character: 'two-players-b-player', authority: 'master', position: '帮主', title: '盟主' }],
    },
  ],
};

describe('29 · what a second player asks, and what is done about them', () => {
  const harness = new MobileDeviceHarness();
  let peer: GodotPeerClient;
  const social = async () => (await harness.snap())?.social;
  const members = async () => ((await social())?.team?.members ?? []) as any[];
  const until = (ready: () => Promise<unknown>, label: string) =>
    harness.waitUntil(async () => ((await ready()) ? true : null), 10_000, label);
  const open = async (tab: string) => {
    if (!(await harness.hudMap())['sheet.social']) {
      await harness.tapHud('menu.more');
      await harness.tapHud('more.social');
      await harness.waitForHud('sheet.social', 8_000);
    }
    await harness.tapHud(`sheet.social.tab.${tab}`);
  };
  const asked = (subKind: string) =>
    until(async () => (await harness.snap())?.prompt?.subKind === subKind, `the question ${subKind}`);

  beforeAll(async () => {
    await harness.start({ worldJson: WORLD, recordSlug: 'e2e_29_two_players' });
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'two-players-a' });
    peer = await harness.spawnPeer();
    await peer.loginExisting({ account: 'two-players-b' });
  });

  afterAll(async () => {
    peer?.close();
    await harness.stop();
  });

  let invitedAt = 0;

  it('TC-29.1: a team invitation is refused, then accepted', async () => {
    for (const accept of [false, true]) {
      // Arrange
      await peer.act('team_invite', ME);
      invitedAt = Date.now();
      await asked('team_invite');

      // Act
      await harness.tapHud(accept ? 'prompt.accept' : 'prompt.reject');

      // Assert
      await until(async () => (await members()).length === (accept ? 2 : 0), accept ? 'in the team' : 'no team');
    }
  });

  it('TC-29.2: a member is looked at from the team page', async () => {
    // Arrange
    await open('team');
    const { idx } = (await members()).find((one) => one.name === PEER);
    for (const [button, page] of [['inspect', 'equip'], ['attributes', 'state']]) {
      // Act
      await harness.tapHud(`social.team_${button}.${idx}`);

      // Assert
      await until(async () => {
        const seen = (await social())?.userData;
        return seen?.name === PEER && seen.page === page;
      }, `${page} of ${PEER}`);
      await harness.tapHud('social.userdata_close');
    }
  });

  it('TC-29.2b: 资料 of a stranger says why there is none, and the card stays usable', async () => {
    // Arrange
    await open('nearby');
    await until(async () => ((await social())?.nearby ?? []).some((one: any) => one.name === PEER), 'the peer nearby');

    // Act
    await harness.tapHud('social.nearby_profile.0');

    // Assert
    await until(async () => {
      const shown = (await social())?.userDataNotice;
      return shown?.name === PEER && String(shown.notice).includes('不是你的好友');
    }, 'the reason in the card');
    await harness.tapHud('social.userdata.page.equip');
    await until(async () => {
      const seen = (await social())?.userData;
      return seen?.name === PEER && seen.page === 'equip';
    }, '装备 from the same card');
    await harness.tapHud('social.userdata_close');
  });

  it('TC-29.3: 加好友 in 附近 makes a friend, 私聊 in the list writes to them', async () => {
    // Arrange
    await open('nearby');
    await until(async () => ((await social())?.nearby ?? []).some((one: any) => one.name === PEER), 'the peer nearby');
    await harness.tapHud('social.nearby_friend.0');
    const ask = await harness.waitUntil(async () => (await peer.snap())?.prompt ?? null, 8_000, 'the peer is asked');
    await peer.act('prompt_decide', `${ask.subKind}:${ask.target}`, 1);
    await open('friends');
    await harness.tapHud('social.rel_tab.friends');

    // Act
    await harness.tapHud('social.friend_chat.0');

    // Assert
    await harness.waitForHud('sheet.chat', 8_000);
    await until(async () => (await harness.hudTexts())['chat.target'] === PEER, 'the name is filled in');
    await harness.tapHud('chat.close');
  });

  it('TC-29.4: a line of the peer stands over their head and in the HUD', async () => {
    // Act
    await peer.act('chat_send', '今夜月色真好', 2);

    // Assert
    await until(async () => ((await harness.renderReport()).entities ?? []).find((one: any) => one.name === PEER)?.bubble === '今夜月色真好', 'the bubble');
    await until(async () => JSON.stringify((await harness.snap()).hud.log).includes('今夜月色真好'), 'the line in the HUD');
  });

  it('TC-29.4b: @TA from a chat line menu and @ autocomplete mention the peer', async () => {
    // Arrange: open chat and tap the peer's newest line to open the player menu.
    await harness.tapHud('hud.chat_pill');
    await harness.waitForHud('chat.newest', 6_000);
    await harness.tapHud('chat.newest');
    await harness.waitForHud('chat.menu', 6_000);
    const texts = await harness.hudTexts();
    const mentionBtn = Object.entries(texts).find(
      ([id, label]) => id.startsWith('chat.menu.') && label === '@TA',
    )?.[0];
    expect(mentionBtn).toBeDefined();

    // Act 1: tap @TA in the chat player menu.
    await harness.tapHud(mentionBtn!);
    await until(async () => ((await harness.hudTexts())['chat.input'] ?? '').includes(`@${PEER}`), '@TA filled into input');

    // Act 2: type @ to trigger autocomplete suggestions, pick the peer, and send.
    await harness.fillInput('chat.input', '@');
    await harness.waitForHud('chat.mention.0', 6_000);
    await harness.tapHud('chat.mention.0');
    await until(async () => ((await harness.hudTexts())['chat.input'] ?? '').includes(`@${PEER}`), 'mention picked from autocomplete');
    await harness.tapHud('chat.send');

    // Assert: the peer receives the line flagged as a mention.
    await harness.waitUntil(
      async () =>
        (((await peer.snap())?.chat?.lines ?? []) as any[]).some(
          (line) => Boolean(line.mention) && String(line.label ?? '').includes(PEER),
        )
          ? true
          : null,
      8_000,
      'peer received highlighted @mention',
    );
    await harness.tapHud('chat.close');
  });

  it('TC-29.5: a quick phrase goes into the line and is sent from there', async () => {
    // Arrange
    await harness.tapHud('hud.chat_pill');
    await harness.tapHud('chat.tab.2');
    const phrase = (await harness.hudTexts())['chat.phrase.0'];

    // Act
    await harness.tapHud('chat.phrase.0');
    await until(async () => (await harness.hudTexts())['chat.input'] === phrase, 'the phrase in the box');
    await harness.tapHud('chat.send');

    // Assert
    await harness.waitUntil(
      async () => (JSON.stringify((await peer.snap()).chat).includes(phrase) ? true : null),
      8_000,
      `the peer reads ${phrase}`,
    );
    await harness.tapHud('chat.close');
  });

  it("TC-29.6: a tap on the peer's stall sign opens the stall", async () => {
    // Arrange
    await peer.act('walk_to', '', STALL_X, 7777);
    await until(async () => Math.abs((await peer.snap()).hero.x - STALL_X) < 60, 'a stall wants room');
    await peer.act('vending_stage_bag', '', 0);
    const slot = await harness.waitUntil(
      async () => (await peer.snap())?.vending?.saleItems?.[0]?.slot ?? null,
      8_000,
      'the pills staged',
    );
    await peer.act('vending_set_price', '', slot);
    await harness.waitUntil(async () => (await peer.snap())?.prompt ?? null, 8_000, 'asked for a price');
    await peer.act('modal_input', '2000');
    await peer.act('vending_toggle');
    await until(
      async () => ((await harness.renderReport()).entities ?? []).some((one: any) => one.name === PEER && one.on_sale),
      'the stall is open',
    );

    // Act
    await harness.tapEntity(PEER);

    // Assert
    await harness.waitForHud(`vending.buy.${slot}`, 8_000);
    await harness.tapHud('sheet.vending.close');
    await peer.act('vending_toggle');
  });

  it('TC-29.7: 跟随 walks to where the peer stands', async () => {
    // Arrange
    await open('nearby');

    // Act
    await harness.tapHud('social.nearby_follow.0');

    // Assert
    await until(async () => Math.abs((await harness.snap()).hero.x - STALL_X) < 100, 'beside them');
    await harness.tapHud('sheet.social.close');
  });

  it('TC-29.8: a guild invitation is refused, then accepted', async () => {
    for (const accept of [false, true]) {
      // Arrange
      await peer.act('guild_invite', ME);
      await asked('guild_invite');

      // Act
      await harness.tapHud(accept ? 'prompt.accept' : 'prompt.reject');

      // Assert
      await until(async () => Boolean((await social())?.guild?.joined) === accept, accept ? 'a member' : 'no member');
    }
  });

  it('TC-29.9: an application is accepted, and a member is sent away', async () => {
    // Arrange
    await open('team');
    await harness.tapHud('social.team_leave');
    await until(async () => (await members()).length === 0, 'out of the team');
    await peer.act('team_leave');
    await until(async () => (await peer.snap()).social.team.members.length === 0, 'the peer is alone too');
    await harness.tapHud('social.team_new');
    await until(async () => (await members()).length === 1, 'a team of my own');
    // One may ask the same person once a minute.
    await sleep(Math.max(0, invitedAt + 61_000 - Date.now()));
    await peer.act('team_apply', ME);
    await asked('team_apply');

    // Act
    await harness.tapHud('prompt.accept');

    // Assert
    await until(async () => (await members()).length === 2, 'two in the team');

    // Act
    const { idx } = (await members()).find((one) => one.name === PEER);
    await harness.tapHud(`social.team_kick.${idx}`);

    // Assert
    await until(async () => (await members()).length === 1, 'sent away');
    await harness.tapHud('sheet.social.close');
  });

  it('TC-29.10: 解散帮派 asks for a reason and ends the guild', async () => {
    // Arrange
    await harness.tapHud('menu.more');
    await harness.tapHud('more.guild');
    await harness.tapHud('guild.leave');
    await harness.fillInput('prompt.input', '云游四海去了');
    await harness.tapHud('prompt.confirm');
    await until(async () => !(await social())?.guild?.joined, 'out of the guild');
    await harness.fillInput('guild.create_input', '一日之帮');
    await harness.tapHud('guild.create_btn');
    await until(async () => (await social())?.guild?.name === '一日之帮', 'a guild of my own');

    // Act
    await harness.tapHud('guild.dissolve');
    await harness.fillInput('prompt.input', '缘尽于此各自珍重');
    await harness.tapHud('prompt.confirm');

    // Assert
    await until(async () => !(await social())?.guild?.joined, 'the guild is gone');
  });

  it('TC-29.11: the peer sees 抱拳', async () => {
    // Arrange
    await harness.tapHud('sheet.social.close');
    await harness.tapHud('menu.more');
    await harness.tapHud('menu.character');

    // Act
    await harness.tapHud('char.emote.0');

    // Assert
    await until(
      async () => ((await peer.renderReport()).entities ?? []).some((one: any) => one.name === ME && one.action === '抱拳'),
      '抱拳 on the screen of the peer',
    );
  });

  it('TC-29.12: /删除好友 in the chat ends the friendship', async () => {
    // Arrange
    const friends = async () => JSON.stringify((await social())?.relations ?? (await social())?.friends ?? null);
    await open('friends');
    await harness.tapHud('social.rel_tab.friends');
    await harness.tapHud('social.friend_chat.0');
    await harness.waitForHud('chat.target', 5_000);
    expect(await friends()).toContain(PEER);

    // Act
    await harness.fillInput('chat.input', '/删除好友');
    await harness.tapHud('chat.send');

    // Assert
    await until(async () => !(await friends()).includes(PEER), 'no friend any more');
    harness.assertNoJsExceptions();
  });
});
