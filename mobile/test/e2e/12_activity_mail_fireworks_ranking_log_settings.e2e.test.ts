import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { HEADLESS, MobileDeviceHarness, sleep } from './harness';

const SUITE_12_WORLD = {
  format: 'xlqy-test-world',
  id: 'mobile/activity-mail-fireworks-ranking-log-settings',
  random_seed: 261212,
  clock: { kind: 'system' },
  accounts: [
    {
      id: 'utility-account',
      password: { kind: 'test-default' },
      characters: [
        {
          id: 'utility-player',
          name: '九州巡察使',
          archetype: 'fresh-character',
          profession: 'taoist',
          gender: 'female',
          level: 90,
          ascension: 3,
          numen: 50000,
          fame: 200,
          currencies: { gold: 80000, item_gold: 500 },
          location: { map: '杭州城', x: 8142, y: 7777 },
        },
      ],
    },
  ],
  guilds: [
    {
      id: 'utility-guild',
      name: '苍穹仙盟',
      level: 3,
      fame: 100,
      treasury: 50000,
      members: [
        {
          character: 'utility-player',
          authority: 'master',
          position: '帮主',
          title: '盟主',
          contribution: 300,
        },
      ],
    },
  ],
};

describe('12 · Activity Hub, Mailbox + Fireworks, 6 Leaderboards, PlayerLog, World Zoom, Locale Switch & Back Stack', () => {
  const harness = new MobileDeviceHarness();

  beforeAll(async () => {
    await harness.start({
      worldJson: SUITE_12_WORLD,
      recordSlug: 'e2e_12_activity_mail_ranking_log_settings',
    });
  });

  afterAll(async () => {
    await harness.stop();
  });

  it('TC-12.1..12.10: signs in & browses Activity tabs, plays fireworks & claims/cleans mail, types a gift code, views all 6 rankings & PlayerLog, zooms 50–100% at 1:1, toggles zh/en locale, and walks Android Back stack', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'utility-account' });

    // TC-12.1 & TC-12.2: Activity Hub daily sign-in, chests, commissions, weekly & guide tabs!
    await harness.tapHud('menu.more');
    await harness.tapHud('more.activity');
    await harness.waitForHud('sheet.activity', 5_000);

    if ((await harness.snap())?.activity?.unsignedToday) {
      await harness.tapHud('activity.signin');
      await harness.waitUntil(
        async () => ((await harness.snap())?.activity?.unsignedToday === false ? true : null),
        6_000,
        'daily sign-in completed',
      );
    }
    await harness.tapHud('activity.chest.0');
    await sleep(150);

    // 每日任务: pick the first option, then give it back.
    const firstTask = async () => (await harness.snap())?.activity?.daily?.tasks?.options?.[0]?.state;
    await harness.tapHud('sheet.activity.tab.tasks');
    await harness.tapHud('daily.task.0.choose');
    await harness.waitUntil(async () => ((await firstTask()) === 'chosen' ? true : null), 6_000, 'task chosen');
    await harness.tapHud('daily.task.0.drop');
    await harness.waitUntil(async () => ((await firstTask()) === 'open' ? true : null), 6_000, 'task dropped');

    for (const tabId of ['purchase', 'calendar', 'welfare', 'weekly', 'guide', 'daily']) {
      await harness.tapHud(`sheet.activity.tab.${tabId}`);
      if (tabId === 'weekly') await harness.waitForHud('activity.season.10', 5_000);
      await sleep(180);
    }
    await harness.tapHud('sheet.activity.close');
    await sleep(200);

    // TC-12.3 & TC-12.4: Stage-clear fireworks (click-through!) + Mailbox unread badge, single claim, claim all & delete read!
    await harness.debugSimPost(
      `/debug/simulation/stage/clear?map=${encodeURIComponent('杭州城')}&activity=0&stage=1&stages=10&finished=false&title=${encodeURIComponent('通天塔第1层')}`,
    );
    // The shared 过关特效 show plays: rockets and sparks plus the title banner.
    await harness.waitUntil(
      async () => {
        const fx = (await harness.renderReport()).fireworks;
        return fx?.playing && fx.title === '通天塔第1层' && fx.sparks > 6 ? true : null;
      },
      3_000,
      'stage-clear fireworks with sparks and the 通天塔第1层 banner',
    );
    await harness.debugSimPost(
      `/debug/simulation/mailbox/send?name=${encodeURIComponent('九州巡察使')}&title=${encodeURIComponent('首通飞鸽奖')}&item=${encodeURIComponent('金创药')}&count=2&gold=5000`,
    );
    await harness.debugSimPost(
      `/debug/simulation/mailbox/send?name=${encodeURIComponent('九州巡察使')}&title=${encodeURIComponent('二层飞鸽奖')}&item=${encodeURIComponent('益元丹')}&count=3&gold=4000`,
    );

    await harness.waitUntil(
      async () => (((await harness.snap())?.mailbox?.badge ?? 0) >= 2 ? true : null),
      8_000,
      'HUD mailbox unread badge >= 2',
    );

    // Fireworks must remain click-through: tapping menu.more -> more.mail works immediately!
    const goldPreMail = (await harness.snap()).hero.gold as number;
    await harness.tapHud('menu.more');
    await harness.tapHud('more.mail');
    await harness.waitForHud('sheet.mail', 5_000);

    const rows0 = await harness.waitUntil(
      async () => {
        const rs = (await harness.snap())?.mailbox?.rows ?? [];
        return rs.length >= 2 ? rs : null;
      },
      6_000,
      '2 reward mails listed in Mailbox sheet',
    );
    await harness.tapHud(`mail.row.${rows0[0].id}`);
    await harness.waitForHud('mail.claim', 5_000);
    await harness.tapHud('mail.claim');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.gold >= goldPreMail + 4000 ? true : null),
      6_000,
      'single mail reward claimed',
    );

    await harness.tapHud('mail.claim_all');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.gold === goldPreMail + 9000 ? true : null),
      6_000,
      'mail.claim_all claimed remaining mail rewards',
    );

    await harness.tapHud('mail.del_read');
    await harness.waitUntil(
      async () => (((await harness.snap())?.mailbox?.rows ?? []).length === 0 ? true : null),
      6_000,
      'mail.del_read cleaned all read/claimed mails',
    );

    // 兑换礼包码: the input comes up over the mailbox; a wrong code is refused
    // and can be typed again.
    await harness.tapHud('mail.gift_code');
    await harness.waitForHud('dialogue.input', 5_000);
    await harness.fillInput('dialogue.input', '0000-0000-0000-0000');
    await harness.tapHud('dialogue.submit');
    await harness.waitUntil(
      async () =>
        String((await harness.snap())?.convo?.text ?? '').includes('礼包码不对') ? true : null,
      5_000,
      'an unknown gift code is refused',
    );
    await harness.tapHud('dialogue.continue');
    await harness.waitForHud('dialogue.input', 5_000);
    await harness.tapHud('dialogue.close');
    await sleep(200);
    await harness.tapHud('sheet.mail.close');
    await sleep(200);

    // TC-12.5: 风云排行 — cycle all 5 leaderboards (等级/元神/好感/杀手/帮派)
    await harness.tapHud('menu.more');
    await harness.tapHud('more.ranking');
    await harness.waitForHud('sheet.ranking', 5_000);
    for (const catIdx of [0, 1, 3, 4, 5]) {
      await harness.tapHud(`sheet.ranking.tab.${catIdx}`);
      await harness.waitUntil(
        async () => ((await harness.snap())?.ranking?.category === catIdx ? true : null),
        5_000,
        `ranking category ${catIdx} active`,
      );
      await sleep(150);
    }
    // A person of the list becomes the one to whisper to.
    await harness.tapHud('sheet.ranking.tab.0');
    const ranked = await harness.waitUntil(
      async () => {
        const r = (await harness.snap())?.ranking;
        return r?.category === 0 && r.rows?.length > 0 ? String(r.rows[0][0]) : null;
      },
      5_000,
      '等级榜 listed',
    );
    await harness.tapHud('ranking.row.0');
    await harness.waitForHud('sheet.chat', 5_000);
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['chat.target'] === ranked ? true : null),
      4_000,
      'ranking row fills the whisper target',
    );
    await harness.tapHud('sheet.chat.close');
    await sleep(200);

    // Enough entries for a second page of the log.
    for (let k = 0; k < 20; k += 1) {
      await harness.debugSimPost(
        `/debug/simulation/mailbox/send?name=${encodeURIComponent('九州巡察使')}&title=${encodeURIComponent(`日志${k}`)}&item=${encodeURIComponent('金创药')}&count=1&gold=1`,
      );
    }
    const goldPreLog = (await harness.snap()).hero.gold as number;
    await harness.tapHud('menu.more');
    await harness.tapHud('more.mail');
    await harness.waitForHud('sheet.mail', 5_000);
    await harness.waitUntil(
      async () => (((await harness.snap())?.mailbox?.badge ?? 0) >= 20 ? true : null),
      8_000,
      '20 more mails',
    );
    await harness.tapHud('mail.claim_all');
    await harness.waitUntil(
      async () => ((await harness.snap())?.hero?.gold >= goldPreLog + 20 ? true : null),
      6_000,
      '20 mails claimed',
    );
    await harness.tapHud('sheet.mail.close');

    // TC-12.6: 江湖日志 (PlayerLog) + category filters
    await harness.tapHud('menu.more');
    await harness.tapHud('more.log');
    await harness.waitForHud('sheet.log', 5_000);
    for (const fIdx of [1, 3, 9, 0]) {
      await harness.tapHud(`log.cat.${fIdx}`);
      await harness.waitUntil(
        async () => ((await harness.snap())?.playerLog?.filter === fIdx ? true : null),
        4_000,
        `PlayerLog filter ${fIdx} selected`,
      );
    }
    // Older pages, back to the first entry.
    const firstPage = (await harness.waitUntil(
      async () => {
        const l = (await harness.snap())?.playerLog;
        return l && !l.loading && l.rows?.length > 0 ? l : null;
      },
      5_000,
      'newest log entries read',
    )) as { rows: unknown[]; hasMore: boolean };
    if (firstPage.hasMore) {
      // A finger pulls the list up until its end comes near.
      await harness.waitUntil(
        async () => {
          if ((await harness.snap()).playerLog.rows.length > firstPage.rows.length) return true;
          await harness.swipeHud('sheet.log', 0, -220, 250);
          return null;
        },
        15_000,
        'an older page of the log',
        400,
      );
    } else {
      expect(firstPage.rows.length).toBeLessThanOrEqual(30);
    }
    await harness.tapHud('sheet.log.close');
    await sleep(200);

    // TC-12.7, TC-12.8 & TC-12.9: System Settings — World Zoom 50%..100% (1:1 aspect gate!), SetLocale zh/en, SystemOption toggles!
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.waitForHud('sheet.settings', 5_000);

    const screenRatio = await harness.eval<number>('window.innerWidth / window.innerHeight');
    for (const pct of [50, 60, 70, 80, 90, 100]) {
      await harness.tapHud(`settings.zoom.${pct}`);
      await harness.waitUntil(
        async () => ((await harness.snap())?.settings?.zoomPct === pct ? true : null),
        4_000,
        `world zoom ${pct}%`,
      );
      const r = await harness.renderReport();
      const wv = r.camera?.world_viewport;
      if (wv && wv.max_x > wv.min_x && wv.max_y > wv.min_y) {
        const worldRatio = (wv.max_x - wv.min_x) / (wv.max_y - wv.min_y);
        expect(Math.abs(worldRatio - screenRatio) / screenRatio).toBeLessThan(0.03);
      }
    }

    // The look switches change the HUD under the sheet; the ones without a
    // meaning on a phone are not listed.
    const listed = (await harness.snap()).settings.options.map((o: any) => o.idx);
    for (const gone of [2, 5, 16, 19, 21, 22]) expect(listed).not.toContain(gone);
    expect(listed).toContain(25); // 发送错误报告
    expect((await harness.hudMap())['hud.minimap']).toBeDefined();
    await harness.tapHud('settings.opt.24'); // 小地图显示
    await harness.waitUntil(
      async () => ((await harness.hudMap())['hud.minimap'] ? null : true),
      4_000,
      '小地图显示 hides the minimap',
    );
    await harness.tapHud('settings.opt.24');
    await harness.waitForHud('hud.minimap', 4_000);
    await harness.tapHud('settings.opt.12'); // 小地图坐标显示
    await harness.waitUntil(
      async () => (/\d/.test((await harness.hudTexts())['hud.map_pill'] ?? '1') ? null : true),
      4_000,
      '小地图坐标显示 leaves only the name of the map',
    );
    await harness.tapHud('settings.opt.12');

    // 界面大小: the pad shrinks with the rest, the world stays as it is.
    const padWidth = async () => (await harness.hudMap())['hud.joystick']?.[2] ?? 0;
    const padFull = await padWidth();
    await harness.tapHud('settings.ui_scale.80');
    await harness.waitUntil(
      async () => (Math.abs((await padWidth()) / padFull - 0.8) < 0.02 ? true : null),
      4_000,
      'interface at 80%',
    );
    await harness.tapHud('settings.ui_scale.100');
    await harness.waitUntil(
      async () => (Math.abs((await padWidth()) / padFull - 1) < 0.02 ? true : null),
      4_000,
      'interface back at 100%',
    );

    // 复制日志 and 五行说明
    await harness.tapHud('settings.copy_log');
    await harness.waitUntil(
      async () => ((await harness.hudTexts())['settings.copy_log']?.includes('已复制') ? true : null),
      4_000,
      'log copied',
    );
    await harness.tapHud('settings.help.wuxing');
    // The texts come up to 0.2 s late, and an empty one is not listed: without
    // this wait a picture that was never read would pass too.
    await harness.waitForHud('help.wuxing.close', 4_000);
    await sleep(500);
    await harness.waitUntil(
      async () => {
        const state = (await harness.hudTexts())['help.wuxing.state'] ?? '';
        // Without the art the headless client has no picture to show.
        return state === '' || (HEADLESS && state === '这一页读不出来') ? true : null;
      },
      6_000,
      '五行说明 picture read',
    );
    await harness.tapHud('help.wuxing.close');
    await sleep(200);

    // Locale switch zh -> en -> zh (TC-12.8)
    await harness.tapHud('settings.locale.en');
    await harness.waitUntil(
      async () => ((await harness.snap())?.settings?.locale === 'en' ? true : null),
      5_000,
      'locale switched to English',
    );
    await harness.tapHud('settings.locale.zh');
    await harness.waitUntil(
      async () => ((await harness.snap())?.settings?.locale === 'zh' ? true : null),
      5_000,
      'locale restored to Chinese',
    );

    // SystemOption checkbox toggles + Native Audio BGM/SFX mute sync (TC-12.9)
    // No sound files and no sound device without a phone.
    if (!HEADLESS) {
      const audioPreMute = (await harness.renderReport()).audio;
      expect(audioPreMute?.bgmPlaying).toBe(true);
      expect(Number(audioPreMute?.totalSfxPlayed ?? 0)).toBeGreaterThan(0);

      await harness.tapHud('settings.opt.4'); // SystemOption::Music (index 4) mute toggle
      await harness.waitUntil(
        async () => {
          const a = (await harness.renderReport()).audio;
          return a?.musicEnabled === false && a?.bgmPlaying === false ? true : null;
        },
        4_000,
        'Music toggle stops BGM immediately',
      );
      await harness.tapHud('settings.opt.4'); // Restore Music
      await harness.waitUntil(
        async () => ((await harness.renderReport()).audio?.bgmPlaying === true ? true : null),
        4_000,
        'Music toggle resumes BGM immediately',
      );

      await harness.tapHud('settings.opt.3'); // SystemOption::Sound (index 3) SFX mute toggle
      await harness.waitUntil(
        async () => ((await harness.renderReport()).audio?.soundEnabled === false ? true : null),
        4_000,
        'Sound toggle mutes SFX pool',
      );
      await harness.tapHud('settings.opt.3'); // Restore Sound
    }

    const opt0Before = Boolean((await harness.snap()).settings.options[0].checked);
    await harness.tapHud('settings.opt.0');
    await harness.waitUntil(
      async () => (Boolean((await harness.snap())?.settings?.options?.[0]?.checked) !== opt0Before ? true : null),
      4_000,
      'toggled SystemOption 0',
    );
    await harness.tapHud('settings.opt.0'); // restore

    // TC-12.10: Android Hardware KEYCODE_BACK full navigation stack!
    // 1) Back closes active Settings sheet
    harness.pressBack();
    await harness.waitUntil(
      () => harness.eval<boolean>(`!document.querySelector('[data-hud-id="sheet.settings"]')`),
      5_000,
      'KEYCODE_BACK closed Settings sheet',
    );

    // 2) Back closes More popover
    await harness.tapHud('menu.more');
    await harness.waitForHud('hud.more_popover', 4_000);
    harness.pressBack();
    await harness.waitUntil(
      () => harness.eval<boolean>(`!document.querySelector('[data-hud-id="hud.more_popover"]')`),
      5_000,
      'KEYCODE_BACK closed More popover',
    );

    // 3) Back closes NPC Dialogue card
    const nearNpc = await harness.waitUntil(
      async () => ((await harness.snap())?.interact?.talk ?? [])[0] ?? null,
      6_000,
      'nearby NPC for dialogue back-key test',
    );
    await harness.tapHud('hud.talk');
    await harness.waitForHud('sheet.dialogue', 6_000);
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo?.requiresResponse === true ? true : null),
      5_000,
      'NPC Line dialogue ready for response',
    );
    await sleep(150);
    // First KEYCODE_BACK advances Line ("少侠需要我帮你些什么？") -> ChoiceTable ("游戏帮助")
    harness.pressBack();
    await harness.waitUntil(
      async () => {
        const c = (await harness.snap())?.convo;
        return c?.kind === 'ChoiceTable' && c.requiresResponse === true && c.canClose === true ? true : null;
      },
      5_000,
      'KEYCODE_BACK #1 advanced NPC Line to ChoiceTable',
    );
    await sleep(150);
    // Second KEYCODE_BACK cancels ChoiceTable -> closes dialogue completely
    harness.pressBack();
    await harness.waitUntil(
      async () => ((await harness.snap())?.convo === null ? true : null),
      5_000,
      'KEYCODE_BACK closed NPC dialogue',
    );

    // With nothing open Back shows what leaving can mean; Back again returns.
    await sleep(300);
    harness.pressBack();
    await harness.waitForHud('sheet.exit', 4_000);
    await harness.waitForHud('exit.quit', 4_000);
    harness.pressBack();
    await harness.waitUntil(
      async () => ((await harness.hudMap())['sheet.exit'] ? null : true),
      4_000,
      'KEYCODE_BACK closed the exit menu',
    );
    expect((await harness.snap()).inGame).toBe(true);

    // 4) Back stack in pre-game screens: Create -> Select -> Delete Modal -> Select -> Login!
    await harness.act('logout', 'login');
    await harness.waitForHud('login.panel', 10_000);
    await harness.fillInput('login.account', 'utility-account');
    await harness.fillInput('login.password', 'pass1234');
    await harness.tapHud('login.submit');
    await harness.waitForHud('select.panel', 12_000);

    await harness.tapHud('select.create');
    await harness.waitForHud('create.sect_panel', 5_000);
    harness.pressBack();
    await harness.waitForHud('select.panel', 5_000);

    await harness.tapHud('select.delete');
    await harness.waitForHud('delete.modal', 5_000);
    harness.pressBack();
    await harness.waitUntil(
      async () => ((await harness.snap())?.session?.deletePrompt === null ? true : null),
      5_000,
      'KEYCODE_BACK closed delete modal',
    );
    // Only the question goes: the character page stays.
    expect((await harness.snap()).session.screen).toBe('select');

    harness.pressBack();
    await harness.waitForHud('login.panel', 6_000);

    harness.assertNoJsExceptions();
  });

  it('TC-12.11: the chosen language is still chosen after a restart of the app', async () => {
    await harness.launchApp({ clearData: true });
    await harness.loginExisting({ account: 'utility-account' });
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.locale.en');
    await harness.waitUntil(
      async () => ((await harness.snap())?.settings?.locale === 'en' ? true : null),
      5_000,
      'locale switched to English',
    );

    await harness.launchApp({ clearData: false });
    await harness.loginExisting({ account: 'utility-account' });

    expect((await harness.snap()).settings.locale).toBe('en');
    await harness.tapHud('menu.more');
    await harness.tapHud('more.settings');
    await harness.tapHud('settings.locale.zh');
  });
});
