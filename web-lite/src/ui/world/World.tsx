import { useEffect, useRef, useState } from 'preact/hooks';
import type { GameDriver } from '../../app/driver';
import { WorldRenderer } from '../../world/renderer';
import { StickRun } from '../../world/stick';
import { useSnapshot } from '../useSnapshot';
import { Hud } from './Hud';
import { Stick } from './Stick';
import { Actions } from './Actions';
import { BagSheet, CharacterSheet, ChatInput, closeDialogue, DialogueSheet, findExitChoiceIndex } from './Sheets';
import { QuestTracker, TasksSheet } from './Quests';
import { AfkSheet } from './Afk';
import { ShopSheet, Toasts, WarehouseSheet } from './Services';
import { SocialSheet, TradeSheet } from './Social';
import { WorkshopSheet } from './Workshop';
import { MailboxSheet } from './Mailbox';
import { WelfareSheet } from './Welfare';
import { LogSheet } from './LogSheet';
import { RankingSheet } from './RankingSheet';
import { VendingSheet } from './VendingSheet';
import { V3HubSheet } from './V3Hub';
import { localNotice } from './notice';
import { HelpSheet, MapSheet, type MapTab } from './MapSheet';
import { CornerMinimap } from './Minimap';
import { SkillsSheet } from './Skills';
import { ChatStrip, MenuColumn, ReviveSheet } from './HudParts';
import { WorldNotice } from '../Notice';
import { listenKeys, type KeyCommand } from '../../world/keyboard';
import '../hud.css';

type Panel = 'none' | 'bag' | 'character' | 'skills' | 'chat' | 'tasks' | 'afk' | 'social' | 'workshop' | 'mailbox' | 'welfare' | 'log' | 'ranking' | 'vending' | 'v3' | 'map' | 'help';
/** Bottom thumb deck height (stick + cluster); HUD rows sit above it. */
const DECK = 190;

export function World({ driver }: { driver: GameDriver }) {
  const { view, scene, heroNotices, extras } = useSnapshot(driver);
  const canvas = useRef<HTMLCanvasElement>(null);
  const renderer = useRef<WorldRenderer | null>(null);
  const [panel, setPanel] = useState<Panel>('none');
  const [socialTab, setSocialTab] = useState<'friends' | 'team' | 'guild' | 'nearby'>('friends');
  const [tasksTab, setTasksTab] = useState<'log' | 'offers'>('log');
  const [mapTab, setMapTab] = useState<MapTab>('overview');
  const [level, setLevel] = useState(0);
  const [chatChannel, setChatChannel] = useState(2);
  const [whisperTo, setWhisperTo] = useState('');
  const [skill, setSkill] = useState(0);
  const [targetId, setTargetId] = useState('');
  const [dismissedDlg, setDismissedDlg] = useState('');
  const [drainingDlg, setDrainingDlg] = useState(false);
  const drainRef = useRef<{ until: number; steps: number; hadShop: boolean; lastSig: string } | null>(null);
  const lastCelebration = useRef(0);
  const stick = useRef(new StickRun());
  const stickVector = useRef<[number, number] | null>(null);

  useEffect(() => {
    const r = new WorldRenderer(canvas.current!, driver, (id) => {
      setTargetId(id);
      setDismissedDlg('');
      drainRef.current = null;
      setDrainingDlg(false);
    });
    renderer.current = r;
    r.start();
    const timer = window.setInterval(() => {
      const hero = driver.snapshot.scene?.player;
      if (!hero) return;
      const now = performance.now();
      const stepped = stick.current.step(stickVector.current, now);
      if (stepped.kind !== 'idle') {
        r.pursuit.stop();
        driver.act((f) => f.walk_to_pos(Math.round(hero.x + stepped.dx), Math.round(hero.y + stepped.dy)));
      }
      // 追击: keep attacking the tapped monster until it dies.
      const id = r.pursuit.targetId;
      if (id) {
        const play = driver.snapshot.view.play;
        const busy = Boolean(play?.assistant.running || play?.dialogue || hero.dead);
        const target = driver.snapshot.scene?.entities.find((e) => e.id === id);
        if (r.pursuit.step(now, target, busy) === 'attack') driver.act((f) => f.tap_entity(id));
      }
    }, 60);
    return () => {
      window.clearInterval(timer);
      r.stop();
    };
  }, [driver]);

  // The listener lives as long as the page; it always runs the latest render's handler.
  const onKey = useRef<(command: KeyCommand) => void>(() => {});
  useEffect(() => listenKeys((v) => (stickVector.current = v), (command) => onKey.current(command)), []);

  const cel = view.play?.celebration;
  useEffect(() => {
    if (!cel || cel.seq <= lastCelebration.current) return;
    lastCelebration.current = cel.seq;
    if (cel.title) localNotice(cel.title);
  }, [cel?.seq]);

  const panelReq = extras?.open_panel_request ?? '';
  useEffect(() => {
    if (!panelReq) return;
    if (panelReq === 'character' || panelReq === 'help') setPanel(panelReq);
    else if (panelReq === 'revive') localNotice('请使用复活按钮或回城复活');
    else if (panelReq === 'revive-pet') localNotice('请找宠物仙子复活宠物');
    else if (panelReq === 'tame-pet') localNotice('请找宠物仙子驯养宠物');
    driver.act((f) => f.clear_panel_request());
  }, [panelReq]);

  const rawDialogue = view.play?.dialogue;
  const shopOpen = Boolean(view.play?.shop);
  const dlgSig = rawDialogue ? `${rawDialogue.speaker}\0${rawDialogue.text}\0${rawDialogue.choices.join('\0')}` : '';
  useEffect(() => {
    if (!dlgSig || (dismissedDlg && dismissedDlg !== dlgSig)) setDismissedDlg('');
  }, [dlgSig]);
  useEffect(() => {
    const drain = drainRef.current;
    if (!drain) return;
    if (performance.now() > drain.until || drain.steps >= 6) {
      drainRef.current = null;
      setDrainingDlg(false);
      return;
    }
    if (!rawDialogue) {
      if (shopOpen && !drain.hadShop) {
        driver.act((f) => f.close_panel());
        drainRef.current = null;
        setDrainingDlg(false);
        return;
      }
      // S2cMsg::ShopOpen can arrive a frame after DialogueNode::End; keep a short grace window to close it too.
      const t = window.setTimeout(() => {
        if (drainRef.current === drain) {
          drainRef.current = null;
          setDrainingDlg(false);
        }
      }, 350);
      return () => window.clearTimeout(t);
    }
    if (dlgSig === drain.lastSig) return;
    drain.lastSig = dlgSig;
    drain.steps += 1;
    if (!rawDialogue.awaiting_reply) {
      driver.act((f) => f.dialogue_close());
      drainRef.current = null;
      setDrainingDlg(false);
    } else if (rawDialogue.can_cancel) {
      driver.act((f) => f.dialogue_cancel());
      drainRef.current = null;
      setDrainingDlg(false);
    } else if (rawDialogue.choices.length > 0) {
      const exitIdx = findExitChoiceIndex(rawDialogue.choices);
      if (exitIdx >= 0) driver.act((f) => f.dialogue_say(exitIdx));
      drainRef.current = null;
      setDrainingDlg(false);
    } else if (!rawDialogue.wants_input) {
      driver.act((f) => f.dialogue_say(0));
    } else {
      drainRef.current = null;
      setDrainingDlg(false);
    }
  }, [dlgSig, shopOpen]);
  const dialogue = !drainingDlg && rawDialogue && dlgSig !== dismissedDlg ? rawDialogue : undefined;
  const dismissDialogue = () => { if (dlgSig) setDismissedDlg(dlgSig); };
  const endActiveDialogue = () => {
    if (!dialogue) return;
    closeDialogue(driver, dialogue, dismissDialogue, () => {
      drainRef.current = { until: performance.now() + 2000, steps: 1, hadShop: shopOpen, lastSig: dlgSig };
      setDrainingDlg(true);
    });
  };

  if (!scene) return <main class="screen" />;
  const sheet = view.sheet;
  const target = scene.entities.find((e) => e.id === targetId);
  const cast = (slot = skill) => {
    const id = scene.quick_skills[slot];
    if (!id) {
      localNotice('快捷栏这一格没有技能');
      return;
    }
    const at = target ?? scene.player;
    driver.act((f) => f.use_skill(id, target?.id ?? '', Math.max(0, Math.round(at.x)), Math.max(0, Math.round(at.y))));
  };
  const attack = () => {
    if (!target) return localNotice('请先点选一个怪物');
    renderer.current?.pursuit.start(target.id, target.hp, performance.now());
    driver.act((f) => f.tap_entity(target.id));
  };
  const pickupNearest = () => {
    const hero = scene.player;
    let best: { id: string; dist: number } | null = null;
    for (const e of scene.entities) {
      if (e.kind !== 'drop' && e.kind !== 'item') continue;
      const dist = Math.hypot(e.x - hero.x, e.y - hero.y);
      if (!best || dist < best.dist) best = { id: e.id, dist };
    }
    if (!best) return localNotice('附近没有可拾取的物品');
    driver.act((f) => f.tap_entity(best.id));
  };
  const useItem = (slot: number) => (scene.quick_items.some((q) => q.slot === slot && q.name) ? driver.act((f) => f.use_quick_item(slot)) : localNotice('这一格没有物品'));
  onKey.current = (command) => {
    const dlg = dialogue;
    if (command.kind === 'close') {
      if (dlg) {
        endActiveDialogue();
        return;
      }
      if (view.play?.shop || view.play?.warehouse_open) {
        driver.act((f) => f.close_panel());
        return;
      }
      if (view.play?.social.trade.active) {
        driver.act((f) => f.trade_cancel());
        return;
      }
      if (scene.recycle.open || scene.inlay.open || scene.refine.open || scene.upgrade.open || extras?.ranking.open) {
        driver.act((f) => {
          if (scene.recycle.open) f.recycle_close();
          if (scene.inlay.open) f.inlay_close();
          if (scene.refine.open) f.refine_close();
          if (scene.upgrade.open) f.upgrade_close();
          if (extras?.ranking.open) f.ranking_close();
        });
      }
      setPanel('none');
    } else if (dlg && dlg.awaiting_reply && dlg.choices.length === 0 && !dlg.wants_input && (command.kind === 'pickup' || (command.kind === 'menu' && command.key === 'chat'))) {
      // Space / Enter advances a plain Line dialogue (matches PC Dialog.cpp).
      driver.act((f) => f.dialogue_say(0));
    } else if (command.kind === 'menu') {
      if (command.key === 'social' && command.tab) {
        const next = command.tab as 'friends' | 'team' | 'guild' | 'nearby';
        if (panel === 'social' && socialTab === next) setPanel('none');
        else { setSocialTab(next); setPanel('social'); }
      } else if (command.key === 'tasks' && command.tab) {
        const next = command.tab as 'log' | 'offers';
        if (panel === 'tasks' && tasksTab === next) setPanel('none');
        else { setTasksTab(next); setPanel('tasks'); }
      } else if (command.key === 'map' && command.tab) {
        const next = command.tab as MapTab;
        if (panel === 'map' && mapTab === next) setPanel('none');
        else { setMapTab(next); setPanel('map'); }
      } else {
        setPanel(panel === command.key ? 'none' : command.key);
      }
    } else if (command.kind === 'chat-channel') {
      setChatChannel(command.channel);
      setPanel('chat');
    } else if (command.kind === 'toggle-afk') {
      const next = !view.play?.assistant.running;
      const config = view.play?.assistant.config;
      if (next && (!config?.synchronized || config.dirty || config.saving)) {
        setPanel('afk');
        localNotice('请先同步并应用助手设置');
        return;
      }
      driver.act((f) => (next ? f.assistant_start() : f.assistant_stop()));
      localNotice(next ? '已请求开启挂机' : '已请求停止挂机');
    } else if (scene.player.dead) return;
    else if (command.kind === 'mount') driver.act((f) => f.set_mount(!scene.player.mounted));
    else if (command.kind === 'sit') driver.act((f) => f.sit());
    else if (command.kind === 'cash-shop') driver.act((f) => f.open_cash_shop());
    else if (command.kind === 'pickup') pickupNearest();
    else if (command.kind === 'item') useItem(command.slot);
    else {
      if (scene.quick_skills[command.slot]) setSkill(command.slot);
      cast(command.slot);
    }
  };
  const kinds = view.play?.chat_kinds ?? [];
  const summaries = view.play?.chat_summaries ?? [];
  const chat = (view.play?.chat ?? []).flatMap((text, i) => {
    const k = kinds[i];
    if (k === 6 || (level > 0 && (k === 5 || k === 7)) || (level === 2 && k === 4)) return [];
    return [summaries[i] || text];
  });
  return (
    <main class="world" data-screen="world" data-zoom="close" style={{ '--deck': `${DECK}px` }}>
      <canvas ref={canvas} data-world-canvas />
      <div class="hud">
        <Hud
          scene={scene}
          sheet={sheet}
          target={target ? { name: target.name, hp: target.hp, hpMax: target.hp_max } : null}
          currentSkill={skill}
          onSkill={(slot) => {
            if (scene.quick_skills[slot]) setSkill(slot);
            else localNotice(`F${slot + 1} 还没有放技能`);
          }}
          onItem={useItem}
          onStatus={() => setPanel(panel === 'character' ? 'none' : 'character')}
          onMap={() => {
            if (panel === 'map' && mapTab === 'overview') setPanel('none');
            else { setMapTab('overview'); setPanel('map'); }
          }}
        />
        <CornerMinimap
          driver={driver}
          scene={scene}
          play={view.play}
          hidden={panel !== 'none' || !!view.play?.shop || !!view.play?.warehouse_open || !!view.play?.social.trade.active}
          onExpand={() => { setMapTab('overview'); setPanel('map'); }}
        />
        <MenuColumn
          afkOn={!!view.play?.assistant.running}
          mailBadge={!!view.play?.mailbox.attention}
          onMenu={(key) => {
            if (key === 'chat') setWhisperTo('');
            setPanel(key === 'chat' ? 'chat' : panel === key ? 'none' : key);
          }}
        />
        {view.play && <QuestTracker driver={driver} play={view.play} onOpen={() => setPanel('tasks')} />}
        <ChatStrip chat={chat} />
        <WorldNotice />
        <div class="deck">
          <Stick onChange={(v) => (stickVector.current = v)} />
          <Actions
            onCast={() => cast()}
            buttons={[
              { key: 'mount', label: scene.player.mounted ? '下骑' : '坐骑', active: scene.player.mounted, run: () => driver.act((f) => f.set_mount(!scene.player.mounted)) },
              { key: 'attack', label: '攻击', run: attack },
              { key: 'sit', label: '打坐', run: () => driver.act((f) => f.sit()) },
            ]}
          />
        </div>
        {extras && extras.resources.length > 0 && (
          <div class="tracker-go" style={{ position: 'absolute', left: '8px', bottom: 'calc(var(--deck) + 12px + var(--safe-bottom))', zIndex: 3 }} data-hud="resources">
            {extras.resources.slice(0, 4).map((res) => (
              <button key={res.id} class="chip" onClick={() => driver.act((f) => f.resource_action(res.id, res.kind))}>
                {res.kind === 1 ? '挖' : res.kind === 2 ? '采' : '拾'} {res.name}
              </button>
            ))}
          </div>
        )}
        {panel === 'bag' && sheet && <BagSheet driver={driver} sheet={sheet} scene={scene} extras={extras} onClose={() => setPanel('none')} />}
        {panel === 'character' && sheet && <CharacterSheet driver={driver} sheet={sheet} scene={scene} extras={extras} targetId={target?.id ?? ''} onClose={() => setPanel('none')} />}
        {panel === 'tasks' && view.play && <TasksSheet driver={driver} play={view.play} extras={extras} initialTab={tasksTab} onClose={() => setPanel('none')} />}
        {panel === 'afk' && view.play && <AfkSheet driver={driver} play={view.play} scene={scene} sheet={sheet} onClose={() => setPanel('none')} />}
        {panel === 'social' && view.play && sheet && (
          <SocialSheet
            driver={driver}
            play={view.play}
            sheet={sheet}
            extras={extras}
            initialTab={socialTab}
            onWhisper={(name) => {
              setWhisperTo(name);
              setChatChannel(5);
              setPanel('chat');
            }}
            onOpenVending={() => setPanel('vending')}
            onClose={() => setPanel('none')}
          />
        )}
        {(panel === 'workshop' || scene.recycle.open || scene.inlay.open || scene.refine.open || scene.upgrade.open) && sheet && (
          <WorkshopSheet driver={driver} scene={scene} sheet={sheet} extras={extras} onClose={() => setPanel('none')} />
        )}
        {panel === 'mailbox' && view.play && <MailboxSheet driver={driver} play={view.play} onClose={() => setPanel('none')} />}
        {panel === 'welfare' && view.play && <WelfareSheet driver={driver} play={view.play} onClose={() => setPanel('none')} />}
        {panel === 'log' && view.play && <LogSheet driver={driver} play={view.play} onClose={() => setPanel('none')} />}
        {(panel === 'ranking' || extras?.ranking.open) && extras && <RankingSheet driver={driver} extras={extras} onClose={() => setPanel('none')} />}
        {panel === 'vending' && extras && sheet && <VendingSheet driver={driver} extras={extras} sheet={sheet} onClose={() => setPanel('none')} />}
        {panel === 'v3' && extras && <V3HubSheet driver={driver} extras={extras} onClose={() => setPanel('none')} />}
        {panel === 'skills' && <SkillsSheet driver={driver} scene={scene} onClose={() => setPanel('none')} />}
        {panel === 'map' && view.play && <MapSheet driver={driver} play={view.play} scene={scene} initialTab={mapTab} onClose={() => setPanel('none')} />}
        {panel === 'help' && <HelpSheet driver={driver} extras={extras} onClose={() => setPanel('none')} />}
        {panel === 'chat' && <ChatInput level={level} setLevel={setLevel} driver={driver} initialChannel={whisperTo ? 5 : chatChannel} initialTo={whisperTo} onClose={() => { setWhisperTo(''); setPanel('none'); }} />}
        {view.play?.shop && !drainingDlg && sheet && <ShopSheet driver={driver} play={view.play} sheet={sheet} />}
        {view.play?.warehouse_open && sheet && <WarehouseSheet driver={driver} sheet={sheet} scene={scene} />}
        {view.play?.social.trade.active && sheet && <TradeSheet driver={driver} play={view.play} sheet={sheet} />}
        {extras?.enhance_prompt && (
          <div class="lite-banner" data-prompt="enhance">
            <span style={{ flex: 1 }}>{extras.enhance_prompt}</span>
            <button class="chip on" onClick={() => { driver.act((f) => { f.craft_run(3, '', 1); f.clear_enhance_prompt(); }); }}>确认</button>
            <button class="chip" onClick={() => driver.act((f) => f.clear_enhance_prompt())}>取消</button>
          </div>
        )}
        {extras?.craft_prompt_active && (
          <div class="lite-banner" data-prompt="craft">
            <span style={{ flex: 1 }}>{extras.craft_prompt_text}</span>
            {extras.craft_prompt_ok && (
              <button class="chip on" onClick={() => { const a = extras.craft_prompt_action; driver.act((f) => { f.craft_run(a, '', 1); f.clear_craft_prompt(); }); }}>确认</button>
            )}
            <button class="chip" onClick={() => driver.act((f) => f.clear_craft_prompt())}>关闭</button>
          </div>
        )}
        <Toasts notices={view.play?.notices ?? []} heroNotices={heroNotices} />
        {dialogue && <DialogueSheet driver={driver} dialogue={dialogue} onClose={endActiveDialogue} />}
        {scene.player.dead && <ReviveSheet driver={driver} />}
      </div>
    </main>
  );
}
