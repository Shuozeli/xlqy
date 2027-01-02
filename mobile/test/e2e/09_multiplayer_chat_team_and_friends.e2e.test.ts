import { execFileSync } from 'node:child_process';
import { mkdirSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { MobileDeviceHarness, sleep } from './harness';

const SUITE_09_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/multiplayer-chat-team-friends',
  random_seed: 260909,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'social-account-a',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'social-player-a',
          name: '结义队长甲',
          archetype: 'fresh-character',
          profession: 'buddhist',
          gender: 'male',
          level: 85,
          ascension: 3,
          fame: 50,
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 8142, y: 7777 },
          equipment: [
            { slot: 'weapon', item: '金鳞刀' },
            { slot: 'body', item: '古铜甲' },
          ],
          bag: [{ slot: 0, item: '益元丹', quantity: 5 }],
        },
      ],
    },
    {
      id: 'social-account-b',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'social-player-b',
          name: '结义同伴乙',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 82,
          ascension: 3,
          fame: 35,
          currencies: { gold: 50000 },
          location: { map: '杭州城', x: 8196, y: 7777 },
          equipment: [{ slot: 'weapon', item: '青霜剑' }],
        },
      ],
    },
  ],
  guilds: [
    {
      id: 'social-guild',
      name: '九州同心',
      level: 2,
      treasury: 10000,
      members: [
        {
          character: 'social-player-a',
          authority: 'master',
          position: '帮主',
          title: '盟主',
          contribution: 100,
        },
        {
          character: 'social-player-b',
          authority: 'member',
          position: '帮众',
          title: '侠女',
          contribution: 20,
        },
      ],
    },
  ],
};

describe('09 · Two-Client Multiplayer: All 6 Chat Channels, UserData Inspect, Full Team Controls & Friends/Enemies/Blocked', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_09_WORLD,
      recordSlug: 'e2e_09_multiplayer_chat_team_friends',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-09.1..09.10: exchanges all 6 chat channels + bubbles, inspects player equipment, manages full team lifecycle, and updates Friends/Enemies/Blocked lists', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'social-account-a' });

    const peer = await harness.spawnPeer();
    await peer.loginExisting({ account: 'social-account-b' });

    // TC-09.4 & TC-09.3: Nearby list & Inspect Player Equipment (UserData / SeeItems)
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.waitForHud('sheet.social', 5_000);
    await harness.tapHud('sheet.social.tab.nearby');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.nearby ?? []).some((p: any) => p.name === '结义同伴乙')
          ? true
          : null,
      8_000,
      '结义同伴乙 visible in Nearby tab',
    );
    await harness.tapHud('social.nearby_inspect.0');
    const ud = await harness.waitUntil(
      async () => ((await harness.snap())?.social?.userData?.name === '结义同伴乙' ? (await harness.snap()).social.userData : null),
      8_000,
      'UserData card populated with peer equipment',
    );
    expect(ud.equipNames).toContain('青霜剑');
    expect(JSON.stringify(ud.equip[7].item.hint)).toContain('增加物攻');
    await harness.tapHud('social.userdata.page.state');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.userData?.page === 'state' ? true : null),
      8_000,
      'attribute page of the inspected player',
    );
    await harness.tapHud('social.userdata_close');
    await sleep(150);

    // TC-09.17: 私聊 of a nearby player aims the chat page at him.
    await harness.tapHud('social.nearby_chat.0');
    await harness.waitForHud('chat.target', 5_000);
    expect((await harness.hudTexts())['chat.target']).toBe('结义同伴乙');
    await harness.tapHud('chat.close');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.waitForHud('sheet.social', 5_000);

    // TC-09.5, TC-09.6 & TC-09.7: Create Team, Invite Peer, Exp/Item Modes, Locate, Transfer Leader, Kick & Re-Apply!
    // Without a team the invitation creates one first.
    expect((await harness.snap()).social.team.members).toHaveLength(0);
    await harness.tapHud('sheet.social.tab.nearby');
    await sleep(150);
    await harness.tapHud('social.nearby_invite.0');

    const peerInvite = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer received team invitation prompt',
    );
    await peer.act('prompt_decide', `${peerInvite.subKind}:${peerInvite.target}`, 1);

    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.team?.members ?? []).length === 2 ? true : null),
      8_000,
      '2-member party formed',
    );
    // TC-09.5c: the server's refusal is readable while the window is open.
    await harness.tapHud('social.nearby_invite.0');
    await harness.waitForNotice('组队');

    // Switch back to Team tab & test Exp Mode, Item Mode, and Locate Teammate (TC-09.6)
    await harness.tapHud('sheet.social.tab.team');
    await sleep(150);
    await harness.tapHud('social.team_exp.1'); // 共享
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.team?.expMode === 1 ? true : null),
      5_000,
      'team expMode switched to 1',
    );
    await harness.tapHud('social.team_item.1'); // 自由
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.team?.itemMode === 1 ? true : null),
      5_000,
      'team itemMode switched to 1',
    );
    const memberRow = ((await harness.snap()).social.team.members as any[]).find(
      (m) => m.name === '结义同伴乙',
    );
    await harness.tapHud(`social.team_locate.${memberRow.idx}`);
    await harness.waitUntil(
      async () => {
        const title = (await harness.hudTexts())['social.userdata.title'] ?? '';
        return title.includes('结义同伴乙') && /杭州城 \(\d+, \d+\)/.test(title) ? true : null;
      },
      8_000,
      'the 座标 answer names map and spot',
    );
    await harness.tapHud('social.userdata_close');
    await sleep(150);

    // Transfer leader to peer -> peer kicks Android -> Android re-applies -> peer approves! (TC-09.7 & TC-09.5b)
    await harness.tapHud(`social.team_transfer.${memberRow.idx}`);
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.team?.isLeader === false ? true : null),
      6_000,
      'leadership transferred to 结义同伴乙',
    );
    await peer.act('team_kick', '结义队长甲', 0);
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.team?.members ?? []).length === 0 ? true : null),
      6_000,
      'kicked from team by new leader',
    );

    // TC-09.5d: inviting somebody who has a team makes an own team first; the
    // refusal of the invitation is readable over the window.
    await harness.tapHud('sheet.social.tab.nearby');
    await sleep(150);
    await harness.tapHud('social.nearby_invite.0');
    await harness.waitForNotice('对方已经组队了');
    expect(await harness.coveredByNotice()).toEqual([]);
    await harness.tapHud('sheet.social.tab.team');
    await harness.tapHud('social.team_leave');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.team?.members ?? []).length === 0 ? true : null),
      6_000,
      'left the one-person team',
    );

    // Re-apply via Nearby tab
    await harness.tapHud('sheet.social.tab.nearby');
    await sleep(150);
    await harness.tapHud('social.nearby_apply.0');
    const applyPrompt = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer leader received team application',
    );
    await peer.act('prompt_decide', `${applyPrompt.subKind}:${applyPrompt.target}`, 1);
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.team?.members ?? []).length === 2 ? true : null),
      8_000,
      'rejoined team via TeamApply approval',
    );
    await harness.tapHud('sheet.social.close');
    await sleep(200);

    // TC-09.12: a tap on a person in the world, or on a row of the team list,
    // opens the desktop's player menu.
    const menuNames = async () =>
      (((await harness.snap())?.playerMenu?.actions ?? []) as any[]).map((a) => a.label);
    await harness.tapEntity('结义同伴乙');
    await harness.waitForHud('player_menu.team', 5_000);
    expect((await harness.hudTexts())['player_menu.name']).toBe('结义同伴乙');
    expect(await menuNames()).toEqual([
      '组队', '交易', '好友', '私聊', '属性', '装备', '帮派', '资料', '申请',
    ]);
    await harness.tapHud('player_menu.equipment');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.userData?.name === '结义同伴乙' ? true : null),
      8_000,
      'the card of the player who was tapped',
    );
    await harness.tapHud('social.userdata_close');
    await harness.tapHud('sheet.social.close');
    await sleep(200);
    // Back closes it, and so does a tap elsewhere; the hero stays.
    const stood = (await harness.snap()).hero;
    await harness.tapEntity('结义同伴乙');
    await harness.waitForHud('player_menu', 5_000);
    harness.pressBack();
    await harness.waitUntil(
      async () => ((await harness.hudMap())['player_menu'] ? null : true),
      4_000,
      'Back closes the player menu',
    );
    const mateRow = Object.entries(await harness.hudTexts()).find(
      ([id, text]) => /^hud\.team\.\d+$/.test(id) && text.includes('结义同伴乙'),
    );
    await harness.tapHud(mateRow![0]);
    await harness.waitForHud('player_menu.whisper', 5_000);
    expect(await menuNames()).toEqual(['私聊', '离开']);
    const now = (await harness.snap()).hero;
    expect([now.x, now.y]).toEqual([stood.x, stood.y]);
    await harness.tapHud('player_menu.whisper');
    await harness.waitForHud('sheet.chat', 5_000);
    expect((await harness.hudTexts())['chat.target']).toBe('结义同伴乙');
    await harness.tapHud('chat.close');
    await sleep(200);

    // TC-09.1 & TC-09.2: All 6 Chat Channels (World 0, Map 1, Near 2, Team 3, Guild 4, Whisper 5) + Clear Chat!
    await harness.tapHud('hud.chat_pill');
    await harness.waitForHud('sheet.chat', 5_000);

    // The page still shows the talk with 结义同伴乙; the overview shows all.
    await harness.tapHud('chat.tab.-1');
    let firstChat = true;
    for (const [chId, msgText] of [
      [0, '世界频道问好E2E'],
      [1, '本图频道集结E2E'],
      [2, '附近当面寒暄E2E'],
      [3, '队伍协同作战E2E'],
      [4, '宗门同心协力E2E'],
    ] as const) {
      if (!firstChat && chId !== 4) {
        await sleep(2_150); // Status.cpp SendChatText 2000ms anti-spam interval
      }
      firstChat = false;
      await harness.eval(`(() => {
        const sel = document.querySelector('[data-hud-id="chat.send_ch"]');
        if (sel) { sel.value = String(${chId}); sel.dispatchEvent(new Event('change', { bubbles: true })); }
      })()`);
      await sleep(80);
      await harness.fillInput('chat.input', msgText);
      await sleep(80);
      await harness.tapHud('chat.send');
      await peer.waitUntil(
        async () =>
          ((await peer.snap())?.chat?.lines ?? []).some((l: any) => String(l.text).includes(msgText))
            ? true
            : null,
        8_000,
        `peer received ch=${chId} message "${msgText}"`,
      );
    }

    // Whisper (ch=5) to 结义同伴乙 (wait out 2000ms interval from previous non-guild send)
    await sleep(2_150);
    await harness.eval(`(() => {
      const sel = document.querySelector('[data-hud-id="chat.send_ch"]');
      if (sel) { sel.value = '5'; sel.dispatchEvent(new Event('change', { bubbles: true })); }
    })()`);
    await harness.waitForHud('chat.target', 4_000);
    await harness.fillInput('chat.target', '结义同伴乙');
    await harness.fillInput('chat.input', '千里传音密语E2E');
    await sleep(80);
    await harness.tapHud('chat.send');
    await peer.waitUntil(
      async () =>
        ((await peer.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('千里传音密语E2E'),
        )
          ? true
          : null,
      8_000,
      'peer received private whisper',
    );

    // Peer replies in Near channel -> Android receives + clears chat!
    await peer.act('chat_send', '收到密语同伴回礼', 2);
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('收到密语同伴回礼'),
        )
          ? true
          : null,
      8_000,
      'Android received peer reply',
    );

    // TC-09.13: a refused line stays in the box, with the reason in the window.
    await harness.eval(`(() => {
      const sel = document.querySelector('[data-hud-id="chat.send_ch"]');
      if (sel) { sel.value = '2'; sel.dispatchEvent(new Event('change', { bubbles: true })); }
    })()`);
    await sleep(2_150);
    await harness.fillInput('chat.input', '刀光剑影');
    await harness.tapHud('chat.send');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['chat.input'] === '' ? true : null),
      4_000,
      'a sent line leaves the box',
    );
    await sleep(2_150);
    await harness.fillInput('chat.input', '刀光剑影');
    await harness.tapHud('chat.send');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['chat.notice']?.includes('相同的话') ? true : null),
      4_000,
      'the reason of the refusal is in the window',
    );
    expect((await harness.hudTexts())['chat.input']).toBe('刀光剑影');
    await harness.fillInput('chat.input', '');

    // TC-09.14: earlier messages can be picked again; a channel can be shut.
    await harness.tapHud('chat.history_btn');
    await harness.tapHud('chat.history.sent.0');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['chat.input'] === '刀光剑影' ? true : null),
      4_000,
      'an earlier message is back in the box',
    );
    await harness.fillInput('chat.input', '');
    await harness.tapHud('chat.channels_btn');
    await harness.tapHud('chat.color.25');
    await harness.waitUntil(
      async () => ((await harness.snap())?.chat?.controls?.colors?.[2] === 25 ? true : null),
      4_000,
      '附近 has its new colour',
    );
    await harness.tapHud('chat.switch.0');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) => l.ch === 0) ? null : true,
      4_000,
      '世界 is switched off',
    );
    await harness.tapHud('chat.switch.0');
    await harness.tapHud('chat.channels_btn');

    // TC-09.15: a tap on somebody's line offers the desktop's name menu.
    await sleep(2_150);
    await peer.act('chat_send', '谁来组队', 2);
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['chat.newest']?.includes('谁来组队') ? true : null),
      8_000,
      "the peer's line is the newest",
    );
    await harness.tapHud('chat.newest');
    await harness.waitForHud('chat.menu', 4_000);
    expect((await harness.snap()).chat.controls.menu).toEqual({
      name: '结义同伴乙',
      actions: ['私聊', '好友', '屏蔽', '组队', '申请', '入帮', '@TA'],
    });
    await harness.tapHud('chat.menu.0');
    await harness.waitForHud('chat.target', 4_000);
    expect((await harness.hudTexts())['chat.target']).toBe('结义同伴乙');

    // TC-09.16: 私聊 shows the lines with one person; an unread one is counted
    // on the tab until the player looks.
    const chat = async () => (await harness.snap()).chat;
    // A row without a text is the date in front of a day.
    const said = async () => ((await chat()).lines as any[]).filter((line) => line.text !== undefined);
    const texts = async () => (await said()).map((line) => line.text);
    expect((await chat()).partner).toBe('结义同伴乙');
    expect((await texts()).some((text) => text.includes('千里传音密语E2E'))).toBe(true);
    expect((await texts()).some((text) => text.includes('谁来组队'))).toBe(false);
    await harness.tapHud('chat.tab.-1');

    // TC-09.20: "@" offers who spoke last; a tap finishes the name, and what
    // is written next stands behind it.
    await harness.fillInput('chat.input', '早 @');
    await harness.waitForHud('chat.mention.0', 4_000);
    expect((await chat()).mentions[0]).toBe('结义同伴乙');
    await harness.tapHud('chat.mention.0');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['chat.input'] === '早 @结义同伴乙 ' ? true : null),
      4_000,
      'the name is in the line',
    );
    expect((await harness.hudMap())['chat.mention.0']).toBeUndefined();
    await harness.fillInput('chat.input', '');
    await sleep(2_150);
    await peer.act('chat_send', '@结义队长甲 在吗', 2);
    await harness.waitUntil(
      async () => ((await said()).some((line) => line.mention && line.text.includes('在吗')) ? true : null),
      8_000,
      'a line that names me stands out',
    );

    // TC-09.17: a place in a line walks there, and the page makes room.
    const start = (await harness.snap()).hero;
    const goal = { x: Math.round(start.x) + 128, y: Math.round(start.y) };
    await sleep(2_150);
    await peer.act('chat_send', `来这里[${start.map ?? '杭州城'} (${goal.x}, ${goal.y})]`, 2);
    // An older line has such a key too, and looking for the key scrolls there:
    // the new line has to be on the page first.
    await harness.waitUntil(
      async () => ((await said()).some((line) => line.text.includes('来这里')) ? true : null),
      8_000,
      'the line with a place',
    );
    await sleep(300);
    await harness.waitForHud('chat.link.place', 8_000);
    await harness.tapHud('chat.link.place');
    await harness.waitUntil(
      async () => (Math.abs((await harness.snap()).hero.x - goal.x) < 64 ? true : null),
      15_000,
      'the hero walks to the place in the line',
    );
    expect((await harness.hudMap())['sheet.chat']).toBeUndefined();

    // TC-09.18: 我的坐标 goes behind what is already written.
    await harness.tapHud('hud.chat_pill');
    await harness.tapHud('chat.tab.-1');
    await harness.fillInput('chat.input', '我在');
    await sleep(300);
    await harness.tapHud('chat.my_place');
    await harness.waitUntil(
      async () => (/^我在\[.+ \(\d+, \d+\)\]$/.test((await harness.hudTexts())['chat.input'] ?? '') ? true : null),
      4_000,
      'the own place stands behind the text',
    );
    await harness.fillInput('chat.input', '');

    // TC-09.19: 展示 in the bag puts the name into the line; the other player
    // reads what the thing is.
    await harness.tapHud('chat.close');
    await harness.act('chat_show', `bag:${(await harness.snap()).bag.items[0].slot}`);
    await harness.tapHud('hud.chat_pill');
    await harness.waitUntil(
      async () => (/^\[.+\]$/.test((await harness.hudTexts())['chat.input'] ?? '') ? true : null),
      4_000,
      'the name of the thing is in the box',
    );
    await sleep(2_150);
    await harness.tapHud('chat.send');
    await peer.waitUntil(
      async () => {
        const links = ((await peer.snap()).chat.lines as any[]).flatMap((line) => line.links ?? []);
        return links.some((link) => (link.hint ?? []).length > 0) ? true : null;
      },
      8_000,
      'the other player can look at the thing',
    );
    await harness.waitForHud('chat.link.item', 4_000);
    await harness.eval(`(() => {
      const sel = document.querySelector('[data-hud-id="chat.send_ch"]');
      if (sel) { sel.value = '2'; sel.dispatchEvent(new Event('change', { bubbles: true })); }
    })()`);

    // TC-09.11: more lines than one page. The newest line stays on screen,
    // unless the player has scrolled up to read; opening the window again
    // shows the newest line.
    const newestShows = (text: string, label: string) =>
      harness.waitUntil(
        async () => {
          const [rects, texts] = [await harness.hudMap(), await harness.hudTexts()];
          const row = rects['chat.newest'];
          const input = rects['chat.input'];
          if (!row || !input || !texts['chat.newest']?.includes(text)) return null;
          // A row cut off at the edge of the list is reported with less height.
          return row[3] >= input[3] * 0.75 && row[1] + row[3] <= input[1] ? true : null;
        },
        6_000,
        label,
      );
    // Unlike each other: the client refuses a line much like a recent one.
    for (const text of [
      '春眠不觉晓',
      '床前明月光',
      '白日依山尽',
      '千里江陵还',
      '红豆生南国',
      '松下问童子',
      '独坐幽篁里',
      '空山新雨后',
    ]) {
      await sleep(2_150);
      await peer.act('chat_send', text, 2);
      await newestShows(text, `"${text}" on screen`);
    }
    // Drag the list down from its upper part, away from the screen edges.
    const last = await harness.waitForHud('chat.newest');
    const x = String(Math.round(last[0] + last[2] / 2));
    const listTop = last[1] - last[3] * 6;
    harness.adb(
      'shell', 'input', 'swipe',
      x, String(Math.round(listTop)), x, String(Math.round(last[1])), '400',
    );
    await harness.waitUntil(
      async () => ((await harness.hudMap())['chat.newest'] ? null : true),
      4_000,
      'scrolled up, newest line off screen',
    );
    await sleep(2_150);
    await peer.act('chat_send', '夜来风雨声', 2);
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.chat?.lines ?? []).some((l: any) =>
          String(l.text).includes('夜来风雨声'),
        )
          ? true
          : null,
      8_000,
      'line received while reading older ones',
    );
    await sleep(500);
    expect((await harness.hudMap())['chat.newest']).toBeUndefined();
    // TC-09.21: the key over the list says so and goes there.
    expect((await harness.hudTexts())['chat.to_newest']).toBe('有新消息');
    await harness.tapHud('chat.to_newest');
    await newestShows('夜来风雨声', 'newest line after the key');
    expect((await harness.hudMap())['chat.to_newest']).toBeUndefined();
    await harness.tapHud('chat.close');
    await sleep(200);
    await harness.tapHud('hud.chat_pill');
    await newestShows('夜来风雨声', 'newest line after opening the window again');
    const shortRow = (await harness.hudMap())['chat.newest'];

    // TC-09.11b: a long message (within server's 79-GBK-byte chat cap) and a
    // long message with a right-side place link both wrap cleanly inside the
    // drawer width instead of clipping horizontally past the edge.
    const longLine =
      '长消息自动换行验收：齐天大圣每六击必暴并对世界首领与通天塔首领增伤不截断';
    await sleep(2_150);
    await peer.act('chat_send', longLine, 2);
    await newestShows('通天塔首领增伤不截断', 'long message wrapped and visible');
    const wrappedRects = await harness.hudMap();
    const longRow = wrappedRects['chat.newest'];
    const chatSheet = wrappedRects['sheet.chat'];
    expect(longRow).toBeDefined();
    expect(chatSheet).toBeDefined();
    expect(longRow[3]).toBeGreaterThanOrEqual(shortRow[3]);
    expect(longRow[0] + longRow[2]).toBeLessThanOrEqual(chatSheet[0] + chatSheet[2] + 4);

    await sleep(2_150);
    await peer.act(
      'chat_send',
      '超长带坐标消息验收：齐天大圣打首领增伤[杭州城 (8142, 7777)]',
      2,
    );
    await newestShows('超长带坐标消息验收', 'long message with place link visible');
    const linkRects = await harness.hudMap();
    const linkRow = linkRects['chat.newest'];
    const linkBtn = linkRects['chat.link.place'];
    expect(linkRow[0] + linkRow[2]).toBeLessThanOrEqual(chatSheet[0] + chatSheet[2] + 4);
    expect(linkBtn).toBeDefined();
    expect(linkBtn[0] + linkBtn[2]).toBeLessThanOrEqual(chatSheet[0] + chatSheet[2] + 4);
    if (process.env.XLQY_E2E_SHOTS) {
      mkdirSync(process.env.XLQY_E2E_SHOTS, { recursive: true });
      const png = execFileSync(harness.adbBin, ['-s', harness.serial, 'exec-out', 'screencap', '-p'], {
        maxBuffer: 32 * 1024 * 1024,
      });
      writeFileSync(join(process.env.XLQY_E2E_SHOTS, 'chat_drawer_long_wrap.png'), png);
    }

    // TC-09.22: the search leaves the lines with the words and their date.
    await harness.fillInput('chat.search', '江陵');
    await harness.waitUntil(
      async () => ((await said()).length === 1 ? true : null),
      4_000,
      'one line has the words',
    );
    expect(await texts()).toEqual([expect.stringContaining('千里江陵还')]);
    expect((await harness.hudTexts())['chat.day']).toBe('今天');
    await harness.fillInput('chat.search', '');
    await harness.waitUntil(
      async () => ((await said()).length > 1 ? true : null),
      4_000,
      'all lines are back',
    );

    // TC-09.23: the people around, and a talk with one of them.
    await harness.tapHud('chat.people');
    await harness.waitForHud('chat.person.0.talk', 4_000);
    expect((await harness.hudTexts())['chat.person.0']).toContain('结义同伴乙');
    await harness.tapHud('chat.person.0.talk');
    await harness.waitUntil(
      async () => ((await chat()).partner === '结义同伴乙' && (await chat()).people == null ? true : null),
      4_000,
      'the talk with him is open',
    );

    // TC-09.24: one kind of system line on the 系统 tab, and 精简 for the
    // lines on the screen.
    await harness.tapHud('chat.tab.6');
    await harness.tapHud('chat.kind.1');
    await harness.waitUntil(
      async () => ((await chat()).kinds.only === 1 ? true : null),
      4_000,
      'only one kind is listed',
    );
    await harness.tapHud('chat.kind.-1');
    await harness.tapHud('chat.channels_btn');
    await harness.tapHud('chat.box.short');
    await harness.waitUntil(
      async () => ((await chat()).kinds.short === true ? true : null),
      4_000,
      '精简 is on',
    );
    await harness.tapHud('chat.box.short');
    await harness.tapHud('chat.box.clear');
    await harness.tapHud('chat.channels_btn');
    await harness.tapHud('chat.tab.-1');
    await harness.tapHud('chat.clear');
    await harness.tapHud('chat.clear_no');
    await sleep(300);
    expect((await harness.snap()).chat.lines.length).toBeGreaterThan(0);
    await harness.tapHud('chat.clear');
    await harness.tapHud('chat.clear_yes');
    await harness.waitUntil(
      async () => (((await harness.snap())?.chat?.lines ?? []).length === 0 ? true : null),
      5_000,
      'chat lines cleared locally',
    );
    await harness.tapHud('chat.close');
    await sleep(200);

    // TC-09.8, TC-09.9 & TC-09.10: Friends (add + approve), Enemies (add + remove), Blocked (add + remove) + Leave Team
    await harness.tapHud('menu.more');
    await harness.tapHud('more.social');
    await harness.waitForHud('sheet.social', 5_000);
    await harness.tapHud('sheet.social.tab.friends');
    await sleep(150);

    // Add Friend
    await harness.fillInput('social.rel_input', '结义同伴乙');
    await sleep(80);
    await harness.tapHud('social.rel_add');
    const friendPrompt = await peer.waitUntil(
      async () => (await peer.snap())?.prompt ?? null,
      8_000,
      'peer received friend request',
    );
    await peer.act('prompt_decide', `${friendPrompt.subKind}:${friendPrompt.target}`, 1);
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.friends ?? []).some(
          (f: any) => f.name === '结义同伴乙' && f.online === true,
        )
          ? true
          : null,
      8_000,
      '结义同伴乙 added to online Friends list',
    );
    await harness.tapHud('social.friend_profile.0');
    await harness.waitUntil(
      async () => ((await harness.snap())?.social?.userData?.page === 'profile' ? true : null),
      8_000,
      'friend profile card',
    );
    await harness.tapHud('social.userdata_close');
    await sleep(150);
    // Remove from Friends first ("好友不能加为仇人") — also verifies FriendRemove!
    await harness.tapHud('social.rel_del.0');
    await harness.waitUntil(
      async () =>
        String((await harness.snap())?.prompt?.msg ?? '').includes('确定删除好友结义同伴乙')
          ? true
          : null,
      4_000,
      'the question names the friend',
    );
    await harness.tapHud('prompt.cancel');
    await sleep(300);
    expect((await harness.snap()).social.friends.length).toBe(1);
    await harness.tapHud('social.rel_del.0');
    await harness.waitForHud('prompt.confirm', 4_000);
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.friends ?? []).length === 0 ? true : null),
      6_000,
      '结义同伴乙 removed from Friends list',
    );

    // TC-09.16: the peer asks for friendship: 婉拒 changes nothing, 同意 does.
    for (const accept of [false, true]) {
      await sleep(1_000);
      await peer.act('friend_add', '结义队长甲');
      await harness.waitUntil(
        async () => ((await harness.snap())?.prompt?.subKind === 'friend_invite' ? true : null),
        8_000,
        'friend request of the peer on screen',
      );
      await harness.tapHud(accept ? 'prompt.accept' : 'prompt.reject');
      await harness.waitUntil(
        async () => {
          const s = await harness.snap();
          return !s?.prompt && (s?.social?.friends ?? []).length === (accept ? 1 : 0) ? true : null;
        },
        8_000,
        accept ? 'friends after 同意' : 'no friend after 婉拒',
      );
    }
    await harness.tapHud('social.rel_del.0');
    await harness.tapHud('prompt.confirm');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.friends ?? []).length === 0 ? true : null),
      6_000,
      'friend removed again',
    );

    // Enemies list add & remove (TC-09.9)
    await harness.tapHud('social.rel_tab.enemies');
    await sleep(120);
    await harness.fillInput('social.rel_input', '结义同伴乙');
    await sleep(80);
    await harness.tapHud('social.rel_add');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.enemies ?? []).some((e: any) => e.name === '结义同伴乙')
          ? true
          : null,
      6_000,
      '结义同伴乙 added to Enemies list',
    );
    await harness.tapHud('social.rel_del.0');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.enemies ?? []).length === 0 ? true : null),
      6_000,
      '结义同伴乙 removed from Enemies list',
    );

    // Blocked list add & remove (TC-09.10)
    await harness.tapHud('social.rel_tab.blocked');
    await sleep(120);
    await harness.fillInput('social.rel_input', '结义同伴乙');
    await sleep(80);
    await harness.tapHud('social.rel_add');
    await harness.waitUntil(
      async () =>
        ((await harness.snap())?.social?.blocked ?? []).some((b: any) => b.name === '结义同伴乙')
          ? true
          : null,
      6_000,
      '结义同伴乙 added to Blocked list',
    );
    await harness.tapHud('social.rel_del.0');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.blocked ?? []).length === 0 ? true : null),
      6_000,
      '结义同伴乙 removed from Blocked list',
    );

    // Leave Team cleanly
    await harness.tapHud('sheet.social.tab.team');
    await sleep(150);
    await harness.tapHud('social.team_leave');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.team?.members ?? []).length === 0 ? true : null),
      6_000,
      'left team cleanly',
    );
    await harness.tapHud('social.team_new');
    await harness.waitUntil(
      async () => (((await harness.snap())?.social?.team?.members ?? []).length === 1 ? true : null),
      6_000,
      'team created with 创建队伍',
    );
    await harness.tapHud('sheet.social.close');

    peer.close();
    harness.assertNoJsExceptions();
  });
});
