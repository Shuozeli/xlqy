import { useEffect, useState } from 'preact/hooks';
import type { PlayView, SceneView } from '../../generated/facade/xlqy_web_facade.js';
import type { ExtrasData, GameDriver } from '../../app/driver';
import { MapOverview } from './Minimap';
import { canCloseDialogue, Sheet } from './Sheets';

export type MapTab = 'overview' | 'npcs' | 'portals' | 'world' | 'guide';

/** 地图: interactive full map overview, this map's NPCs and portals, and NPCs on other maps. */
export function MapSheet({
  driver,
  play,
  scene,
  initialTab = 'overview',
  onClose,
}: {
  driver: GameDriver;
  play: PlayView;
  scene?: SceneView;
  initialTab?: MapTab;
  onClose: () => void;
}) {
  const nav = play.navigation;
  const [tab, setTab] = useState<MapTab>(initialTab);
  useEffect(() => setTab(initialTab), [initialTab]);
  const [filter, setFilter] = useState('');
  const go = (fn: () => void) => {
    fn();
    onClose();
  };
  const match = (name: string) => !filter || name.includes(filter);
  return (
    <Sheet name="map" title={`地图 · ${nav.map}`} onClose={onClose}>
      <div class="choices" style={{ marginBottom: '8px' }}>
        <button class={tab === 'overview' ? 'chip on' : 'chip'} data-tab="overview" onClick={() => setTab('overview')}>总览</button>
        <button class={tab === 'npcs' ? 'chip on' : 'chip'} data-tab="npcs" onClick={() => setTab('npcs')}>本图人物 {nav.map_npcs.length}</button>
        <button class={tab === 'portals' ? 'chip on' : 'chip'} data-tab="portals" onClick={() => setTab('portals')}>传送点 {nav.portals.length}</button>
        <button class={tab === 'world' ? 'chip on' : 'chip'} data-tab="world" onClick={() => setTab('world')}>其他地图</button>
        <button class={tab === 'guide' ? 'chip on' : 'chip'} onClick={() => { setTab('guide'); driver.act(f => f.refresh_guide()); }}>挂机推荐</button>
      </div>
      {tab === 'guide' && <>
        {!nav.guide.length && <p class="meta">暂未收到推荐，请稍后重试。</p>}
        {nav.guide.map(row => <article class="quest" key={row.name}>
          <b>{row.label}</b><p class="meta">推荐战力 {row.range}</p>
          {row.selectable && <button class="chip" onClick={() => {
            if (window.confirm('使用土地卷轴前往「' + row.label + '」？')) go(() => driver.act(f => f.land_travel(row.name)));
          }}>使用土地卷轴</button>}
        </article>)}
      </>}
      {nav.status && <p class="meta" data-nav-status>{nav.status}</p>}
      {nav.active && <button class="chip" data-action="stop-travel" onClick={() => driver.act((f) => f.stop_travel())}>停止寻路</button>}
      {tab === 'overview' && scene && <MapOverview driver={driver} scene={scene} play={play} />}
      {(tab === 'npcs' || tab === 'world') && <input class="chip" style={{ width: '100%', margin: '8px 0' }} name="map-filter" placeholder="搜索名字" value={filter} onInput={(e) => setFilter(e.currentTarget.value)} />}
      {tab === 'npcs' && nav.map_npcs.map((npc, i) => match(npc.name) && (
        <div key={i} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }} data-map-npc={npc.name}>
          <span style={{ flex: 1 }}><span class="name">{npc.mark ? `${npc.mark} ` : ''}{npc.name}</span><span class="meta"> （{npc.where_text}）</span></span>
          <button class="chip" data-action="go-npc" onClick={() => go(() => driver.act((f) => {
            if (play.dialogue && canCloseDialogue(play.dialogue)) f.dialogue_close();
            f.travel_to_map_npc(i, true);
          }))}>前往</button>
        </div>
      ))}
      {tab === 'portals' && nav.portals.map((portal, i) => (
        <div key={i} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }} data-portal={portal.name}>
          <span style={{ flex: 1 }} class="name">{portal.name}<span class="meta"> （{portal.where_text}）</span></span>
          <button class="chip" data-action="go-portal" onClick={() => go(() => driver.act((f) => f.travel_to_portal(i)))}>前往</button>
        </div>
      ))}
      {tab === 'world' && (
        <>
          <select style={{ width: '100%', height: '38px' }} data-action="browse-map" value={nav.browse_map} onChange={(e) => driver.act((f) => f.browse_map(e.currentTarget.value))}>
            <option value="">选择地图…</option>
            {nav.maps.map((m) => <option key={m} value={m}>{m}</option>)}
          </select>
          {nav.browse_map && !nav.browse_loaded && <p class="meta">读取中…</p>}
          {nav.browse_npcs.map((npc, i) => match(npc.name) && (
            <div key={i} class="list row" style={{ flexDirection: 'row', alignItems: 'center', gap: '8px', marginTop: '6px' }}>
              <span style={{ flex: 1 }} class="name">{npc.name}<span class="meta"> （{npc.where_text}）</span></span>
              <button class="chip" data-action="go-browse-npc" onClick={() => go(() => driver.act((f) => f.travel_to_browse_npc(i, true)))}>前往</button>
            </div>
          ))}
        </>
      )}
    </Sheet>
  );
}

/** 说明: what every on-screen control does. */
export const HELP: ReadonlyArray<[string, string]> = [
  ['左上状态卡', '等级、名字、生命(红)/法力(蓝)/经验(黄)；点一下打开「角色」'],
  ['顶部地图条', '当前地图和坐标；点一下打开「地图」：本图人物、传送点、其他地图，一键前往'],
  ['任务追踪', '当前任务和相关人物；点人名自动寻路并对话，点任务名打开「任务」'],
  ['右侧：背包', '查看物品；「使用」「装备」，点「更多」可移动/拆分/放快捷栏/丢弃；「整理」排序'],
  ['右侧：角色', '属性、加点、PK 模式切换、身上装备卸下、切换角色/退出登录'],
  ['右侧：技能', '已学技能：「升级」提升等级，「放入」放进快捷栏 F1–F10'],
  ['右侧：任务', '「当前任务」和「可接任务」，每条都有「前往」'],
  ['右侧：挂机', '「自动战斗」开关、完整挂机设置（技能/吃药/打坐/逃跑/过滤/效率/喊话）和离线挂机'],
  ['右侧：社交', '好友、队伍、帮派管理、附近玩家与面对面交易'],
  ['右侧：工坊', '合成栏、装备回收、宝石镶嵌、装备洗练、装备升级/神器锻造'],
  ['右侧：邮箱', '读信、领取附件、一键领取、删除已读'],
  ['右侧：福利', '今日/周活跃宝箱、签到日历、赛季奖励、成就、活动大使入口'],
  ['右侧：日志', '角色事件日志，支持分类筛选与翻页'],
  ['右侧：排行', '等级、元神、好感、杀手、帮派五大排行榜'],
  ['右侧：摆摊', '我的摊位管理、广告词、上架改价、逛摊与留言板'],
  ['右侧：3.0', '天时看板、战力、土地卷轴、秘境/通天塔、天兽令、称号、3.0背包、滤鼎/炼丹'],
  ['右侧：聊天', '支持世界/区域/附近/队伍/帮派/私聊频道'],
  ['左下摇杆', '按住拖动跑动，松手停下'],
  ['点地面', '走到那里；点 NPC 对话，点怪物攻击，点掉落物拾取'],
  ['右下「施放」', '对当前目标（没有目标时对自己脚下）放选中的快捷技能'],
  ['施放旁：攻击 / 坐骑 / 打坐', '普通攻击当前目标；上下坐骑；打坐调息'],
  ['技能栏 F1–F10', '点一下选中，「施放」放这个技能'],
  ['物品栏 1–5', '点一下使用快捷栏里的药品等物品'],
  ['电脑键盘（同端游）', '点地面/方向键移动，空格拾取，Q 上下坐骑，Z 打坐，G 藏珍阁，F1–F10 技能，1–5 物品，Alt+1–6 聊天频道，A 角色，E 背包，S 技能，T 任务，Y 可接任务，F 好友，D 队伍，P 帮派，W/R 附近与交易，B 摆摊，L 工坊，J 日志，M/N 地图与NPC，K 挂机设置，Ctrl+K 开关挂机，V/回车聊天，H/O 帮助，Esc 关闭'],
  ['语言与反馈', '本页底部可切换中英文、提交问题反馈'],
];

export function HelpSheet({ driver, extras, onClose }: { driver?: GameDriver; extras?: ExtrasData | null; onClose: () => void }) {
  const [fb, setFb] = useState('');
  return (
    <Sheet name="help" title="说明 / 反馈" onClose={onClose}>
      {driver && (
        <div class="quest" style={{ marginBottom: '10px' }}>
          <header><b>语言与反馈</b></header>
          <div class="choices" style={{ marginBottom: '6px' }}>
            <button class="chip" data-action="locale-zh" onClick={() => driver.act((f) => f.set_locale('zh'))}>中文</button>
            <button class="chip" data-action="locale-en" onClick={() => driver.act((f) => f.set_locale('en'))}>English</button>
          </div>
          <div class="choices">
            <input class="chip" style={{ flex: 1 }} name="feedback" maxLength={500} placeholder="提交建议或问题（1–500字）" value={fb} onInput={(e) => setFb(e.currentTarget.value)} />
            <button class="chip on" data-action="feedback-send" onClick={() => { if (fb.trim()) { driver.act((f) => f.feedback_send(fb.trim())); setFb(''); } }}>提交</button>
          </div>
          {extras?.feedback_answer && <p class="meta" data-feedback-answer>{extras.feedback_answer}</p>}
        </div>
      )}
      {HELP.map(([what, how]) => (
        <p key={what} style={{ margin: '0 0 8px' }}><b style={{ color: 'var(--gold)' }}>{what}</b><br /><span class="meta">{how}</span></p>
      ))}
    </Sheet>
  );
}
