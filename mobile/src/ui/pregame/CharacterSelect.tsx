import type { AppView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';

export function CharacterSelect({ driver, view }: { driver: GameDriver; view: AppView }) {
  return (
    <main class="screen pregame" data-screen="character-select">
      <h1 class="title small">选择角色</h1>
      <ul class="card list">
        {view.characters.map((row, index) => (
          <li key={row.name}>
            <button
              class={index === view.selected ? 'row selected' : 'row'}
              data-character={row.name}
              onClick={() => driver.act((f) => f.select_character(index))}
            >
              <span class="name">{row.name}</span>
              <span class="meta">
                {row.archetype} · {row.level}级 · {row.map}
              </span>
            </button>
          </li>
        ))}
        {view.characters.length === 0 && <li class="empty">还没有角色</li>}
      </ul>
      {view.status && <p class="status" role="status">{view.status}</p>}
      <div class="actions">
        <button class="primary" data-action="enter" disabled={view.characters.length === 0} onClick={() => driver.act((f) => f.enter_game())}>
          进入游戏
        </button>
        {view.can_create_character && (
          <button class="ghost" data-action="create" onClick={() => driver.act((f) => f.open_character_create())}>
            创建角色
          </button>
        )}
        <button class="ghost" data-action="logout" onClick={() => driver.act((f) => f.logout())}>
          返回
        </button>
      </div>
    </main>
  );
}
