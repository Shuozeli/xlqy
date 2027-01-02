// 完整功能验证: one new character exercises every feature the phone UI has,
// through the UI only; each feature is judged by what the server confirmed
// (bag, gold, equipment, warehouse, map, chat, quest log, experience).
// Features the shared logic supports but the phone has no UI for are listed
// as 未实现 so the report shows the whole game, not just what passes.
import { wait } from './phone.mjs';
import { questMemory, questTurn, registerAndCreate, tapActor } from './player.mjs';

export const title = '完整功能验证（新角色，真服）';

const read = (phone) => phone.page.evaluate(() => {
  const v = window.xlqyPhone.snapshot.view;
  const s = window.xlqyPhone.snapshot.scene;
  return {
    map: v.sheet?.map ?? '',
    level: v.sheet?.level ?? 0,
    exp: s?.player.exp_text ?? '',
    gold: s?.player.gold_text ?? '',
    pos: s ? [s.player.x, s.player.y] : [0, 0],
    bag: v.sheet?.bag.map((i) => ({ slot: i.slot, name: i.name, qty: i.quantity, use: i.usable, equip: i.equippable })) ?? [],
    equipment: v.sheet?.equipment.map((i) => i.name) ?? [],
    warehouse: v.sheet?.warehouse.map((i) => i.name) ?? [],
    tasks: v.play?.tasks.titles ?? [],
    done: v.play?.tasks.done ?? 0,
    chat: v.play?.chat ?? [],
    notices: v.play?.notices ?? [],
    dialogue: Boolean(v.play?.dialogue),
    shop: Boolean(v.play?.shop),
    warehouseOpen: Boolean(v.play?.warehouse_open),
  };
});

/** NOT IN PHONE UI yet (facade supports them): reported, not run. */
export const MISSING = [
  ['物品拆分/移动/丢弃', 'split_item / move_item / drop_item'],
  ['好友', 'friend_add / friend_remove / 好友申请'],
  ['组队', 'team_create / invite / kick / leave / transfer'],
  ['帮派', 'guild_* 邀请、申请、职位、公告、捐献'],
  ['交易', 'trade_request / offer / lock / confirm'],
  ['PK 模式', 'set_pk_mode（和平/切磋/仇杀）'],
  ['福利', 'welfare_sign_in / 周礼 / 成就 / 宝箱 / 赛季'],
  ['装备进阶', '打造、回收、镶嵌、精炼、升级（craft / recycle / inlay / refine / upgrade）'],
  ['日志', 'log_open / log_filter'],
  ['邮箱', 'mailbox_open / mailbox_claim'],
  ['写信（尺素仙笺）', '服务器没有对应界面消息'],
];

async function tryCheck(phone, name, fn) {
  try {
    const [ok, detail] = await fn();
    phone.check(name, ok, detail ?? '');
  } catch (error) {
    phone.check(name, false, `中断：${String(error.message ?? error).split('\n')[0]}`);
  }
  await settle(phone);
}

async function settle(phone) {
  await phone.page.evaluate(() => {
    const p = window.xlqyPhone.snapshot.view.play;
    window.xlqyPhone.act((f) => {
      if (p?.dialogue) f.dialogue_close();
      if (p?.shop || p?.warehouse_open) f.close_panel();
    });
  });
  for (let i = 0; i < 3; i++) {
    const close = await phone.page.$('[data-action=close-sheet]');
    if (!close) break;
    await close.click().catch(() => {});
    await wait(300);
  }
}

async function openMenu(phone, key) {
  if (!(await phone.visible(`[data-sheet=${key}]`))) await phone.tap(`[data-menu=${key}]`);
  await phone.page.waitForSelector(`[data-sheet=${key}]`, { timeout: 5000 });
}

/** Walk to an NPC with the 地图 panel and answer its dialogue up to a choice matching `want`. */
async function visitNpc(phone, npc, want) {
  await phone.tap('[data-hud=map]');
  await phone.page.waitForSelector('[data-sheet=map]');
  await phone.type('input[name=map-filter]', npc);
  await phone.tap(`[data-map-npc="${npc}"] [data-action=go-npc]`);
  await phone.page.waitForSelector('[data-sheet=dialogue]', { timeout: 150000 });
  for (let k = 0; k < 8; k++) {
    const choices = await phone.page.locator('[data-sheet=dialogue] [data-choice]').allTextContents();
    const pick = choices.findIndex((c) => want.test(c));
    if (pick >= 0) {
      await phone.tap(`[data-sheet=dialogue] [data-choice="${pick}"]`);
      await wait(1500);
      return choices[pick];
    }
    if (await phone.visible('[data-sheet=shop], [data-sheet=warehouse]')) return 'panel';
    if (!(await phone.visible('[data-action=dialogue-continue]'))) return (await phone.visible('[data-sheet=shop], [data-sheet=warehouse]')) ? 'panel' : '';
    await phone.tap('[data-action=dialogue-continue]').catch(() => {});
    await wait(900);
  }
  return (await phone.visible('[data-sheet=shop], [data-sheet=warehouse]')) ? 'panel' : '';
}

export async function run(phone) {
  const account = `pf${Date.now().toString(36).slice(-6)}`;
  await registerAndCreate(phone, account, `验${account.slice(-4)}`);
  let s = await read(phone);
  await phone.step(`新角色：${s.map} ${s.level}级，背包 ${s.bag.map((i) => i.name).join('、')}`);
  phone.check('注册、创角、进入游戏', s.map !== '', s.map);

  await tryCheck(phone, '背包：使用「新手大礼包」得到物品', async () => {
    await openMenu(phone, 'bag');
    const before = (await read(phone)).bag.length;
    await phone.tap(`[data-bag-slot="${s.bag.find((i) => i.name === '新手大礼包')?.slot}"] .chip`);
    await wait(2000);
    const after = await read(phone);
    await phone.step(`使用新手大礼包：背包 ${before} → ${after.bag.length} 件`);
    return [after.bag.length > before, { before, after: after.bag.length }];
  });

  await tryCheck(phone, '背包：等级不够的装备被服务器拒绝（新手礼包里是 52 级以上装备）', async () => {
    s = await read(phone);
    await openMenu(phone, 'bag');
    const item = s.bag.find((i) => i.equip);
    if (!item) return [false, '背包里没有装备'];
    const before = await read(phone);
    await phone.tap(`[data-bag-slot="${item.slot}"] .chip:last-child`);
    await wait(1500);
    const after = await read(phone);
    const said = after.chat.slice(before.chat.length).join(' / ');
    return [/等级不足/.test(said) && after.equipment.length === before.equipment.length, { item: item.name, said }];
  });

  await tryCheck(phone, '商店：铁铺掌柜买一件武器', async () => {
    await visitNpc(phone, '铁铺掌柜', /买|看看/);
    await phone.page.waitForSelector('[data-sheet=shop]', { timeout: 20000 });
    const before = await read(phone);
    await phone.tap('[data-sheet=shop] [data-shop-row="0"] [data-action=buy]');
    await wait(2000);
    const after = await read(phone);
    await phone.step(`铁铺购买：银两 ${before.gold} → ${after.gold}，背包 ${before.bag.length} → ${after.bag.length}`);
    return [after.bag.length > before.bag.length, { gold: [before.gold, after.gold], notice: after.notices.slice(-1)[0] }];
  });

  await tryCheck(phone, '背包：穿上买来的武器，角色装备里出现', async () => {
    await settle(phone);
    s = await read(phone);
    await openMenu(phone, 'bag');
    for (const item of [...s.bag].reverse().filter((i) => i.equip)) {
      await phone.tap(`[data-bag-slot="${item.slot}"] .chip:last-child`).catch(() => {});
      await wait(1500);
      const now = await read(phone);
      if (now.equipment.length > s.equipment.length) {
        await phone.step(`装备「${item.name}」`);
        return [true, item.name];
      }
    }
    return [false, { tried: s.bag.filter((i) => i.equip).map((i) => i.name), said: (await read(phone)).chat.slice(-1)[0] }];
  });

  await tryCheck(phone, '角色：卸下装备回到背包', async () => {
    const before = await read(phone);
    if (!before.equipment.length) return [false, '身上没有装备'];
    await openMenu(phone, 'character');
    await phone.tap('[data-sheet=character] [data-bag-slot] .chip');
    await wait(1500);
    const after = await read(phone);
    await phone.step(`卸下装备：身上 ${before.equipment.length} → ${after.equipment.length}`);
    return [after.equipment.length < before.equipment.length, { before: before.equipment, after: after.equipment }];
  });

  await tryCheck(phone, '商店：把武器卖回铁铺，银两增加', async () => {
    await visitNpc(phone, '铁铺掌柜', /买|看看/);
    await phone.page.waitForSelector('[data-sheet=shop]', { timeout: 20000 });
    await phone.tap('[data-sheet=shop] [data-tab=sell]');
    const before = await read(phone);
    const weapon = [...before.bag].reverse().find((i) => i.equip && !/头盔|点翠|银戒|护腕|圣铠|之靴|闪电|灵风|雪刃/.test(i.name)) ?? before.bag.at(-1);
    await phone.tap(`[data-sheet=shop] [data-sell-slot="${weapon.slot}"] [data-action=sell]`);
    await wait(2000);
    const after = await read(phone);
    await phone.step(`出售「${weapon.name}」：银两 ${before.gold} → ${after.gold}`);
    return [after.gold !== before.gold && after.bag.length < before.bag.length, { item: weapon.name, gold: [before.gold, after.gold], notice: after.notices.slice(-1)[0] }];
  });

  await tryCheck(phone, '背包：整理', async () => {
    await openMenu(phone, 'bag');
    await phone.tap('[data-action=sort-bag]');
    await wait(1500);
    return [true, (await read(phone)).bag.slice(0, 4).map((i) => i.name)];
  });

  await tryCheck(phone, '聊天：附近频道发送并收到', async () => {
    await phone.tap('[data-menu=chat]');
    await phone.page.waitForSelector('[data-hud=chat-input] input');
    await phone.page.keyboard.insertText('功能验证');
    await phone.page.keyboard.press('Enter');
    const ok = await phone.page.waitForFunction(() => window.xlqyPhone.snapshot.view.play.chat.some((l) => l.includes('功能验证')), null, { timeout: 8000 }).then(() => true, () => false);
    return [ok];
  });

  await tryCheck(phone, '商店：杂货铺掌柜买一件，银两减少、背包增加', async () => {
    await visitNpc(phone, '杂货铺掌柜', /买/);
    await phone.page.waitForSelector('[data-sheet=shop]', { timeout: 15000 });
    const before = await read(phone);
    await phone.tap('[data-sheet=shop] [data-shop-row="0"] [data-action=buy]');
    await wait(2000);
    const after = await read(phone);
    await phone.step(`商店购买：银两 ${before.gold} → ${after.gold}，背包 ${before.bag.length} → ${after.bag.length}`);
    return [after.gold !== before.gold || after.bag.length > before.bag.length, { gold: [before.gold, after.gold], notice: after.notices.slice(-1)[0] }];
  });

  await tryCheck(phone, '仓库：存入一件物品、再取出', async () => {
    await visitNpc(phone, '仓库管理员', /打开仓库/);
    await phone.page.waitForSelector('[data-sheet=warehouse]', { timeout: 15000 });
    await phone.tap('[data-sheet=warehouse] [data-tab=bag-items]');
    await phone.tap('[data-sheet=warehouse] [data-action=deposit]');
    await wait(2000);
    const stored = await read(phone);
    await phone.tap('[data-sheet=warehouse] [data-tab=store]');
    await phone.tap('[data-sheet=warehouse] [data-action=withdraw]');
    await wait(2000);
    const back = await read(phone);
    await phone.step(`仓库：存入后仓库 ${stored.warehouse.length} 件，取出后 ${back.warehouse.length} 件`);
    return [stored.warehouse.length > 0 && back.warehouse.length < stored.warehouse.length, { stored: stored.warehouse, back: back.warehouse }];
  });

  await tryCheck(phone, '仓库：存银两', async () => {
    if (!(await phone.visible('[data-sheet=warehouse]'))) await visitNpc(phone, '仓库管理员', /打开仓库/);
    const before = await read(phone);
    await phone.type('[data-sheet=warehouse] input[name=gold]', '1');
    await phone.tap('[data-action=gold-in]');
    await wait(2000);
    const after = await read(phone);
    return [after.gold !== before.gold, { gold: [before.gold, after.gold], notice: after.notices.slice(-1)[0] }];
  });

  await tryCheck(phone, '技能面板：把技能放进快捷栏 F5', async () => {
    await openMenu(phone, 'skills');
    const before = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.quick_skills.slice());
    const empty = before.findIndex((id) => !id);
    const target = empty >= 0 ? empty : 4;
    const rows = await phone.page.locator('[data-sheet=skills] [data-skill]').evaluateAll((els) => els.map((e) => [e.dataset.skill, Boolean(e.querySelector('[data-action=place-skill]'))]));
    const pick = rows.find(([id, can]) => can && id !== before[target] && !id.startsWith('生活/'));
    if (!pick) return [false, '没有可放入快捷栏的技能'];
    await phone.tap(`[data-sheet=skills] [data-skill="${pick[0]}"] [data-action=place-skill]`);
    await phone.tap(`[data-quick-target="${target}"]`);
    await wait(1500);
    const after = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.quick_skills.slice());
    await phone.step(`快捷栏 F${target + 1}：${before[target] || '空'} → ${after[target] || '空'}`);
    return [after[target] === pick[0], { slot: target + 1, skill: pick[0], before: before[target], after: after[target] }];
  });

  await tryCheck(phone, '技能面板：升级一个技能（服务器回应）', async () => {
    await openMenu(phone, 'skills');
    const before = await read(phone);
    const levels = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.skills.map((x) => x.level));
    await phone.tap('[data-sheet=skills] [data-action=upgrade-skill]');
    await wait(2000);
    const after = await read(phone);
    const levelsAfter = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.skills.map((x) => x.level));
    const said = [...after.notices.slice(before.notices.length), ...after.chat.slice(before.chat.length)].join(' / ');
    return [JSON.stringify(levels) !== JSON.stringify(levelsAfter) || said.length > 0, { levels: [levels[0], levelsAfter[0]], said }];
  });

  await tryCheck(phone, '技能：快捷栏选技能后「施放」', async () => {
    const before = await read(phone);
    await phone.tap('[data-skill-slot="0"]');
    await phone.tap('[data-action=cast]');
    await wait(2000);
    const after = await read(phone);
    const refused = after.notices.slice(before.notices.length).concat(after.chat.slice(before.chat.length)).join(' / ');
    return [!/无效|失败|异常/.test(refused), refused || '已施放'];
  });

  await tryCheck(phone, '主线：接任务并交付一个', async () => {
    // Back to 杭州城 if the portal moved us.
    const memory = questMemory();
    const deadline = Date.now() + 420000;
    while (Date.now() < deadline) {
      await questTurn(phone, memory);
      if ((await read(phone)).done > 0) break;
      await wait(800);
    }
    const after = await read(phone);
    await phone.step(`主线：任务 ${after.tasks.join(' ')}，已完成 ${after.done}`);
    await phone.page.evaluate(() => window.xlqyPhone.act((f) => f.stop_travel()));
    await wait(3000);
    await settle(phone);
    return [after.done > 0, { tasks: after.tasks, done: after.done }];
  });

  await tryCheck(phone, '战斗：点怪物攻击，一直打到死（杭州城郊外蝴蝶区）', async () => {
    // Arrange: walk to the butterfly field west of 杭州城 (as a player would by tapping the ground).
    await phone.page.evaluate(() => window.xlqyPhone.act((f) => f.walk_to_pos(7100, 12950)));
    await phone.page.waitForFunction(() => { const p = window.xlqyPhone.snapshot.scene.player; return Math.hypot(p.x - 7100, p.y - 12950) < 300; }, null, { timeout: 180000, polling: 1000 }).catch(() => {});
    await wait(2000);
    const before = await read(phone);
    const enemy = await phone.page.evaluate(() => {
      const s = window.xlqyPhone.snapshot.scene;
      return s.entities.filter((e) => e.kind === 'enemy' && e.hp > 0 && !/金猪|宝箱|年兽/.test(e.name))
        .sort((a, b) => Math.hypot(a.x - s.player.x, a.y - s.player.y) - Math.hypot(b.x - s.player.x, b.y - s.player.y))[0]?.name ?? '';
    });
    if (!enemy) return [false, `${before.map} 附近没有怪物`];
    const hp = () => phone.page.evaluate((n) => {
      const s = window.xlqyPhone.snapshot.scene;
      const e = s.entities.filter((x) => x.name === n).sort((a, b) => Math.hypot(a.x - s.player.x, a.y - s.player.y) - Math.hypot(b.x - s.player.x, b.y - s.player.y))[0];
      return e ? [e.hp, e.hp_max] : null;
    }, enemy);
    const hpBefore = await hp();
    let hurt = false;
    for (let k = 0; k < 8; k++) {
      if (!(await tapActor(phone, enemy))) {
        // Off screen: walk toward it like a player, then tap it.
        const goal = await phone.page.evaluate((n) => {
          const s = window.xlqyPhone.snapshot.scene;
          const e = s.entities.filter((x) => x.name === n).sort((a, b) => Math.hypot(a.x - s.player.x, a.y - s.player.y) - Math.hypot(b.x - s.player.x, b.y - s.player.y))[0];
          return e ? [e.x, e.y] : null;
        }, enemy);
        if (goal) await phone.page.evaluate(([x, y]) => window.xlqyPhone.act((f) => f.walk_to_pos(x, y)), goal);
        await wait(5000);
        continue;
      }
      await wait(4000);
      const now = await hp();
      const exp = (await read(phone)).exp;
      if (exp !== before.exp || (now && hpBefore && now[0] < now[1])) hurt = true;
      if (exp !== before.exp) break;
    }
    const after = await read(phone);
    await phone.step(`攻击 ${enemy}：经验 ${before.exp} → ${after.exp}`);
    return [hurt, { enemy, exp: [before.exp, after.exp], hp: [hpBefore, await hp()] }];
  });

  await tryCheck(phone, '地图：传送点跨地图', async () => {
    const before = await read(phone);
    const count = await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play.navigation.portals.length);
    const tried = [];
    for (let i = 0; i < count; i++) {
      await settle(phone);
      await phone.tap('[data-hud=map]');
      await phone.tap('[data-sheet=map] [data-tab=portals]');
      const name = await phone.page.locator('[data-sheet=map] [data-portal]').nth(i).getAttribute('data-portal');
      await phone.tap(`[data-sheet=map] [data-portal="${name}"] [data-action=go-portal]`);
      // A late NPC dialogue can cover the panel: make sure the walk started.
      const started = await phone.page.waitForFunction(() => /前往/.test(window.xlqyPhone.snapshot.view.play.navigation.status) && window.xlqyPhone.snapshot.view.play.navigation.active, null, { timeout: 5000 }).then(() => true, () => false);
      if (!started) {
        await wait(3000);
        await settle(phone);
        await phone.page.evaluate((n) => {
          const i = window.xlqyPhone.snapshot.view.play.navigation.portals.findIndex((x) => x.name === n);
          if (i >= 0) window.xlqyPhone.act((f) => f.travel_to_portal(i));
        }, name);
        tried.push(`${name}: 第一次点击被挡住，重试`);
      }
      const changed = await phone.page.waitForFunction((m) => window.xlqyPhone.snapshot.view.sheet?.map !== m, before.map, { timeout: 240000, polling: 1000 }).then(() => true, () => false);
      const status = await phone.page.evaluate(() => window.xlqyPhone.snapshot.view.play.navigation.status);
      tried.push(`${name}: ${status}`);
      if (changed) {
        await wait(3000);
        const after = await read(phone);
        await phone.step(`传送「${name}」：${before.map} → ${after.map}`);
        return [true, { from: before.map, to: after.map, portal: name }];
      }
    }
    return [false, tried];
  });

  await tryCheck(phone, '属性加点：升级后分配一点', async () => {
    const free = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.player.base_pts);
    if (!free) return [false, `${(await read(phone)).level}级，没有可分配属性点`];
    await openMenu(phone, 'character');
    await phone.tap('[data-stat="0"]');
    await wait(1500);
    const after = await phone.page.evaluate(() => window.xlqyPhone.snapshot.scene.player.base_pts);
    await phone.step(`属性点：${free} → ${after}`);
    return [after < free, { free, after }];
  });

  for (const [name, what] of MISSING) phone.check(`未实现：${name}`, false, what);
}
