// Small World HUD pieces, split out of World.tsx so they also render in
// isolation (review/screens.tsx).
import type { GameDriver } from '../../app/driver';

/** The last five chat lines over the world, newest at the bottom. */
export function ChatStrip({ chat, onOpen }: { chat: string[]; onOpen?: () => void }) {
  return (
    <div class="chat-strip" data-hud="chat-log" role={onOpen ? 'button' : undefined} onClick={onOpen}>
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
