import type { AppView, ChoiceView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';

function Choices({ items, value, pick, name }: { items: ChoiceView[]; value: number; pick: (v: number) => void; name: string }) {
  return (
    <div class="choices" role="radiogroup" data-choices={name}>
      {items.map((item) => (
        <button
          key={item.value}
          role="radio"
          aria-checked={item.value === value}
          class={item.value === value ? 'chip on' : 'chip'}
          onClick={() => pick(item.value)}
        >
          {item.label}
        </button>
      ))}
    </div>
  );
}

export function CharacterCreate({ driver, view }: { driver: GameDriver; view: AppView }) {
  const create = view.create;
  if (!create) return null;
  const description = create.professions.find((p) => p.value === create.profession)?.description ?? '';
  return (
    <main class="screen pregame" data-screen="character-create">
      <h1 class="title small">创建角色</h1>
      <div class="card form">
        <label>
          名字
          <input name="character-name" value={create.name} onInput={(e) => driver.act((f) => f.edit_character_name(e.currentTarget.value))} />
        </label>
        <p class="hint">
          {create.name_bytes}/{create.name_max_bytes} 字节（至少 {create.name_min_bytes}）
        </p>
        <Choices name="profession" items={create.professions} value={create.profession} pick={(v) => driver.act((f) => f.choose_profession(v))} />
        {description && <p class="hint">{description}</p>}
        <Choices name="gender" items={create.genders} value={create.gender} pick={(v) => driver.act((f) => f.choose_gender(v))} />
        {view.status && <p class="status" role="status">{view.status}</p>}
        <button class="primary" data-action="create-submit" onClick={() => driver.act((f) => f.submit_character_create())}>
          创建
        </button>
        <button class="ghost" data-action="create-back" onClick={() => driver.act((f) => f.back_to_character_select())}>
          返回
        </button>
      </div>
    </main>
  );
}
