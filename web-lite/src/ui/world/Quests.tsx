import { useEffect, useState } from 'preact/hooks';
import type { PlayView } from '../../generated/facade/xlqy_web_facade.js';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { mapNpcIndex, offerRows, questRows, trackedQuest } from '../../world/quests';
import { canCloseDialogue, Sheet } from './Sheets';
import { Markup, plainText } from './markup';
import { localNotice } from './notice';

/** 前往: path to the NPC on this map and talk (the facade's navigation). */
export function travelTo(driver: GameDriver, play: PlayView, npc: string): boolean {
  const index = mapNpcIndex(play.navigation, npc);
  if (index < 0) {
    localNotice(`当前地图未找到「${npc}」`);
    return false;
  }
  driver.act((f) => {
    // Only send close when the open node accepts it; a new talk replaces plain Choices server-side.
    if (play.dialogue && canCloseDialogue(play.dialogue)) f.dialogue_close();
    f.travel_to_map_npc(index, true);
  });
  return true;
}

export function QuestTracker({ driver, play, onOpen }: { driver: GameDriver; play: PlayView; onOpen: () => void }) {
  const tracked = trackedQuest(play.tasks);
  if (!tracked) return null;
  const nav = play.navigation;
  return (
    <div class="tracker" data-hud="tracker">
      <button class="tracker-text" onClick={onOpen}>
        <b>{tracked.title}</b>
        <span>{nav.active && nav.status ? nav.status : plainText(tracked.step)}</span>
      </button>
      <div class="tracker-go">
        {tracked.npcs.slice(0, 3).map((npc, i) => (
          <button key={npc} class="chip go" data-action={i === 0 ? 'track-go' : undefined} data-track-npc={npc} onClick={() => travelTo(driver, play, npc)}>
            {npc}
          </button>
        ))}
      </div>
    </div>
  );
}

export function TasksSheet({ driver, play, extras, initialTab = 'log', onClose }: { driver: GameDriver; play: PlayView; extras?: ExtrasData | null; initialTab?: 'log' | 'offers'; onClose: () => void }) {
  const [tab, setTab] = useState<'log' | 'offers'>(initialTab);
  useEffect(() => setTab(initialTab), [initialTab]);
  const quests = questRows(play.tasks);
  const offers = offerRows(play.tasks);
  const extraOf = (title: string) => extras?.task_extras.find((t) => t.title === title);
  return (
    <Sheet name="tasks" title="任务" onClose={onClose}>
      <div class="choices" style={{ marginBottom: '10px' }}>
        <button class={tab === 'log' ? 'chip on' : 'chip'} data-tab="log" onClick={() => setTab('log')}>当前任务 {quests.filter((q) => !q.finished).length}</button>
        <button class={tab === 'offers' ? 'chip on' : 'chip'} data-tab="offers" onClick={() => setTab('offers')}>可接任务</button>
      </div>
      {tab === 'log' && quests.length === 0 && <p class="meta">还没有任务，去「可接任务」找人接取</p>}
      {tab === 'log' && quests.map((q) => (
        <article key={q.title} class="quest" data-quest={q.title} data-finished={q.finished || undefined}>
          <header><b>{q.title}</b><span class="meta">{q.status}</span></header>
          {q.step && <p><Markup text={q.step} /></p>}
          {q.description && <p class="meta"><Markup text={q.description} /></p>}
          {q.objectives.map((line) => <p key={line} class="meta">· {line}</p>)}
          {q.reward && <p class="meta">奖励：{q.reward}</p>}
          <div class="choices">
            {q.npcs.map((npc) => (
              <button key={npc} class="chip" data-go={npc} onClick={() => travelTo(driver, play, npc) && onClose()}>前往 {npc}</button>
            ))}
            {(() => {
              const ex = extraOf(q.title);
              if (!ex) return null;
              return (
                <>
                  <button class="chip" onClick={() => driver.act((f) => f.task_command(ex.id, 1))}>提示</button>
                  {ex.can_reset && <button class="chip" onClick={() => driver.act((f) => f.task_command(ex.id, 0))}>重置</button>}
                </>
              );
            })()}
          </div>
        </article>
      ))}
      {tab === 'offers' && offers.map((o) => (
        <article key={`${o.npc}/${o.task}`} class="quest" data-offer={o.task}>
          <header><b>{o.task}</b><span class="meta">{o.level}级{o.taken ? ' · 已接' : ''}</span></header>
          <div class="choices">
            <button class="chip" data-go={o.npc} onClick={() => travelTo(driver, play, o.npc) && onClose()}>前往 {o.npc}</button>
          </div>
        </article>
      ))}
    </Sheet>
  );
}
