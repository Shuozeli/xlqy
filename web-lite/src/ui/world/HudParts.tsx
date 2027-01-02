// Small World HUD pieces, split out of World.tsx so they also render in
// isolation (review/screens.tsx).
import type { GameDriver } from '../../app/driver';

export type MenuKey = 'bag' | 'character' | 'skills' | 'tasks' | 'afk' | 'social' | 'workshop' | 'mailbox' | 'welfare' | 'log' | 'ranking' | 'vending' | 'v3' | 'chat' | 'help';

/** Right-hand menu column; `afkOn` lights 挂机 while running, `mailBadge` highlights unread/unclaimed mail. */
export function MenuColumn({
  afkOn,
  mailBadge = false,
  onMenu,
}: {
  afkOn: boolean;
  mailBadge?: boolean;
  onMenu: (key: MenuKey) => void;
}) {
  return (
    <nav class="menu-col" data-hud="menu">
      <button data-menu="bag" onClick={() => onMenu('bag')}>背包</button>
      <button data-menu="character" onClick={() => onMenu('character')}>角色</button>
      <button data-menu="skills" onClick={() => onMenu('skills')}>技能</button>
      <button data-menu="tasks" onClick={() => onMenu('tasks')}>任务</button>
      <button data-menu="afk" class={afkOn ? 'on' : ''} onClick={() => onMenu('afk')}>挂机</button>
      <button data-menu="social" onClick={() => onMenu('social')}>社交</button>
      <button data-menu="workshop" onClick={() => onMenu('workshop')}>工坊</button>
      <button data-menu="mailbox" class={mailBadge ? 'on' : ''} onClick={() => onMenu('mailbox')}>邮箱</button>
      <button data-menu="welfare" onClick={() => onMenu('welfare')}>福利</button>
      <button data-menu="log" onClick={() => onMenu('log')}>日志</button>
      <button data-menu="ranking" onClick={() => onMenu('ranking')}>排行</button>
      <button data-menu="vending" onClick={() => onMenu('vending')}>摆摊</button>
      <button data-menu="v3" onClick={() => onMenu('v3')}>3.0</button>
      <button data-menu="chat" onClick={() => onMenu('chat')}>聊天</button>
      <button data-menu="help" class="menu-help" aria-label="按钮说明" onClick={() => onMenu('help')}>？</button>
    </nav>
  );
}

/** The last five chat lines over the world, newest at the bottom. */
export function ChatStrip({ chat }: { chat: string[] }) {
  return (
    <div class="chat-strip" data-hud="chat-log">
      {chat.slice(-5).reverse().map((line, i) => <div key={i}>{line}</div>)}
    </div>
  );
}

export function ReviveSheet({ driver }: { driver: GameDriver }) {
  return (
    <section class="sheet" data-sheet="revive">
      <header><b>你已阵亡</b></header>
      <button class="primary" data-action="revive" onClick={() => driver.act((f) => f.revive(0))}>回城复活</button>
    </section>
  );
}
