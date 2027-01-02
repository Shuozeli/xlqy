import { useItemPages } from './ItemPages';
import { BAG_CAPACITY, firstEmptyBagSlot } from '../../app/bag';
import { useEffect, useRef, useState } from 'preact/hooks';
import type { DialogueView, ItemRowView, SceneView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import { StatPoints } from './Skills';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Markup, plainText } from './markup';
import { localNotice } from './notice';

export function Sheet({ title, onClose, children, name }: { title: string; onClose: () => void; children: preact.ComponentChildren; name: string }) {
  return (
    <section class="sheet" data-sheet={name}>
      <header>
        <b>{title}</b>
        <button class="close" data-action="close-sheet" aria-label="关闭" onClick={onClose}>✕</button>
      </header>
      {children}
    </section>
  );
}

/** Matches godot-client's close_event(): a plain Choice waits for one of its choices. */
export function canCloseDialogue(
  dialogue: Pick<DialogueView, 'awaiting_reply' | 'can_cancel' | 'choices' | 'wants_input'>,
): boolean {
  return !dialogue.awaiting_reply || dialogue.can_cancel || (dialogue.choices.length === 0 && !dialogue.wants_input);
}

const EXIT_CHOICE_RE = /^(离开|关闭|取消|退出|再见|告辞|算了|不了|不用了|下次再说|以后再说|改天再来|没事|没什么|没别的事|返回|结束|不买|不看了|随便看看|只是看看|路过)|(离开|关闭对话|结束对话|下次再说|没什么事|告辞|随便看看)$/;

/** Find an explicit leave/close option in a Choice list so ending dialogue exits the server script cleanly. */
export function findExitChoiceIndex(choices: readonly string[]): number {
  for (let i = choices.length - 1; i >= 0; i--) {
    const label = plainText(choices[i]).replace(/^\s*\d+[.、)）]\s*/, '').trim();
    if (EXIT_CHOICE_RE.test(label)) return i;
  }
  return -1;
}

/** Reliably close any dialogue node (informational, Line, Choice, ChoiceTable, Input). */
export function closeDialogue(
  driver: GameDriver,
  dialogue: DialogueView,
  onDismiss?: () => void,
  onDrainLine?: () => void,
): void {
  if (!dialogue.awaiting_reply) {
    driver.act((f) => f.dialogue_close());
    onDismiss?.();
    return;
  }
  if (dialogue.can_cancel) {
    driver.act((f) => f.dialogue_cancel());
    onDismiss?.();
    return;
  }
  if (dialogue.choices.length > 0) {
    const exitIdx = findExitChoiceIndex(dialogue.choices);
    if (exitIdx >= 0) {
      driver.act((f) => f.dialogue_say(exitIdx));
      return;
    }
    driver.act((f) => f.dialogue_close());
    onDismiss?.();
    return;
  }
  if (!dialogue.wants_input) {
    // Plain Line node: server only accepts Continue; World's drain finishes multi-line scripts cleanly.
    onDrainLine?.();
    driver.act((f) => f.dialogue_say(0));
    return;
  }
  onDismiss?.();
}

export function DialogueSheet({
  driver,
  dialogue,
  onClose,
}: {
  driver: GameDriver;
  dialogue: DialogueView;
  onClose: () => void;
}) {
  const [reply, setReply] = useState('');
  const replying = dialogue.awaiting_reply;
  const isLine = replying && dialogue.choices.length === 0 && !dialogue.wants_input;
  return (
    <section class="sheet dialogue" data-sheet="dialogue">
      <header>
        <b>{dialogue.speaker}</b>
        <button class="close" data-action="close-dialogue" aria-label="结束对话" onClick={onClose}>✕</button>
      </header>
      <div class="dialogue-body">
        <p
          class="dialogue-text"
          style={isLine ? { cursor: 'pointer' } : undefined}
          onClick={isLine ? () => driver.act((f) => f.dialogue_say(0)) : undefined}
        >
          <Markup text={dialogue.text} />
        </p>
        {replying && dialogue.choices.map((choice, index) => (
          <button key={index} class="choice" data-choice={index} onClick={() => driver.act((f) => f.dialogue_say(index))}>
            <Markup text={choice} />
          </button>
        ))}
        {replying && dialogue.wants_input && (
          <div class="chat-input" style={{ position: 'static', marginTop: '10px' }}>
            <input name="dialogue-input" value={reply} onInput={(e) => setReply(e.currentTarget.value)} />
            <button class="primary" data-action="dialogue-input" onClick={() => { driver.act((f) => f.dialogue_input(reply)); setReply(''); }}>确定</button>
          </div>
        )}
      </div>
      <div class="dialogue-footer">
        {isLine && (
          <button class="chip on" data-action="dialogue-continue" onClick={() => driver.act((f) => f.dialogue_say(0))}>继续</button>
        )}
        {replying && dialogue.can_cancel ? (
          <button class="chip" data-action="dialogue-cancel" onClick={onClose}>取消</button>
        ) : (
          <button class="chip" data-action="dialogue-end" onClick={onClose}>结束对话</button>
        )}
      </div>
    </section>
  );
}

function ItemRow({ item, actions }: { item: ItemRowView; actions: [string, () => void][] }) {
  return (
    <div class="list row" data-bag-slot={item.slot} style={{ flexDirection: 'row', alignItems: 'center', gap: '10px' }}>
      <span class="slot"><IconCanvas iconKey={`item:${item.icon_id || item.name}`} label={item.name} /></span>
      <span style={{ flex: 1 }}>
        <span class="name">#{item.slot+1} {item.name}</span>
        {item.quantity > 1 && <span class="meta"> ×{item.quantity}</span>}
        <span class="meta" style={{ display: 'block' }}>{item.detail.slice(0, 2).join(' · ')}</span>
      </span>
      {actions.map(([label, run]) => (
        <button key={label} class="chip" onClick={run}>{label}</button>
      ))}
    </div>
  );
}

export function BagSheet({ driver, sheet, scene, extras, onClose }: { driver: GameDriver; sheet: SheetView; scene?: SceneView; extras?: ExtrasData | null; onClose: () => void }) {
  const [expanded, setExpanded] = useState<number | null>(null);
  const {visible,controls} = useItemPages(sheet.bag,BAG_CAPACITY);
  const free = firstEmptyBagSlot(sheet.bag);
  const [moveTo, setMoveTo] = useState('');
  const [splitQty, setSplitQty] = useState('1');
  const [useQty, setUseQty] = useState('5');
  const [petName, setPetName] = useState('');
  const [stallPrice, setStallPrice] = useState('100');
  const [enchantId, setEnchantId] = useState('breaker');
  const [filterOpen, setFilterOpen] = useState(false);
  const [filterTier, setFilterTier] = useState(1);
  const [filterAffix, setFilterAffix] = useState(0);
  const [filterGold, setFilterGold] = useState(0);
  const [confirmDrop, setConfirmDrop] = useState<{ slot: number; guard: string; label: string; menu: boolean } | null>(null);
  const [confirmRelease, setConfirmRelease] = useState<number | null>(null);
  return (
    <Sheet name="bag" title={`背包 · ${sheet.bag.length}/${BAG_CAPACITY}`} onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class="chip" data-action="sort-bag" onClick={() => { driver.act((f) => f.sort_bag()); setConfirmDrop(null); }}>整理</button>
        <button class="chip on" data-action="recycle-all" onClick={() => driver.act((f) => f.v3_recycle_all())}>一键回收</button>
        <button class={filterOpen ? 'chip on' : 'chip'} data-action="toggle-recycle-rule" onClick={() => setFilterOpen((v) => !v)}>自动回收规则</button>
      </div>
      {filterOpen && (
        <div class="quest" data-recycle-rule style={{ marginBottom: '8px' }}>
          <header><b>自动回收规则</b><button class="chip on" data-action="recycle-all-card" onClick={() => driver.act((f) => f.v3_recycle_all())}>一键回收</button></header>
          <div class="choices">
            <select aria-label="最低保留品质" value={filterTier} onChange={(e) => setFilterTier(Number(e.currentTarget.value))}>
              {['凡器', '法器', '宝器', '仙器', '神器'].map((l, i) => <option key={l} value={i}>最低{l}</option>)}
            </select>
            <input class="chip" style={{ width: '74px' }} inputMode="numeric" placeholder="词条数" aria-label="最低词条数" value={filterAffix} onInput={(e) => setFilterAffix(Number(e.currentTarget.value) || 0)} />
            <input class="chip" style={{ width: '74px' }} inputMode="numeric" placeholder="金词条" aria-label="最低金词条数" value={filterGold} onInput={(e) => setFilterGold(Number(e.currentTarget.value) || 0)} />
            <button class="chip" data-action="save-filter-simple" onClick={() => driver.act((f) => f.v3_update_filter(filterTier, filterAffix, filterGold))}>保存简规则</button>
            <button class="chip on" data-action="save-filter-rule" onClick={() => driver.act((f) => f.v3_update_filter_rule(true, 1, 0b100000 | (((1 << (5 - Math.min(4, filterTier))) - 1) << Math.min(4, filterTier)), 0, 0, filterAffix, filterGold, 0, false, false, true, true))}>全规则保存</button>
          </div>
        </div>
      )}
      {sheet.bag.length === 0 && <p class="meta">背包是空的</p>}
      {controls}
      {visible.map((item) => {
        const actions: [string, () => void][] = [];
        if (item.usable) actions.push(['使用', () => driver.act((f) => f.use_item(item.slot))]);
        if (item.equippable) actions.push(['装备', () => driver.act((f) => f.equip_item(item.slot))]);
        actions.push([expanded === item.slot ? '收起' : '更多', () => { setExpanded(expanded === item.slot ? null : item.slot); setConfirmDrop(null); }]);
        return (
          <div key={item.slot}>
            <ItemRow item={item} actions={actions} />
            {expanded === item.slot && (
              <div style={{ margin: '4px 0 8px 10px' }} data-bag-more={item.slot}>
                {item.detail.length > 0 && (
                  <div class="quest" style={{ marginBottom: '6px' }}>
                    {item.detail.map((line, i) => <p key={i} class="meta">{line}</p>)}
                  </div>
                )}
                <div class="choices">
                  <input class="chip" style={{ width: '74px' }} inputMode="numeric" placeholder="1–1000" aria-label="目标格号（1至1000）" value={moveTo} onInput={(e) => setMoveTo(e.currentTarget.value.replace(/\D/g, ''))} />
                  <button class="chip" data-action="move-item" disabled={Number(moveTo)<1 || Number(moveTo)>BAG_CAPACITY} onClick={() => { driver.act((f) => f.move_item(item.slot, Number(moveTo)-1)); setMoveTo(''); }}>移动</button>
                  {item.quantity > 1 && (
                    <>
                      <input class="chip" style={{ width: '64px' }} inputMode="numeric" placeholder="数量" value={splitQty} onInput={(e) => setSplitQty(e.currentTarget.value.replace(/\D/g, ''))} />
                      <button class="chip" data-action="split-item" onClick={() => driver.act((f) => f.split_item(item.slot, Math.max(1, Number(splitQty) || 1)))}>拆分</button>
                    </>
                  )}
                  {item.usable && item.quantity > 1 && (
                    <>
                      <input class="chip" style={{ width: '64px' }} inputMode="numeric" placeholder="批量" value={useQty} onInput={(e) => setUseQty(e.currentTarget.value.replace(/\D/g, ''))} />
                      <button class="chip" data-action="use-batch" onClick={() => driver.act((f) => f.use_bag_items(item.slot, Math.max(1, Number(useQty) || 1)))}>批量用</button>
                    </>
                  )}
                  {item.usable && [0, 1, 2, 3, 4].map((q) => (
                    <button key={q} class="chip" data-action={`to-quick-${q}`} onClick={() => driver.act((f) => f.move_bag_to_quick(item.slot, q))}>快捷{q + 1}</button>
                  ))}
                  <button class="chip" onClick={() => driver.act((f) => f.item_command(1, 1, item.slot, ''))}>绑定</button>
                  <button class="chip" onClick={() => driver.act((f) => f.item_command(3, 1, item.slot, ''))}>锁定</button>
                  <button class="chip" onClick={() => driver.act((f) => f.item_command(4, 1, item.slot, ''))}>解锁</button>
                  <input class="chip" style={{ width: '74px' }} inputMode="numeric" placeholder="摊价" value={stallPrice} onInput={(e) => setStallPrice(e.currentTarget.value.replace(/\D/g, ''))} />
                  <button class="chip" onClick={() => driver.act((f) => f.vending_stage_bag(item.slot, Math.max(1, Number(stallPrice) || 1)))}>上架</button>
                  {item.equippable && (
                    <button class="chip" data-action="recycle-slot" onClick={() => driver.act((f) => f.v3_recycle_bag_slot(item.slot))}>回收</button>
                  )}
                  {item.equippable && extras && extras.v3.enchants.length > 0 && (
                    <>
                      <select value={enchantId} onChange={(e) => setEnchantId(e.currentTarget.value)}>
                        {extras.v3.enchants.map((en) => <option key={en.id} value={en.id}>{en.title}</option>)}
                      </select>
                      <button class="chip" onClick={() => driver.act((f) => f.v3_enchant_ordinary(enchantId, false, item.slot))}>附魔</button>
                    </>
                  )}
                  <input class="chip" style={{ width: '88px' }} placeholder="宠物新名" value={petName} onInput={(e) => setPetName(e.currentTarget.value)} />
                  <button class="chip" disabled={!petName.trim()} onClick={() => { driver.act((f) => f.item_command(2, 1, item.slot, petName.trim())); setPetName(''); }}>改宠名</button>
                  {confirmRelease === item.slot ? (
                    <button class="chip" style={{ borderColor: 'var(--danger)', color: 'var(--danger)' }} onClick={() => { driver.act((f) => f.item_command(5, 1, item.slot, '')); setConfirmRelease(null); }}>确认放生</button>
                  ) : (
                    <button class="chip" onClick={() => setConfirmRelease(item.slot)}>放生</button>
                  )}
                  {confirmDrop?.slot === item.slot ? (
                    <>
                      {confirmDrop.guard !== item.discard_guard ? (
                        <span role="alert">物品已变化，请取消后重新确认。</span>
                      ) : (
                        <>
                          <span role="alert">{confirmDrop.label} 将整组永久删除，不会落地。</span>
                          <button class="chip" style={{color:'var(--danger)'}} data-action="drop-confirm" onClick={() => {
                            driver.act(f => f.discard_item(confirmDrop.slot, confirmDrop.guard, confirmDrop.menu));
                            setConfirmDrop(null);
                            setExpanded(null);
                          }}>确认{confirmDrop.menu ? '销毁' : '丢弃'}</button>
                        </>
                      )}
                      <button class="chip" onClick={() => setConfirmDrop(null)}>取消</button>
                    </>
                  ) : !item.discard_guard || item.discard_guard === '0' ? (
                    <span class="meta">物品信息未同步，请刷新后重新登录。</span>
                  ) : (
                    [false, true].map(menu => (
                      <button class="chip" key={String(menu)} style={{color:'var(--danger)'}} data-action={menu ? 'destroy-item' : 'drop-item'}
                        onClick={() => setConfirmDrop({ slot:item.slot, guard:item.discard_guard, label:item.name + '×' + item.quantity, menu })}>
                        {menu ? '销毁' : '丢弃'}
                      </button>
                    ))
                  )}
                </div>
              </div>
            )}
          </div>
        );
      })}
      {scene && scene.quick_items.some((q) => q.name) && (
        <div class="quest" style={{ marginTop: '10px' }} data-quick-items-manage>
          <p class="meta"><b>快捷物品栏（取出回背包）</b></p>
          <div class="choices">
            {scene.quick_items.filter((q) => q.name).map((q) => {
              return (
                <button key={q.slot} class="chip" data-action="quick-to-bag" disabled={free===null} onClick={() => free!==null && driver.act((f) => f.move_quick_to_bag(q.slot, free))}>
                  {q.slot + 1}: {q.name} ✕
                </button>
              );
            })}
          </div>
        </div>
      )}
    </Sheet>
  );
}

const PK_MODES: ReadonlyArray<[number, string]> = [[0, '和平'], [1, '切磋'], [2, '仇杀']];

export function CharacterSheet({ driver, sheet, scene, extras, targetId = '', onClose }: { driver: GameDriver; sheet: SheetView; scene?: SceneView; extras?: ExtrasData | null; targetId?: string; onClose: () => void }) {
  return (
    <Sheet name="character" title={`${sheet.name} · ${sheet.profession} · ${sheet.level}级`} onClose={onClose}>
      {scene && <StatPoints driver={driver} scene={scene} />}
      <div class="quest" data-pk-panel>
        <header>
          <b>PK 模式：{sheet.pk_mode_label}</b>
          <span class="meta">{sheet.pk_tier} ({sheet.pk_value})</span>
        </header>
        <div class="choices">
          {PK_MODES.map(([mode, label]) => (
            <button key={mode} class={sheet.pk_mode === mode ? 'chip on' : 'chip'} data-pk-mode={mode} onClick={() => driver.act((f) => f.set_pk_mode(mode))}>
              {label}
            </button>
          ))}
        </div>
        {sheet.logout_countdown > 0 && (
          <button class="chip" style={{ marginTop: '6px' }} data-action="cancel-logout" onClick={() => driver.act((f) => f.cancel_logout())}>
            取消退出（{sheet.logout_countdown}s）
          </button>
        )}
      </div>
      <dl style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '4px 12px', margin: 0 }}>
        {sheet.attributes.map((row) => (
          <div key={row.label} style={{ display: 'flex', justifyContent: 'space-between' }}>
            <dt class="meta">{row.label}</dt>
            <dd style={{ margin: 0 }}>{row.value}</dd>
          </div>
        ))}
        {extras?.char_meta.filter((row) => !sheet.attributes.some((a) => a.label === row.label)).map((row) => (
          <div key={row.label} style={{ display: 'flex', justifyContent: 'space-between' }}>
            <dt class="meta">{row.label}</dt>
            <dd style={{ margin: 0 }}>{row.value}</dd>
          </div>
        ))}
      </dl>
      <div class="quest" style={{ marginTop: '8px' }}>
        <header><b>头像（当前 #{extras?.portrait ?? 0}）</b></header>
        <div class="choices">
          {[0, 1, 2, 3, 4, 5, 6, 7].map((idx) => (
            <button key={idx} class={extras?.portrait === idx ? 'chip on' : 'chip'} data-portrait={idx} onClick={() => driver.act((f) => f.set_portrait(idx))}>
              {idx}
            </button>
          ))}
        </div>
        {scene && (
          <div class="choices" style={{ marginTop: '6px' }}>
            <button class="chip" disabled={!targetId} onClick={() => driver.act((f) => f.companion_cmd(0, targetId, 0, 0))}>宠攻目标</button>
            <button class="chip" onClick={() => driver.act((f) => f.companion_cmd(1, '', Math.max(32, Math.floor(scene.player.x / 64) * 64 + 32), Math.max(16, Math.floor(scene.player.y / 32) * 32 + 16)))}>宠物召回</button>
          </div>
        )}
      </div>
      <h3 class="meta">装备</h3>
      {sheet.equipment.map((item) => (
        <ItemRow key={item.slot} item={item} actions={[['卸下', () => driver.act((f) => f.unequip_item(item.slot))]]} />
      ))}
      <div class="choices" style={{ marginTop: '12px' }}>
        <button class="chip" data-action="back-char-select" onClick={() => driver.switchCharacter()}>切换角色</button>
        <button class="chip" data-action="logout" onClick={() => driver.logoutAndClearAuto()}>退出登录</button>
      </div>
    </Sheet>
  );
}

const CHANNELS = ['世界', '区域', '附近', '队伍', '帮派', '私聊'];

export function ChatInput({ level = 0, setLevel = () => {}, driver, initialChannel = 2, initialTo = '', onClose }: { driver: GameDriver; level?: number; setLevel?: (n:number) => void; initialChannel?: number; initialTo?: string; onClose: () => void }) {
  const [drafts, setDrafts] = useState<Record<string,string>>({});
  const [channel, setChannel] = useState(initialChannel);
  const [to, setTo] = useState(initialTo);
  const draftKey = channel === 5 ? 'private:' + to.trim() : String(channel);
  const text = drafts[draftKey] ?? '';
  const setText = (next: string) => setDrafts(old => ({...old, [draftKey]:next}));
  useEffect(() => setChannel(initialChannel), [initialChannel]);
  useEffect(() => { if (initialTo) setTo(initialTo); }, [initialTo]);
  const field = useRef<HTMLInputElement>(null);
  // Mounting does not honour `autofocus`; focus so the soft keyboard opens.
  useEffect(() => field.current?.focus(), []);
  const send = () => {
    if (!text.trim()) return;
    if (channel === 5 && !to.trim()) {
      localNotice('请输入私聊对象');
      return;
    }
    driver.act((f) => f.send_chat(channel, text, channel === 5 ? to.trim() : ''));
    setText('');
  };
  return (
    <form class="chat-input" data-hud="chat-input" onSubmit={(e) => { e.preventDefault(); send(); }}>
      <button type="button" class="chip" onClick={() => setChannel((channel + 1) % CHANNELS.length)}>{CHANNELS[channel]}</button>
      <button type="button" aria-label="系统消息显示" class="chip" onClick={() => setLevel((level+1)%3)}>{['全部','精简','重要'][level]}</button>
      {channel === 5 && (
        <input style={{ maxWidth: '108px', flex: 'none' }} name="chat-to" placeholder="对象" value={to} onInput={(e) => setTo(e.currentTarget.value)} />
      )}
      <input ref={field} name="chat" value={text} enterkeyhint="send" onInput={(e) => setText(e.currentTarget.value)} onBlur={(e) => !e.currentTarget.form?.contains(e.relatedTarget as Node | null) && !text && !to && onClose()} />
      <button class="primary" type="submit">发送</button>
    </form>
  );
}
