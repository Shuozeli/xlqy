const event = (logicalMs, command, label) => ({ logicalMs, command, label });
const consoleEvent = (logicalMs, command, label) => ({ logicalMs, command, label, driver: 'console' });
const pointerEvent = (logicalMs, gesture, data, label) => ({
  logicalMs, driver: 'pointer', gesture, ...data, label,
});
const reloadEvent = (logicalMs, label) => ({ logicalMs, driver: 'reload', label });
const keyEvent = (logicalMs, key, label) => ({ logicalMs, driver: 'key', key, label });

const HUD_ACTION_MATRIX = [
  ['status', 582, 549, '状态[A]', 'window', 'Character'],
  ['inventory', 608, 549, '装备[E]', 'window', 'Inventory'],
  ['task', 634, 549, '任务[T]', 'window', 'Task'],
  ['guild', 660, 549, '帮派[P]', 'window', 'Guild'],
  ['battle', 686, 549, 'PK模式', 'popup', 'Battle'],
  ['mount', 712, 549, '坐骑[Q]', 'mount', null],
  ['action', 738, 549, '动作[Z]', 'popup', 'Action'],
  ['skill', 582, 576, '技能[S]', 'window', 'Skill'],
  ['crafting', 608, 576, '生活[L]', 'window', 'LifeSkill'],
  ['team', 634, 576, '组队[D]', 'window', 'Team'],
  ['friend', 660, 576, '好友[F]', 'window', 'Friend'],
  ['trade', 686, 576, '交易[R]', 'window', 'Trade'],
  ['interact', 712, 576, '交互[W]', 'window', 'Nearby'],
  ['pet', 764, 556, '人物[N]', 'window', 'NpcSearch'],
  ['help', 764, 573, '帮助[H]', 'popup', 'Help'],
  ['system', 788, 556, '设置[O]', 'window', 'System'],
  ['exit', 788, 573, '退出[ESC]', 'popup', 'Exit'],
  ['shop', 738, 576, '藏珍阁[G]', 'cash-shop', null],
].map(([id, x, y, hint, outcome, value], index) => ({
  id, x, y, hint, outcome, value, base: 100 + index * 300,
}));

const hudActionMatrixEvents = HUD_ACTION_MATRIX.flatMap((entry) => {
  const events = [
    pointerEvent(entry.base, 'move', { x: entry.x, y: entry.y }, `悬停 ${entry.hint}`),
    pointerEvent(entry.base + 40, 'down', { x: entry.x, y: entry.y }, `按下 ${entry.hint}`),
    pointerEvent(entry.base + 60, 'up', { x: entry.x, y: entry.y }, `执行 ${entry.hint}`),
  ];
  if (entry.outcome === 'window') {
    events.push(event(entry.base + 180, `close:${entry.value}`, `关闭 ${entry.value}`));
  } else if (entry.outcome === 'popup') {
    events.push(pointerEvent(entry.base + 180, 'click', { x: entry.x, y: entry.y }, `关闭 ${entry.value}`));
  }
  return events;
});

export const HUD_CASES = [
  {
    id: 'cursor-world', title: 'Cursor · 世界目标与窗口捕获', windowId: null,
    previewActor: { template: 'npc-template/npc-list/花蝴蝶', name: '花蝴蝶' },
    prefixes: ['cursor.'],
    requiredIds: ['cursor.source'],
    durationMs: 1_000,
    // A new character now starts in 杭州城 with no monster in view, so the
    // case spawns its own 花蝴蝶 through the debug actor preview and hovers it
    // by its typed screen position instead of a fixed pixel.
    events: [
      pointerEvent(0, 'move', { x: 400, y: 450 }, '空地使用原版移动 cursor'),
      pointerEvent(200, 'move', { entity: '花蝴蝶' }, '悬停花蝴蝶切换原版攻击 cursor'),
      event(500, 'open:Inventory', '打开右侧背包'),
      pointerEvent(600, 'move', { x: 650, y: 120 }, '窗口捕获后恢复原版移动 cursor'),
      event(800, 'close:Inventory', '关闭右侧背包'),
      pointerEvent(900, 'move', { entity: '花蝴蝶' }, '再次悬停花蝴蝶'),
    ],
    assert({ at }) {
      const cursorAt = (ms) => at(ms)?.nodes.find((node) => node.id === 'cursor.source');
      const pathAt = (ms) => cursorAt(ms)?.components?.image_path ?? '';
      const attackPaths = [200, 300, 400, 900, 1_000].map(pathAt);
      return {
        emptyWorldUsesOriginalMoveCursor: pathAt(0).includes('/assets/ui/cursors/move_f'),
        enemyHoverUsesOriginalAttackCursor: pathAt(200).includes('/assets/ui/cursors/attack_f'),
        sourceAnimationAdvancesAcrossTwentyMillisecondTicks: new Set(attackPaths).size >= 2
          && attackPaths.every((path) => path.includes('/assets/ui/cursors/attack_f')),
        uiCaptureOverridesWorldTarget: pathAt(600).includes('/assets/ui/cursors/move_f'),
        closingWindowRestoresAttackCursor: pathAt(900).includes('/assets/ui/cursors/attack_f'),
        exactSourceCursorSize: [0, 200, 600, 900].every((ms) => {
          const rect = cursorAt(ms)?.rect;
          return rect?.width === 3_200 && rect?.height === 3_200;
        }),
        // fc6bb93f3: cursor frames stream from the packed on-demand assets,
        // so the first tick may still be loading; every later frame must load.
        allCursorFramesLoaded: [200, 600, 900, 1_000]
          .every((ms) => cursorAt(ms)?.components?.image_asset_state === 'Loaded'),
      };
    },
  },
  {
    id: 'cursor-services', title: 'Cursor · 鉴定与修理服务', windowId: null,
    prefixes: ['cursor.', 'window.Shop', 'shop.'],
    requiredIds: ['cursor.source', 'window.Shop', 'shop.identify', 'shop.repair'],
    durationMs: 1_300,
    // aadcca459: the 藏珍阁 is KmItemShop, which has no 鉴定/修理 buttons, so
    // the services world stands the character beside 铁铺掌柜 and opens the
    // NPC KmShop through its source dialogue.
    events: [
      consoleEvent(0, 'talknow entity/npc-spawn/华东/杭州城/001', '与铁铺掌柜对话'),
      event(100, 'dialoguecontinue', '继续对话'),
      event(200, 'dialoguecontinue', '继续对话'),
      event(300, 'dialoguecontinue', '继续对话'),
      event(400, 'dialoguecontinue', '继续对话'),
      event(500, 'dialoguecontinue', '确认并打开武器商店'),
      pointerEvent(700, 'click', { target: 'shop.identify' }, '选择鉴定服务'),
      pointerEvent(800, 'move', { x: 650, y: 250 }, '鉴定 cursor 跟随到背包'),
      pointerEvent(900, 'click', { target: 'shop.repair' }, '选择修理服务'),
      pointerEvent(1_000, 'move', { x: 650, y: 250 }, '修理 cursor 跟随到背包'),
      pointerEvent(1_100, 'click', { target: 'shop.mode.buy-sell' }, '恢复买卖模式'),
      pointerEvent(1_200, 'move', { x: 650, y: 250 }, '服务结束恢复移动 cursor'),
    ],
    assert({ at }) {
      const cursorAt = (ms) => at(ms)?.nodes.find((node) => node.id === 'cursor.source');
      const pathAt = (ms) => cursorAt(ms)?.components?.image_path ?? '';
      return {
        identifySelectsOriginalCheckUpCursor: pathAt(800).includes('/assets/ui/cursors/check-up_f'),
        repairSelectsOriginalRepairCursor: pathAt(1_000).includes('/assets/ui/cursors/repair_f'),
        serviceCursorOverridesInventoryWindow: pathAt(800).includes('/check-up_f')
          && pathAt(1_000).includes('/repair_f'),
        buySellModeRestoresMoveCursor: pathAt(1_200).includes('/assets/ui/cursors/move_f'),
        serviceCursorFramesLoaded: [800, 940, 1_200]
          .every((ms) => cursorAt(ms)?.components?.image_asset_state === 'Loaded'),
      };
    },
  },
  {
    id: 'cursor-carried-item', title: 'Cursor · 仓库物品拿起与放回', windowId: 'Storage',
    prefixes: ['cursor.', 'window.Storage', 'storage.'],
    requiredIds: ['cursor.source', 'cursor.carried-item', 'window.Storage', 'storage.slot.12'],
    durationMs: 800,
    events: [
      pointerEvent(0, 'move', { x: 400, y: 450 }, '初始原版移动 cursor'),
      pointerEvent(200, 'click', { x: 172, y: 112 }, '拿起仓库第 12 格馒头'),
      pointerEvent(400, 'move', { x: 400, y: 300 }, '馒头跟随 cursor'),
      event(600, 'cancel', '取消拿起并放回来源格'),
      pointerEvent(700, 'move', { x: 400, y: 450 }, '恢复原版移动 cursor'),
    ],
    assert({ at }) {
      const nodeAt = (ms, id) => at(ms)?.nodes.find((node) => node.id === id);
      const initial = nodeAt(0, 'cursor.source');
      const carried = nodeAt(400, 'cursor.carried-item');
      const restored = nodeAt(700, 'cursor.source');
      return {
        initialCursorUsesOriginalMoveAsset: initial?.components?.image_path?.includes('/move_f'),
        occupiedStorageSlotCreatesCarriedCursor: Boolean(carried),
        carriedCursorUsesMantouItemIcon: at(400)?.ui?.carried?.name === '馒头'
          && carried?.components?.image_path?.includes('/asset/item-visual/'),
        carriedCursorImageLoaded: carried?.components?.image_asset_state === 'Loaded',
        sourceCursorSuppressedWhileCarrying: !nodeAt(400, 'cursor.source'),
        cancelRestoresOriginalMoveCursor: restored?.components?.image_path?.includes('/move_f'),
      };
    },
  },
  {
    id: 'window-docks', title: '窗口分组 · 同侧替换与左右共存', windowId: null,
    prefixes: ['window.Character', 'window.Inventory', 'window.Skill', 'window.Task',
      'window.Guild', 'window.Assistant', 'window.Friend'],
    requiredIds: ['window.Character', 'window.Inventory', 'window.Skill', 'window.Task',
      'window.Guild', 'window.Assistant', 'window.Friend'],
    durationMs: 700,
    events: [
      event(0, 'open:Character', '打开左侧属性'),
      event(100, 'open:Inventory', '打开右侧背包，属性保持'),
      event(200, 'open:Skill', '打开右侧技能，替换背包'),
      event(300, 'open:Task', '打开左侧任务，替换属性'),
      event(400, 'open:Guild', '打开中央帮派'),
      event(500, 'open:Assistant', '打开中央助手，替换帮派'),
      event(600, 'open:Friend', '打开独立好友浮层'),
    ],
    assert({ at, windowState }) {
      const open = (time, id) => windowState(at(time), id)?.open === true;
      const closed = (time, id) => windowState(at(time), id)?.open === false;
      const skillRoot = at(200)?.nodes.find((node) => node.id === 'window.Skill')?.rect;
      const taskRoot = at(300)?.nodes.find((node) => node.id === 'window.Task')?.rect;
      return {
        leftAndRightCoexist: open(100, 'Character') && open(100, 'Inventory'),
        rightDockReplacement: open(200, 'Character') && open(200, 'Skill')
          && closed(200, 'Inventory'),
        leftDockReplacement: open(300, 'Task') && open(300, 'Skill')
          && closed(300, 'Character'),
        centerWindowDoesNotCloseDocks: open(400, 'Guild') && open(400, 'Task')
          && open(400, 'Skill'),
        // b76947121: Assistant.dfm is a separate fsStayOnTop tool window with
        // no dock origin, so it opens beside the centre 帮派 window.
        centerToolWindowCoexists: open(500, 'Assistant') && open(500, 'Guild')
          && open(500, 'Task') && open(500, 'Skill'),
        independentOverlayCoexists: open(600, 'Friend') && open(600, 'Assistant')
          && open(600, 'Task') && open(600, 'Skill'),
        originalDockOrigins: taskRoot?.x === 0 && taskRoot?.y === 1_800
          && skillRoot?.x === 49_000 && skillRoot?.y === 1_800,
      };
    },
  },
  {
    id: 'world-hud', title: '主场景上下 HUD', windowId: null, prefixes: ['hud'],
    requiredIds: ['hud', 'hud.top', 'hud.quick-items', 'hud.quick-skills', 'hud.current-skill',
      'hud.experience', 'hud.experience.label', 'hud.chat', 'hud.chat.channel.world',
      'hud.chat.channel.private', 'hud.chat.target', 'hud.chat.input', 'hud.chat.enter',
      'hud.chat.color', 'hud.chat.clear', 'hud.assistant-toggle',
      'hud.action.status', 'hud.action.inventory', 'hud.action.skill', 'hud.action.guild'],
    durationMs: 1_000,
    events: [
      event(200, 'channel:Guild', '切到帮派频道'),
      event(400, 'channel:Near', '恢复附近频道'),
    ],
    assert({ at }) {
      const nodes = at(0)?.nodes ?? [];
      const bottom = nodes.find((node) => node.id === 'hud')?.rect;
      const top = nodes.find((node) => node.id === 'hud.top')?.rect;
      const actions = nodes.filter((node) => node.id.startsWith('hud.action.'));
      const chat = nodes.find((node) => node.id === 'hud.chat')?.rect;
      const input = nodes.find((node) => node.id === 'hud.chat.input')?.rect;
      const itemSlots = nodes.filter((node) => /^hud\.quick-item\.\d+$/.test(node.id));
      const skillSlots = nodes.filter((node) => /^hud\.quick-skill\.\d+$/.test(node.id));
      const sourceControls = ['channel-menu', 'enter', 'color', 'clear']
        .map((id) => nodes.find((node) => node.id === `hud.chat.${id}`));
      return {
        sourceBottomGeometry: bottom?.x === 0 && bottom?.y === 53_500
          && bottom?.width === 80_000 && bottom?.height === 6_500,
        sourceTopGeometry: top?.x === 0 && top?.y === 0
          && top?.width === 80_000 && top?.height === 1_800,
        sourceChatGeometry: chat?.x === 0 && chat?.y === 53_500
          && input?.x === 18_300 && input?.y === 57_800
          && input?.width === 32_000 && input?.height === 1_500,
        allSourceActionButtonsPresent: actions.length === 18,
        // fc6bb93f3: HUD art streams from the packed on-demand assets; the
        // icons must be loaded by the end of the case, not on the first tick.
        allSourceActionIconsLoaded: actions.length > 0 && actions.every((action) =>
          at(1_000)?.nodes.find((node) => node.id === action.id)
            ?.components?.image_asset_state === 'Loaded'),
        completeQuickBars: itemSlots.length === 5 && skillSlots.length === 10,
        sourceChatControlsLoaded: sourceControls.every((control) => control && at(1_000)?.nodes
          .find((node) => node.id === control.id)?.components?.image_asset_state === 'Loaded'),
        // b76947121: KmUiLabel atCenter in the 55 px box at (749, 49), so the
        // pen sits at 749 + (55 - strlen * 6) / 2 for the current label text.
        sourceExperienceGeometry: (() => {
          const label = nodes.find((node) => node.id === 'hud.experience.label');
          const width = (label?.components?.text_value ?? '').length * 6;
          return width > 0 && label?.rect?.x === (749 + Math.trunc((55 - width) / 2)) * 100
            && label?.rect?.width === width * 100;
        })(),
        channelChangedByTypedEvent: at(200)?.ui.chat_channel === '帮派',
        channelRestoredByTypedEvent: at(400)?.ui.chat_channel === '附近',
        structuredHudContractGreen: (at(1_000)?.render.ui_contract_diffs?.hud?.diffs?.length ?? -1) === 0,
      };
    },
  },
  {
    id: 'base-hud-minimap-controls', title: '常驻 HUD · 原版小地图三个控制', windowId: null,
    prefixes: ['hud', 'window.NpcSearch', 'npc-search.', 'modal'],
    requiredIds: [
      'hud.top.minimap.resize', 'hud.top.minimap.world-map', 'hud.top.minimap.npc-search',
      'hud.minimap', 'hud.world-map', 'hud.world-map.position', 'modal', 'modal.input',
    ],
    durationMs: 1_800,
    events: [
      pointerEvent(100, 'move', { x: 762, y: 9 }, '悬停放大/缩小'),
      pointerEvent(200, 'down', { x: 762, y: 9 }, '按下放大/缩小'),
      pointerEvent(220, 'up', { x: 762, y: 9 }, '切到 320×240 局部地图'),
      pointerEvent(400, 'click', { x: 762, y: 9 }, '切到 320×240 全景地图'),
      pointerEvent(600, 'click', { x: 762, y: 9 }, '循环回 160×120 地图'),
      pointerEvent(800, 'click', { x: 777, y: 9 }, '打开原版 800×600 世界地图'),
      pointerEvent(1_200, 'click', { x: 400, y: 300 }, '原版任意点击关闭世界地图'),
      pointerEvent(1_400, 'click', { x: 792, y: 9 }, '打开 NPC 坐标查询'),
      event(1_600, 'modalcancel', '关闭 NPC 查询'),
    ],
    assert({ at, windowState }) {
      const iconLoaded = (id) => at(100)?.nodes.find((node) => node.id === id)?.components?.image_asset_state === 'Loaded';
      const minimapAt = (ms) => at(ms)?.nodes.find((node) => node.id === 'hud.minimap');
      return {
        allThreeSourceControlsLoaded: iconLoaded('hud.top.minimap.resize')
          && iconLoaded('hud.top.minimap.world-map') && iconLoaded('hud.top.minimap.npc-search'),
        pressedResizeUsesSecondFrame: at(200)?.nodes.find((node) => node.id === 'hud.top.minimap.resize')?.components?.image_path?.endsWith('resize_f001.png'),
        resizeCyclesThreeSourceStates: at(220)?.ui.minimap_state === 1
          && minimapAt(220)?.rect?.x === 48_000 && minimapAt(220)?.rect?.width === 32_000
          && at(400)?.ui.minimap_state === 2 && minimapAt(400)?.rect?.width === 32_000
          && at(600)?.ui.minimap_state === 0 && minimapAt(600)?.rect?.x === 64_000
          && minimapAt(600)?.rect?.width === 16_000,
        minimapUsesSourceTopEdge: minimapAt(600)?.rect?.y === 1_700,
        worldMapUsesRecoveredFullscreenBitmap: at(1_000)?.nodes.find((node) => node.id === 'hud.world-map')?.components?.image_asset_state === 'Loaded'
          && at(1_000)?.nodes.find((node) => node.id === 'hud.world-map')?.rect?.width === 80_000
          && at(1_000)?.nodes.find((node) => node.id === 'hud.world-map.position')?.components?.image_asset_state === 'Loaded',
        worldMapClickCloses: at(1_200)?.ui.hud_popup == null,
        // b76947121: SmallMap.cpp's 查找 button opens the KmInputBox whose
        // OnInput0Ok locates a cell or NPC; 人物[N] keeps the NpcSearch window.
        npcSearchControlOpensTypedInput: at(1_400)?.ui.modal?.startsWith('Input:请输入NPC名称或坐标')
          && at(1_600)?.ui.modal == null,
      };
    },
  },
  {
    id: 'base-hud-action-matrix', title: '常驻 HUD · 18 个原版按钮逐项 hover/按下/动作', windowId: null,
    prefixes: ['hud.action.', 'window.', 'dialogue.table'],
    requiredIds: HUD_ACTION_MATRIX.map((entry) => `hud.action.${entry.id}`),
    durationMs: 5_600,
    events: hudActionMatrixEvents,
    assert({ at, initial, windowState }) {
      const node = (entry, offset) => at(entry.base + offset)?.nodes
        .find((candidate) => candidate.id === `hud.action.${entry.id}`);
      const outcomeReached = (entry) => {
        const clicked = at(entry.base + 60);
        if (entry.outcome === 'window') {
          return windowState(clicked, entry.value)?.open === true;
        }
        if (entry.outcome === 'popup') {
          return clicked?.ui.hud_popup === entry.value;
        }
        if (entry.outcome === 'mount') return true;
        // f88fd144d: the 藏珍阁 menu lost its 钥匙 row, leaving eight.
        return at(entry.base + 200)?.nodes
          .filter((candidate) => /^dialogue\.table\.row\.\d+$/.test(candidate.id)).length === 8;
      };
      return {
        exactOriginalSourceMatrix: HUD_ACTION_MATRIX.length === 18
          && new Set(HUD_ACTION_MATRIX.map((entry) => entry.id)).size === 18,
        everyIconLoaded: HUD_ACTION_MATRIX.every((entry) =>
          node(entry, 0)?.components?.image_asset_state === 'Loaded'),
        everyHoverObserved: HUD_ACTION_MATRIX.every((entry) =>
          node(entry, 0)?.components?.interaction_state === 'Hovered'),
        everyPressObserved: HUD_ACTION_MATRIX.every((entry) =>
          node(entry, 40)?.components?.interaction_state === 'Pressed'),
        everyPressUsesSecondSourceFrame: HUD_ACTION_MATRIX.every((entry) =>
          node(entry, 40)?.components?.image_path?.endsWith('_f001.png')),
        everyWindowPopupAndShopReachedItsResult: HUD_ACTION_MATRIX.every(outcomeReached),
        mountWithoutEquipmentRemainsUnmounted: at(HUD_ACTION_MATRIX[5].base + 240)?.ui.mounted === false
          && initial?.ui.mounted === false,
        allTemporaryWindowsAndPopupsClosedBeforeNextItem: HUD_ACTION_MATRIX
          .filter((entry) => ['window', 'popup'].includes(entry.outcome))
          .every((entry) => {
            const closed = at(entry.base + 180);
            return entry.outcome === 'window'
              ? windowState(closed, entry.value)?.open === false
              : closed?.ui.hud_popup == null;
          }),
      };
    },
  },
  {
    id: 'base-hud-quick-bars', title: '常驻 HUD · 快捷物品/技能负路径与重连恢复', windowId: null,
    prefixes: ['hud.quick-item.', 'hud.quick-skill.', 'hud.current-skill'],
    requiredIds: [
      'hud.quick-item.0', 'hud.quick-item.1', 'hud.quick-item.0.icon',
      'hud.quick-skill.0', 'hud.quick-skill.2', 'hud.quick-skill.0.icon',
      'hud.current-skill',
    ],
    clockResetAtMs: [1_200],
    durationMs: 1_600,
    // b76947121 (Status.cpp ItemMouseDown/SkillMouseDown): the left button
    // picks a slot up, the right button uses an item or selects a skill, and
    // F1 casts quick skill 1.
    events: [
      pointerEvent(200, 'click', { x: 20, y: 558, button: 'right' }, '右键使用快捷物品 1：馒头'),
      pointerEvent(600, 'click', { x: 56, y: 558, button: 'right' }, '右键空快捷物品 2，应 fail closed'),
      keyEvent(900, 'F1', '按 F1 使用已绑定快捷技能'),
      pointerEvent(1_100, 'click', { x: 289, y: 558, button: 'right' }, '右键空快捷技能 F3，应 fail closed'),
      reloadEvent(1_200, '真实断线并重载同一生产会话'),
    ],
    assert({ at }) {
      const item = (ms, index) => at(ms)?.nodes
        .find((node) => node.id === `hud.quick-item.${index}`)?.paint
        ?.find((paint) => paint.kind === 'item_slot');
      const skill = (ms, index) => at(ms)?.nodes
        .find((node) => node.id === `hud.quick-skill.${index}`);
      return {
        sourceFixtureHasOccupiedAndEmptyQuickSlots: item(100, 0)?.item_id === '馒头'
          && item(100, 0)?.quantity === 3 && item(100, 1)?.item_id == null
          && skill(100, 0)?.paint?.some((paint) => paint.kind === 'image')
          && (skill(100, 2)?.paint?.length ?? -1) === 0,
        validQuickItemReachedAuthoritativeInventory: item(1_400, 0)?.quantity === 2,
        emptyQuickItemFailedClosedWithoutAdditionalMutation: item(1_400, 0)?.quantity === 2
          && item(1_400, 1)?.item_id == null,
        validAndEmptyQuickSkillsRemainDistinct: skill(1_000, 0)?.paint
          ?.some((paint) => paint.kind === 'image')
          && (skill(1_160, 2)?.paint?.length ?? -1) === 0,
        reconnectRecoveredDurableQuickBars: item(1_400, 0)?.item_id === '馒头'
          && item(1_400, 0)?.quantity === 2 && item(1_400, 1)?.item_id == null
          && skill(1_400, 0)?.components?.image_asset_state == null
          && at(1_400)?.nodes.find((node) => node.id === 'hud.quick-skill.0.icon')
            ?.components?.image_asset_state === 'Loaded'
          && (skill(1_400, 2)?.paint?.length ?? -1) === 0,
      };
    },
  },
  {
    id: 'hud-cast-preparation', title: '原版施法准备条', windowId: null,
    prefixes: ['hud.cast'],
    requiredIds: ['hud.cast', 'hud.cast.name'],
    durationMs: 1_000,
    events: [consoleEvent(0, 'preparecast 800 道家/符术/001', '注入 typed 调试施法准备态')],
    assert({ at }) {
      const frame = at(0)?.nodes.find((node) => node.id === 'hud.cast');
      const loadedFrame = at(100)?.nodes.find((node) => node.id === 'hud.cast');
      const middle = at(400)?.nodes.find((node) => node.id === 'hud.cast.progress');
      return {
        sourceCastFrameGeometry: frame?.rect?.x === 32_500 && frame?.rect?.y === 51_500
          && frame?.rect?.width === 14_900 && frame?.rect?.height === 2_100,
        sourceCastAssetsLoaded: loadedFrame?.components?.image_asset_state === 'Loaded'
          && at(780)?.nodes.find((node) => node.id === 'hud.cast.progress.paint')?.components?.image_asset_state === 'Loaded',
        halfProgressAt400ms: Math.abs((middle?.rect?.width ?? 0) - 6_750) <= 50,
        // b76947121 (preparation_lifecycle::retire): the bar retires once its
        // duration elapses, so it is nearly full on the last tick and gone at 800.
        fullProgressBeforeRetireAt800ms: Math.abs((at(780)?.nodes
          .find((node) => node.id === 'hud.cast.progress')?.rect?.width ?? 0) - 13_163) <= 50
          && !at(800)?.nodes.some((node) => node.id === 'hud.cast')
          && !at(820)?.nodes.some((node) => node.id === 'hud.cast'),
      };
    },
  },
  {
    id: 'base-hud-popups', title: '常驻 HUD · PK/动作/帮助/退出原版交互', windowId: null,
    prefixes: ['hud', 'window.Character', 'character.', 'window.LifeSkill', 'life-skill.'],
    requiredIds: [
      'hud.action.battle', 'hud.pk-menu', 'hud.pk-menu.row.0', 'hud.pk-menu.row.2',
      'hud.action.action', 'hud.action-menu', 'hud.action-menu.row.0', 'hud.action-menu.row.9',
      'hud.action.help', 'hud.help', 'hud.help.row.0', 'hud.help.fullscreen',
      'hud.action.exit', 'hud.exit', 'hud.exit.system', 'hud.exit.trust', 'hud.exit.quit',
      'hud.exit.return', 'window.Character', 'window.LifeSkill',
    ],
    durationMs: 4_000,
    events: [
      pointerEvent(100, 'move', { x: 686, y: 549 }, '悬停 PK 图标'),
      pointerEvent(200, 'down', { x: 686, y: 549 }, '按下 PK 图标'),
      pointerEvent(220, 'up', { x: 686, y: 549 }, '松开并打开原版 PK 菜单'),
      pointerEvent(400, 'move', { x: 685, y: 513 }, '悬停切磋行'),
      pointerEvent(600, 'click', { x: 685, y: 513 }, '选择切磋模式'),
      pointerEvent(800, 'click', { x: 738, y: 549 }, '打开原版动作菜单'),
      pointerEvent(1_000, 'move', { x: 739, y: 393 }, '悬停抱拳'),
      pointerEvent(1_200, 'click', { x: 739, y: 393 }, '执行抱拳 appearance action 20'),
      pointerEvent(1_400, 'click', { x: 764, y: 573 }, '打开原版游戏帮助面板'),
      pointerEvent(1_600, 'click', { x: 210, y: 216 }, '进入 800×600 界面说明'),
      pointerEvent(1_800, 'click', { x: 400, y: 300 }, '全屏说明任意点击返回帮助面板'),
      pointerEvent(2_000, 'click', { x: 620, y: 177 }, '关闭帮助'),
      pointerEvent(2_200, 'click', { x: 788, y: 573 }, '打开原版退出面板'),
      pointerEvent(2_400, 'move', { x: 401, y: 324 }, '悬停返回游戏'),
      pointerEvent(2_600, 'click', { x: 401, y: 324 }, '返回游戏'),
      pointerEvent(2_800, 'click', { x: 713, y: 549 }, '切换坐骑'),
      pointerEvent(3_000, 'click', { x: 776, y: 540 }, '打开仙侣助手'),
      pointerEvent(3_200, 'click', { x: 776, y: 540 }, '关闭仙侣助手'),
      pointerEvent(3_400, 'click', { x: 582, y: 549 }, '打开属性面板'),
      pointerEvent(3_600, 'click', { x: 608, y: 576 }, '属性开着时打开生活，左面板替换'),
      event(3_800, 'close:LifeSkill', '关闭生活面板'),
    ],
    assert({ at, windowState }) {
      return {
        pkMenuUsesSourceGeometry: at(220)?.nodes.find((node) => node.id === 'hud.pk-menu')?.rect?.x === 66_500
          && at(220)?.nodes.find((node) => node.id === 'hud.pk-menu')?.rect?.y === 49_100,
        pkSelectionReachedAuthority: at(800)?.ui.pk_mode === 1,
        actionMenuUsesRecoveredRows: at(800)?.nodes.filter((node) => /^hud\.action-menu\.row\.\d+$/.test(node.id)).length === 10,
        actionSelectionClosedMenu: at(1_200)?.ui.hud_popup == null,
        helpStartsOnSourceAnnouncementPanel: at(1_400)?.ui.help_index === 3
          && at(1_400)?.nodes.some((node) => node.id === 'hud.help'),
        helpUsesNativeFullscreenBitmap: at(1_620)?.nodes.find((node) => node.id === 'hud.help.fullscreen')?.rect?.width === 80_000
          && at(1_620)?.nodes.find((node) => node.id === 'hud.help.fullscreen')?.components?.image_asset_state === 'Loaded',
        fullscreenClickReturnsToPanel: at(1_800)?.ui.help_index === 3,
        exitHasFourSourceChoices: at(2_200)?.nodes.filter((node) => /^hud\.exit\.(system|trust|quit|return)$/.test(node.id)).length === 4,
        exitUsesRecoveredOriginalPanel: at(2_400)?.nodes.find((node) => node.id === 'hud.exit')?.components?.image_asset_state === 'Loaded',
        returnClosesExitPanel: at(2_600)?.ui.hud_popup == null,
        characterOpenedByRealPointer: windowState(at(3_400), 'Character')?.open === true,
        lifeSkillReplacedCharacter: windowState(at(3_600), 'Character')?.open === false
          && windowState(at(3_600), 'LifeSkill')?.open === true,
      };
    },
  },
  {
    id: 'character', title: '人物与属性', windowId: 'Character', prefixes: ['window.Character', 'character.'],
    requiredIds: ['window.Character', 'character.portrait', 'character.confirm', 'character.cancel'],
    durationMs: 1_000,
    events: [
      event(200, 'alloc:力', '暂存力量 +1'),
      event(400, 'cancelalloc', '取消加点'),
      event(600, 'portrait:next', '下一张头像'),
      event(800, 'portrait:prev', '恢复头像'),
    ],
    assert({ at, initial }) {
      return {
        stagedLocally: at(200)?.render.window.character.pending[0] === 1,
        cancelRestored: at(400)?.render.window.character.pending.every((value) => value === 0),
        portraitAdvanced: at(600)?.render.window.character.portrait === (initial.render.window.character.portrait + 1) % 51,
        portraitRestored: at(800)?.render.window.character.portrait === initial.render.window.character.portrait,
      };
    },
  },
  {
    id: 'inventory', title: '装备与背包', windowId: 'Inventory', prefixes: ['window.Inventory', 'inventory.'],
    requiredIds: ['window.Inventory', 'inventory.previous', 'inventory.page', 'inventory.next', 'inventory.sort'],
    durationMs: 1_000,
    events: [
      event(200, 'bagpage:1', '第二页'),
      event(400, 'bagpage:0', '返回第一页'),
      event(600, 'sortbag', '整理背包'),
    ],
    assert({ at }) {
      return {
        productCapacity: at(0)?.render.window.inventory.bag_pages === 5
          && at(0)?.render.window.inventory.bag.length === 40,
        secondPage: at(200)?.render.window.inventory.bag_page === 1,
        firstPageRestored: at(400)?.render.window.inventory.bag_page === 0,
        itemIconsTyped: at(1_000)?.render.window.inventory.bag
          .filter((cell) => cell.item).every((cell) => cell.item.icon.length > 0),
      };
    },
  },
  {
    id: 'storage', title: '我的仓库 · 64 格与存取金钱', windowId: 'Storage',
    prefixes: ['window.Storage', 'storage.', 'window.Inventory', 'inventory.'],
    requiredIds: [
      'window.Storage', 'storage.panel', 'window.Storage.close',
      'storage.slot.0', 'storage.slot.63', 'storage.gold-panel',
      'storage.gold-icon', 'storage.gold', 'storage.deposit', 'storage.withdraw',
      'window.Inventory', 'inventory.bag.0',
    ],
    durationMs: 1_200,
    events: [
      pointerEvent(100, 'click', { x: 62, y: 371 }, '点击原版存钱按钮'),
      event(200, 'modalcancel', '取消存钱，不发送命令'),
      pointerEvent(300, 'click', { x: 246, y: 371 }, '点击原版取钱按钮'),
      event(400, 'modalinput:1', '提交取出一两金钱'),
      event(500, 'open:Inventory', '打开右侧背包，建立原版仓库与背包双窗交互'),
      pointerEvent(600, 'click', { x: 172, y: 112 }, '点击仓库第 12 格的馒头并放到鼠标'),
      pointerEvent(700, 'click', { x: 515, y: 197 }, '点击背包第 0 格完成 typed 跨容器移动'),
    ],
    assert({ at }) {
      const first = at(0);
      const root = first?.nodes.find((node) => node.id === 'window.Storage')?.rect;
      return {
        sourceWindowGeometry: root?.x === 0 && root?.y === 1_800
          && root?.width === 32_000 && root?.height === 40_000,
        completeEightByEightGrid: first?.render.window.storage?.slots?.length === 64
          && first?.nodes.filter((node) => /^storage\.slot\.\d+$/.test(node.id)).length === 64,
        sourceAssetsLoaded: ['storage.panel', 'storage.gold-panel', 'storage.gold-icon']
          .every((id) => at(100)?.nodes.find((node) => node.id === id)
            ?.components?.image_asset_state === 'Loaded'),
        // 7d1cd2160: Store.cpp prompts are 输入存钱数量： / 输入取钱数量：.
        depositOpenedTypedModal: at(100)?.ui.modal?.startsWith('StoreGoldInput:输入存钱数量'),
        cancelClosedWithoutSideEffect: at(200)?.ui.modal == null,
        withdrawOpenedTypedModal: at(300)?.ui.modal?.startsWith('StoreGoldInput:输入取钱数量'),
        submitClosedTypedModal: at(400)?.ui.modal == null,
        declarativeStorageStateLoaded: first?.render.window.storage?.player_gold === 10_000
          && first?.render.window.storage?.store_gold === 2_500
          && first?.render.window.storage?.slots?.[12]?.item?.name === '馒头'
          && first?.render.window.storage?.slots?.[63]?.item?.name === '金鳞刀',
        withdrawalReachedAuthoritativeProjection: at(500)?.render.window.storage?.player_gold === 10_001
          && at(500)?.render.window.storage?.store_gold === 2_499,
        itemPickedUpByRealPointer: at(600)?.ui.carried?.name === '馒头'
          && at(600)?.ui.carried?.source === 'Storage:12',
        crossContainerMoveReachedAuthoritativeProjection:
          at(800)?.render.window.storage?.slots?.[12]?.item == null
          && at(800)?.render.window.inventory?.bag?.[0]?.item?.name === '馒头'
          && at(800)?.ui.carried == null,
      };
    },
  },
  {
    id: 'combat-skills', title: '战斗技能', windowId: 'Skill', prefixes: ['window.Skill', 'skills.'],
    requiredIds: ['window.Skill', 'skills.panel', 'skills.tabs', 'skills.tab.0', 'skills.tab.1', 'skills.tab.2', 'skills.fight-points', 'skills.life-points'],
    durationMs: 1_000,
    events: [
      event(200, 'skillpage:1', '第二技能系'),
      event(400, 'skillpage:2', '第三技能系'),
      event(600, 'skillpage:0', '恢复第一技能系'),
    ],
    assert({ at, windowState }) {
      const first = at(0);
      const root = first?.nodes.find((node) => node.id === 'window.Skill')?.rect;
      const icons = first?.nodes.filter((node) => node.id.startsWith('skills.icon.')) ?? [];
      return {
        secondTab: windowState(at(200), 'Skill')?.tab === 1,
        thirdTab: windowState(at(400), 'Skill')?.tab === 2,
        firstTabRestored: windowState(at(600), 'Skill')?.tab === 0,
        typedSkillRows: (at(0)?.render.window.skill?.skills?.length ?? 0) > 0,
        sourceWindowGeometry: root?.x === 49_000 && root?.y === 1_800
          && root?.width === 30_900 && root?.height === 37_600,
        professionCatalogueFiltered: first?.render.window.skill?.skills?.length === 17,
        sourceSkillIconsLoaded: icons.length === 17
          && (at(1_000)?.nodes ?? []).filter((node) => node.id.startsWith('skills.icon.'))
            .every((node) => node.components?.image_asset_state === 'Loaded'),
      };
    },
  },
  {
    id: 'life-skills', title: '生活技能 · Combined', windowId: 'LifeSkill', prefixes: ['window.LifeSkill', 'life-skill.'],
    requiredIds: [
      'window.LifeSkill', 'life-skill.panel', 'life-skill.slot.0', 'life-skill.slot.31',
      'life-skill.operation.0', 'life-skill.execute',
      'life-skill.operation-list.scroll.up', 'life-skill.operation-list.scroll.thumb',
      'life-skill.operation-list.scroll.down', 'life-skill.recipe-list.scroll.thumb',
      'life-skill.requirement-list.scroll.thumb',
    ],
    durationMs: 1_000,
    events: [
      pointerEvent(100, 'wheel', { x: 30, y: 250, deltaY: 120 }, '列表悬停并用鼠标滚轮向下'),
      pointerEvent(200, 'click', { x: 73, y: 300 }, '点击滚动轨道向下翻页'),
      event(300, 'craftscroll:0:0', '隔离下一种输入并恢复列表顶部'),
      pointerEvent(400, 'drag', {
        from: { x: 73, y: 232 }, to: { x: 73, y: 337 }, steps: 12,
      }, '拖动操作列表滑块到底部'),
      pointerEvent(500, 'click', { x: 73, y: 220 }, '点击上箭头逐行回退'),
      pointerEvent(600, 'click', { x: 73, y: 349 }, '点击下箭头逐行前进'),
      event(700, 'craftop:4', '选择造武器'),
      event(800, 'craftrecipe:0', '选择第一项配方'),
      event(900, 'craftop:20', '切到销毁'),
    ],
    assert({ at }) {
      const first = at(0);
      const root = first?.nodes.find((node) => node.id === 'window.LifeSkill')?.rect;
      return {
        independentCombinedModel: at(0)?.render.window.life_skill?.operations?.length === 21
          && at(0)?.render.window.life_skill?.slots?.length === 32,
        operationSelectionIsTyped: at(700)?.render.window.life_skill?.selected_operation === 4
          && at(900)?.render.window.life_skill?.selected_operation === 20,
        mouseWheelChangesTypedScroll: at(100)?.render.window.life_skill?.scroll_starts?.[0] > 0,
        trackClickPagesTypedScroll: at(200)?.render.window.life_skill?.scroll_starts?.[0] === 10,
        thumbDragReachesLastSourcePage: at(300)?.render.window.life_skill?.scroll_starts?.[0] === 0
          && at(400)?.render.window.life_skill?.scroll_starts?.[0] === 10,
        arrowClicksMoveExactlyOneLine: at(500)?.render.window.life_skill?.scroll_starts?.[0] === 9
          && at(600)?.render.window.life_skill?.scroll_starts?.[0] === 10,
        allThreeSourceScrollbarsPresent: [
          'life-skill.operation-list.scroll.up',
          'life-skill.operation-list.scroll.thumb',
          'life-skill.operation-list.scroll.down',
          'life-skill.recipe-list.scroll.thumb',
          'life-skill.requirement-list.scroll.thumb',
        ].every((id) => first?.nodes.some((node) => node.id === id)),
        sourceWindowGeometry: root?.x === 0 && root?.y === 1_800
          && root?.width === 30_900 && root?.height === 37_600,
        fourByEightSourceContainer: [0, 7, 8, 31].every((slot) =>
          first?.nodes.some((node) => node.id === `life-skill.slot.${slot}`)),
        notRenderedByCombatSkillPanel: !(first?.nodes ?? []).some((node) =>
          node.id.startsWith('skills.')),
      };
    },
  },
  {
    id: 'npc-search', title: 'NPC 查询 · SearchNpc', windowId: null,
    prefixes: ['window.NpcSearch', 'npc-search.'],
    requiredIds: [
      'window.NpcSearch', 'npc-search.panel', 'window.NpcSearch.close',
      'npc-search.heading.name', 'npc-search.heading.x', 'npc-search.heading.y',
      'npc-search.row.0', 'npc-search.list.scroll.up', 'npc-search.list.scroll.track',
      'npc-search.list.scroll.thumb', 'npc-search.list.scroll.down', 'npc-search.auto-find',
    ],
    durationMs: 1_000,
    events: [
      event(0, 'open:NpcSearch', '打开原版 KmSearchNpc 窗口'),
      pointerEvent(100, 'wheel', { x: 600, y: 180, deltaY: 120 }, '在 NPC 列表上滚轮向下'),
      pointerEvent(200, 'click', { x: 767, y: 300 }, '点击滚动轨道向下翻页'),
      pointerEvent(300, 'drag', {
        from: { x: 767, y: 107 }, to: { x: 767, y: 336 }, steps: 12,
      }, '拖动 NPC 列表滑块到底部'),
      pointerEvent(400, 'click', { x: 767, y: 79 }, '点击上箭头逐行回退'),
      pointerEvent(500, 'click', { x: 767, y: 348 }, '点击下箭头逐行前进'),
      pointerEvent(600, 'click', { x: 550, y: 81 }, '真实指针选择当前首行 NPC'),
      pointerEvent(700, 'click', { x: 639, y: 373 }, '点击自动寻找并开始 typed 本地寻路'),
    ],
    assert({ at }) {
      const initial = at(0);
      const rows = initial?.render.window.npc_search?.rows ?? [];
      const maxScroll = rows.length - 20;
      const selected = at(600)?.render.window.npc_search?.rows?.[maxScroll];
      const destination = at(720)?.render.player?.last_navigation_request;
      const root = initial?.nodes.find((node) => node.id === 'window.NpcSearch')?.rect;
      return {
        sourceWindowGeometry: root?.x === 49_000 && root?.y === 1_800
          && root?.width === 30_900 && root?.height === 37_600,
        completeStaticMapDeclarationProjected: rows.length === 346,
        sourceColumnsAndCoordinates: rows[0]?.name === '铁铺掌柜'
          && rows[0]?.source_x === 51 && rows[0]?.source_y === 131,
        enemiesExcludedAndNamesDeduplicated: rows.every((row, index) =>
          rows.findIndex((candidate) => candidate.name === row.name) === index),
        wheelChangesTypedScroll: at(100)?.render.window.npc_search?.scroll_start > 0,
        trackClickPagesTypedScroll: at(200)?.render.window.npc_search?.scroll_start
          > at(100)?.render.window.npc_search?.scroll_start,
        thumbDragReachesLastSourcePage: at(300)?.render.window.npc_search?.scroll_start === maxScroll,
        arrowClicksMoveExactlyOneLine: at(400)?.render.window.npc_search?.scroll_start === maxScroll - 1
          && at(500)?.render.window.npc_search?.scroll_start === maxScroll,
        realPointerSelectsTypedPlacement: selected?.selected === true,
        autoFindClosesWindowAndStartsExactRoute: !at(700)?.ui.windows
          .some((window) => window.id === 'NpcSearch' && window.open)
          && destination?.[0] === selected?.x && destination?.[1] === selected?.y,
        sourcePanelAndButtonAssetsDeclared: initial?.nodes
          .find((node) => node.id === 'npc-search.panel')?.paint?.[0]?.asset_id === 'task_query_panel'
          && initial?.nodes.find((node) => node.id === 'npc-search.auto-find')
            ?.interaction === 'typed_ui_event',
      };
    },
  },
  {
    id: 'tasks', title: '任务记录与任务查询', windowId: 'Task',
    prefixes: ['window.Task', 'tasks.', 'window.TaskQuery', 'task-query.'],
    requiredIds: [
      'window.Task', 'window.Task.close', 'tasks.count',
      'tasks.action.0', 'tasks.action.1', 'tasks.action.2',
      'window.TaskQuery', 'window.TaskQuery.close',
      'task-query.heading.npc', 'task-query.heading.task', 'task-query.heading.level',
      'task-query.auto-find',
    ],
    durationMs: 1_000,
    events: [
      event(100, 'selecttask:0', '选择第一条任务'),
      event(200, 'task:Reset', '按原版打开重置确认'),
      event(400, 'modalcancel', '取消重置'),
      event(600, 'task:Query', '打开任务 NPC 查询'),
      event(800, 'queryrow:0', '选择第一条可查询任务'),
    ],
    assert({ at }) {
      const taskRoot = at(0)?.nodes.find((node) => node.id === 'window.Task')?.rect;
      const queryRoot = at(600)?.nodes.find((node) => node.id === 'window.TaskQuery')?.rect;
      const queryButton = at(600)?.nodes.find((node) => node.id === 'task-query.auto-find')?.rect;
      const modalAtReset = at(200)?.ui?.modal;
      return {
        sourceTaskGeometry: taskRoot?.x === 1_600 && taskRoot?.y === 2_600
          && taskRoot?.width === 36_600 && taskRoot?.height === 44_400,
        resetUsesSourceConfirmation: modalAtReset === 'Confirm:确定重置该任务吗？',
        resetCancelIsLocal: at(400)?.ui?.modal == null,
        sourceQueryGeometry: queryRoot?.x === 39_400 && queryRoot?.y === 2_600
          && queryRoot?.width === 39_000 && queryRoot?.height === 44_400,
        sourceQueryButtonGeometry: queryButton?.x === 51_900 && queryButton?.y === 43_500
          && queryButton?.width === 14_000 && queryButton?.height === 2_500,
        sourceQueryHeadingsPresent: ['npc', 'task', 'level'].every((id) =>
          at(600)?.nodes.some((node) => node.id === `task-query.heading.${id}`)),
      };
    },
  },
  {
    id: 'trade', title: '交易栏', windowId: 'Trade', prefixes: ['window.Trade', 'trade.'],
    requiredIds: ['window.Trade', 'trade.action.lock', 'trade.action.confirm', 'trade.action.cancel'],
    durationMs: 1_000,
    events: [],
    assert({ at }) {
      const trade = at(0)?.render.window.trade;
      const nodes = at(0)?.nodes ?? [];
      const root = nodes.find((node) => node.id === 'window.Trade')?.rect;
      return {
        typedTradeState: trade != null,
        bothSidesProjected: trade?.mine != null && trade?.theirs != null,
        // Render traces use fixed-point hundredths of one logical source pixel.
        sourceWindowGeometry: root?.x === 0 && root?.y === 1_800
          && root?.width === 30_900 && root?.height === 37_600,
        sourceOfferGrids: nodes.filter((node) => node.id.startsWith('trade.partner.slot.')).length === 24
          && nodes.filter((node) => node.id.startsWith('trade.self.slot.')).length === 24,
      };
    },
  },
  {
    id: 'guild', title: '帮派', windowId: 'Guild', prefixes: ['window.Guild', 'guild.'],
    requiredIds: ['window.Guild', 'window.Guild.close', 'guild.summary', 'guild.messages', 'guild.members', 'guild.action.0', 'guild.action.7'],
    durationMs: 1_000,
    events: [],
    assert({ at }) {
      const nodes = at(0)?.nodes ?? [];
      const root = nodes.find((node) => node.id === 'window.Guild')?.rect;
      const messages = nodes.find((node) => node.id === 'guild.messages')?.rect;
      const members = nodes.find((node) => node.id === 'guild.members')?.rect;
      const actions = nodes.filter((node) => /^guild\.action\.\d+$/.test(node.id));
      const panel = nodes.find((node) => node.id === 'window.Guild');
      const close = nodes.find((node) => node.id === 'window.Guild.close');
      return {
        typedGuildState: at(0)?.render.window.guild != null,
        sourceWindowGeometry: root?.x === 15_000 && root?.y === 5_000
          && root?.width === 48_000 && root?.height === 37_600,
        sourceListGeometry: messages?.x === 17_000 && messages?.y === 10_500
          && messages?.width === 28_100 && messages?.height === 10_600
          && members?.x === 17_000 && members?.y === 23_000
          && members?.width === 44_100 && members?.height === 12_700,
        sourcePanelLoaded: at(1_000)?.nodes.find((node) => node.id === 'guild.panel')?.components?.image_asset_state === 'Loaded',
        // fc6bb93f3: window art streams on demand; it must load during the case.
        sourceCloseLoaded: close != null && at(1_000)?.nodes.find((node) => node.id === 'window.Guild.close')
          ?.components?.image_asset_state === 'Loaded',
        allEightSourceActionsPresent: actions.length === 8,
        allSourceActionsInsideClip: actions.every((node) => {
          if (!node.rect || !node.clip_rect) return node.clip_rect == null;
          const rectRight = node.rect.x + node.rect.width;
          const rectBottom = node.rect.y + node.rect.height;
          const clipRight = node.clip_rect.x + node.clip_rect.width;
          const clipBottom = node.clip_rect.y + node.clip_rect.height;
          return node.rect.x >= node.clip_rect.x && node.rect.y >= node.clip_rect.y
            && rectRight <= clipRight && rectBottom <= clipBottom;
        }),
        authoritativeRosterRowsAreTyped: (at(0)?.render.window.guild?.members?.length ?? 0) === 0
          || nodes.some((node) => node.id === 'guild.member.0' && node.kind === 'Button'),
        contributionColumnProjected: (at(0)?.render.window.guild?.members?.length ?? 0) === 0
          || nodes.some((node) => node.id === 'guild.member.0.contribution'),
        authoritativeNoticesAreTyped: (at(0)?.render.window.guild?.notices?.length ?? 0) === 0
          || nodes.some((node) => node.id === 'guild.notice.0' && node.kind === 'Button'),
        allSourceActionSkinsLoaded: (at(1_000)?.nodes ?? [])
          .filter((node) => /^guild\.action\.\d+$/.test(node.id))
          .every((node) => node.components?.image_asset_state === 'Loaded'),
        sourceActionGeometry: actions.every((node, index) => {
          const expectedX = [17_500, 28_800, 40_100, 51_400][index % 4];
          const expectedY = index < 4 ? 36_600 : 39_000;
          return node.rect?.x === expectedX && node.rect?.y === expectedY
            && node.rect?.width === 9_800 && node.rect?.height === 2_000;
        }),
      };
    },
  },
  {
    // 17e09e137 redesigned 系统设置 in the 活动中心 glass style: 画面/声音/
    // 游戏/语言 sections, labelled toggles, segmented 画面缩放 and screen
    // controls and one 恢复默认. Every Option.cpp checkbox keeps its
    // system.option.<n> id, event and storage; ErrorReports made it 26.
    id: 'system-options', title: '系统设置 · Option.cpp', windowId: 'System',
    prefixes: ['window.System', 'system.'],
    resetSystemOptions: true,
    fullscreenStandIn: true,
    requiredIds: [
      'window.System', 'system.title', 'window.System.close',
      'system.section.display', 'system.section.sound', 'system.section.game',
      'system.section.language', 'system.option.7', 'system.option.13',
      'system.option.24', 'system.option.0', 'system.option.16', 'system.option.3',
      'system.zoom.100', 'system.zoom.90', 'system.screen.windowed',
      'system.screen.fullscreen', 'system.reset',
    ],
    durationMs: 1_400,
    events: [
      pointerEvent(100, 'click', { target: 'system.section.game' }, '切到游戏分区'),
      pointerEvent(200, 'click', { target: 'system.option.0' }, '关闭单句聊天'),
      pointerEvent(300, 'click', { target: 'system.option.16' }, '开启自动吃药'),
      pointerEvent(400, 'click', { target: 'system.section.sound' }, '切到声音分区'),
      pointerEvent(500, 'click', { target: 'system.section.display' }, '回到画面分区'),
      pointerEvent(600, 'click', { target: 'system.screen.fullscreen' }, '选择全屏模式'),
      pointerEvent(700, 'click', { target: 'system.screen.windowed' }, '恢复窗口模式'),
      pointerEvent(800, 'click', { target: 'system.zoom.90' }, '画面缩放 90%'),
      pointerEvent(1_000, 'click', { target: 'system.reset' }, '恢复默认'),
    ],
    assert({ at }) {
      const first = at(0);
      const root = first?.nodes.find((node) => node.id === 'window.System')?.rect;
      const optionsAtStart = first?.ui?.system?.options ?? [];
      const visibleOptions = (time) => new Set((at(time)?.nodes ?? [])
        .filter((node) => /^system\.option\.\d+$/.test(node.id) && node.visible)
        .map((node) => Number(node.id.slice('system.option.'.length))));
      const display = visibleOptions(0);
      const game = visibleOptions(300);
      const sound = visibleOptions(400);
      const everyOption = new Set([...display, ...game, ...sound]);
      return {
        // 界面缩放 added a card: the sheet is (150, 36, 500, 460) since decision 37.
        sourceWindowGeometry: root?.x === 15_000 && root?.y === 3_600
          && root?.width === 50_000 && root?.height === 46_000,
        allTwentySixSourceOptionsPresent: optionsAtStart.length === 26 && everyOption.size === 26
          && display.size === 12 && game.size === 12 && sound.size === 2,
        sourceDefaultsAreTyped: optionsAtStart.length === 26
          && optionsAtStart[0]?.checked === true
          && optionsAtStart[16]?.checked === false
          && optionsAtStart[24]?.checked === true,
        leftOptionClickUpdatesTypedState: at(200)?.ui?.system?.options?.[0]?.checked === false,
        rightOptionClickUpdatesTypedState: at(300)?.ui?.system?.options?.[16]?.checked === true,
        windowedAndFullscreenButtonsAreTyped: at(600)?.ui?.system?.screen_mode === 'Fullscreen'
          && at(700)?.ui?.system?.screen_mode === 'Windowed',
        // There is no Option.cpp panel bitmap any more; the redesigned window
        // is drawn, so the 画面缩放 control proves the window reacts instead.
        worldZoomSegmentIsTyped: Math.abs((at(900)?.render?.camera?.world_zoom ?? 0) - 0.9) < 0.001,
        resetRestoresSourceDefaults: at(1_200)?.ui?.system?.options?.[0]?.checked === true
          && at(1_200)?.ui?.system?.options?.[16]?.checked === false
          && Math.abs((at(1_200)?.render?.camera?.world_zoom ?? 0) - 0.9) >= 0.001,
        closeButtonRemainsTyped: first?.nodes.some((node) =>
          node.id === 'window.System.close' && node.interaction === 'typed_ui_event'),
        noTextOverflow: [0, 200, 300, 400, 600, 700, 900, 1_200]
          .every((time) => (at(time)?.textOverflow ?? []).length === 0),
      };
    },
  },
  {
    id: 'cash-shop', title: '藏珍阁 · 原版脚本菜单与 typed 商店', windowId: null,
    prefixes: ['hud.action.shop', 'dialogue.table', 'window.Shop', 'shop.', 'modal'],
    requiredIds: [
      'hud.action.shop', 'dialogue.table', 'dialogue.table.row.1',
      'dialogue.table.confirm', 'window.Shop', 'shop.panel', 'window.Shop.close',
      'shop.slot.0', 'shop.slot.63', 'shop.cash.gold-panel', 'shop.cash.gold-icon',
      'shop.cash.item-gold', 'modal', 'modal.input',
      'modal.confirm', 'modal.cancel',
    ],
    durationMs: 1_400,
    events: [
      pointerEvent(100, 'click', { x: 738, y: 576 }, '点击原版 HUD 藏珍阁图标'),
      pointerEvent(300, 'click', { x: 330, y: 223 }, '真实指针选择符纸分类'),
      pointerEvent(400, 'click', { x: 360, y: 382 }, '确认原版九类脚本选择'),
      pointerEvent(700, 'click', { x: 170, y: 75 }, '点击土地神符商品格'),
      pointerEvent(800, 'click', { x: 439, y: 318 }, '取消首次购买数量输入'),
      pointerEvent(900, 'click', { x: 170, y: 75 }, '再次点击土地神符商品格'),
      pointerEvent(1_000, 'click', { x: 361, y: 318 }, '确认默认购买一件'),
    ],
    assert({ at }) {
      const first = at(0);
      const shopFrame = at(700);
      const shop = shopFrame?.render.window.shop;
      const bought = at(1_400)?.render.window.inventory?.bag
        ?.some((cell) => cell.item?.name === '土地神符');
      return {
        hudUsesTypedCashShopAction: first?.nodes.find((node) => node.id === 'hud.action.shop')
          ?.interaction === 'typed_ui_event',
        // f88fd144d: the 藏珍阁 menu has no 钥匙 row any more.
        selectedClientScriptRenderedEightCategories: at(200)?.render.dialogue?.options?.length === 8
          && !at(200)?.render.dialogue?.options?.includes('钥匙'),
        realPointerOpenedTypedShop: shop?.shop_id === 'cash/藏珍阁/符纸'
          && shop?.items?.some((item) => item.item_name === '土地神符'),
        completeEightByEightSourceGrid: shopFrame?.nodes
          .filter((node) => /^shop\.slot\.\d+$/.test(node.id)).length === 64,
        // aadcca459: KmItemShop asks 输入购买数量： (ItemShop.cpp:130-137).
        firstClickOpenedQuantityModal: at(700)?.ui.modal?.startsWith('ShopQuantityInput:输入购买数量'),
        pointerCancelClosedModal: at(800)?.ui.modal == null,
        secondClickReopenedQuantityModal: at(900)?.ui.modal?.startsWith('ShopQuantityInput:输入购买数量'),
        // aadcca459: KmItemShop draws the remaining 元宝 instead of 鉴定/修理.
        cashShopShowsItemGoldWithoutServices: shopFrame?.nodes.some((node) => node.id === 'shop.cash.item-gold')
          && !shopFrame?.nodes.some((node) => node.id === 'shop.identify'),
        confirmedPurchaseReachedAuthoritativeProjection: at(1_200)?.ui.modal == null
          && at(1_400)?.render.window.shop?.item_gold === 90 && bought === true,
        sourceShopAssetsLoaded: ['shop.panel', 'window.Shop.close']
          .every((id) => at(700)?.nodes.find((node) => node.id === id)
            ?.components?.image_asset_state === 'Loaded'),
      };
    },
  },
  {
    // b76947121 rebuilt 仙侣助手 as the source Assistant.dfm: eight tabs, five
    // activity toggles on 基本设置, six attack and four support ComboBoxes on
    // 技能助手 (ten quick-slot choices each) and four inline filter memos on
    // 过滤助手; the bespoke skill picker and filter popup are gone.
    id: 'assistant-controls', title: '仙侣助手完整控件矩阵', windowId: 'Assistant',
    prefixes: ['window.Assistant', 'assistant.'],
    requiredIds: [
      'window.Assistant', 'assistant.close', 'assistant.settings.reload', 'assistant.save',
      'assistant.start', 'assistant.activity.0.toggle', 'assistant.activity.4.toggle',
      'assistant.skill.attack.0.select', 'assistant.skill.buff.0.select',
      'assistant.skill.attack.0.choice.0', 'assistant.skill.attack.0.choice.9',
      'assistant.filters.0.enabled', 'assistant.filters.0.lines',
      'assistant.filters.4.enabled', 'assistant.filters.4.lines',
    ],
    durationMs: 1_200,
    events: [
      consoleEvent(200, 'assistanttabskills', '打开技能配置'),
      pointerEvent(400, 'click', { target: 'assistant.skill.attack.0.select' }, '打开攻击技能下拉'),
      pointerEvent(600, 'click', { target: 'assistant.skill.attack.0.select' }, '收起攻击技能下拉'),
      consoleEvent(800, 'assistanttabfilters', '打开过滤配置'),
    ],
    assert({ at }) {
      const allNodes = [0, 200, 400, 600, 800, 1_000, 1_200]
        .flatMap((time) => at(time)?.nodes ?? []);
      const ids = new Set(allNodes.map((node) => node.id));
      const filterGroups = [0, 2, 3, 4];
      const choices = (time) => (at(time)?.nodes ?? [])
        .filter((node) => /^assistant\.skill\.attack\.0\.choice\.\d+$/.test(node.id));
      return {
        allFiveIndependentActivitiesTraced: [0, 1, 2, 3, 4].every((kind) =>
          ids.has(`assistant.activity.${kind}.toggle`))
          && filterGroups.every((group) => ids.has(`assistant.filters.${group}.enabled`)
            && ids.has(`assistant.filters.${group}.lines`)),
        fourAttackAndFourBuffSelectorsTraced: [0, 1, 2, 3, 4, 5].every((index) =>
          ids.has(`assistant.skill.attack.${index}.select`))
          && [0, 1, 2, 3].every((index) => ids.has(`assistant.skill.buff.${index}.select`)),
        filterPopupIsTypedAndSeparate: filterGroups.every((group) => ['enabled', 'lines']
          .every((part) => allNodes.find((node) => node.id === `assistant.filters.${group}.${part}`)
            ?.interaction === 'typed_input_event')),
        skillPickerUsesCatalogueNames: choices(400).length === 10 && choices(600).length === 0,
        controlsUseTypedInteractionTrace: allNodes
          .filter((node) => node.kind === 'Button')
          .every((node) => ['typed_ui_event', 'disabled'].includes(node.interaction)),
      };
    },
  },
];

export function selectHudCases(value = '') {
  const requested = new Set(value.split(',').map((part) => part.trim()).filter(Boolean));
  return requested.size === 0 ? HUD_CASES : HUD_CASES.filter(({ id }) => requested.has(id));
}
