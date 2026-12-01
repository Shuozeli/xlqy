// 对话 on the touch HUD: which NPC it names, how ⇄ steps through them, and
// what a press does.
import { render } from 'preact';
import { act } from 'preact/test-utils';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import type { SceneView } from '../../src/generated/facade/xlqy_web_facade.js';
import { TalkButton, chooseTalkTarget, nextTalkTarget, talkTargets } from '../../src/ui/world/Talk';
import { fakeDriver } from './fake_driver';

let root: HTMLDivElement;
beforeEach(() => {
  root = document.createElement('div');
  document.body.appendChild(root);
});
afterEach(() => {
  render(null, root);
  root.remove();
});
const mount = (node: preact.ComponentChild) => act(() => render(node, root));
const pointerDown = (selector: string) => {
  const el = root.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`no element ${selector}`);
  act(() => {
    el.dispatchEvent(new Event('pointerdown', { bubbles: true, cancelable: true }));
  });
};

function entity(id: string, name: string, x: number, y: number, over: Record<string, unknown> = {}) {
  return { id, name, x, y, tap: 'talk', hp: 0, hp_max: 0, task_mark: '', kind: 'npc', ...over };
}

/** A hero at (1000, 1000) among NPCs, a monster and a far NPC. */
function scene(): SceneView {
  return {
    player: { x: 1000, y: 1000 },
    entities: [
      entity('npc/far', '远处的人', 3000, 1000),
      entity('npc/b', '天一居士', 1200, 1000),
      entity('npc/a', '新手指导员', 1080, 1000, { task_mark: '？' }),
      entity('enemy/1', '山鸡', 1010, 1000, { tap: 'attack', hp: 84, hp_max: 84, kind: 'enemy' }),
    ],
  } as unknown as SceneView;
}

describe('对话 targets', () => {
  it('offers the talkable NPCs in reach, nearest first', () => {
    // Arrange
    const view = scene();

    // Act
    const targets = talkTargets(view);

    // Assert: the monster and the far NPC are not offered.
    expect(targets.map((t) => t.id)).toEqual(['npc/a', 'npc/b']);
    expect(targets[0].mark).toBe('？');
  });

  it('keeps the chosen NPC while it is in reach, else takes the nearest', () => {
    // Arrange
    const targets = talkTargets(scene());

    // Act
    const kept = chooseTalkTarget(targets, 'npc/b');
    const gone = chooseTalkTarget(targets, 'npc/far');
    const none = chooseTalkTarget([], 'npc/b');

    // Assert
    expect(kept).toBe('npc/b');
    expect(gone).toBe('npc/a');
    expect(none).toBe('');
  });

  it('steps to the next NPC by distance and wraps round', () => {
    // Arrange
    const targets = talkTargets(scene());

    // Act
    const order = [nextTalkTarget(targets, 'npc/a'), nextTalkTarget(targets, 'npc/b')];

    // Assert
    expect(order).toEqual(['npc/b', 'npc/a']);
  });
});

describe('对话 button', () => {
  it('names the chosen NPC and talks to it on a press', () => {
    // Arrange
    const { driver, calls } = fakeDriver();
    const targets = talkTargets(scene());
    mount(<TalkButton driver={driver} targets={targets} chosen="npc/a" onChoose={() => {}} />);

    // Act
    pointerDown('[data-action="talk"]');

    // Assert
    expect(root.querySelector('[data-action="talk"]')?.textContent).toBe('对话？新手指导员');
    expect(calls).toEqual(['tap_entity("npc/a")']);
  });

  it('⇄ chooses the next NPC', () => {
    // Arrange
    const { driver } = fakeDriver();
    const targets = talkTargets(scene());
    const chosen: string[] = [];
    mount(<TalkButton driver={driver} targets={targets} chosen="npc/a" onChoose={(id) => chosen.push(id)} />);

    // Act
    pointerDown('[data-action="talk-next"]');

    // Assert
    expect(chosen).toEqual(['npc/b']);
  });

  it('is hidden with no NPC in reach, and shows no ⇄ for a single one', () => {
    // Arrange
    const { driver } = fakeDriver();
    const one = talkTargets(scene()).slice(0, 1);

    // Act
    mount(<TalkButton driver={driver} targets={[]} chosen="" onChoose={() => {}} />);
    const empty = root.querySelector('[data-hud="talk"]');
    mount(<TalkButton driver={driver} targets={one} chosen="npc/a" onChoose={() => {}} />);

    // Assert
    expect(empty).toBeNull();
    expect(root.querySelector('[data-action="talk-next"]')).toBeNull();
  });
});
