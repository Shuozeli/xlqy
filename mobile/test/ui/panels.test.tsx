// M3 HUD menu and panels (docs/mobile-redesign.md §6.3-§6.4): every menu
// button opens its panel, the quick-bar editor binds the chosen F-key, back
// closes the top sheet first, and items and skills show the original icons.

import { render } from 'preact';
import { act } from 'preact/test-utils';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { BagEquipPanel } from '../../src/panels/BagEquipPanel';
import { CharacterSkillsPanel } from '../../src/panels/CharacterSkillsPanel';
import { QuickItems, expWidth } from '../../src/ui/world/TouchHud';
import { iconPath, skillIconPath } from '../../src/panels/icons';
import {
  MENU,
  MenuBar,
  PanelHost,
  closeTopSheet,
  useBackHandler,
  useThrottledSnapshot,
  type PanelKey,
} from '../../src/ui/world/Panels';
import { fakeDriver, item, skill, snapshot } from './fake_driver';

let root: HTMLDivElement;

beforeEach(() => {
  root = document.createElement('div');
  document.body.appendChild(root);
});

afterEach(() => {
  render(null, root);
  root.remove();
  vi.useRealTimers();
});

const mount = (node: preact.ComponentChild) => act(() => render(node, root));
const click = (selector: string) => {
  const el = root.querySelector<HTMLElement>(selector);
  if (!el) throw new Error(`no element ${selector}`);
  act(() => el.click());
};
const noStatus = () => ({ fps: 60, status: '' });

describe('menu row', () => {
  it('opens each panel by its key', () => {
    // Arrange
    const opened: PanelKey[] = [];
    mount(<MenuBar onOpen={(key) => opened.push(key)} />);

    // Act
    for (const m of MENU) click(`[data-menu="${m.key}"]`);

    // Assert
    expect(opened).toEqual(['bag', 'character', 'tasks', 'social', 'daily', 'mailbox', 'settings']);
    expect([...root.querySelectorAll('[data-menu]')].map((b) => b.textContent)).toEqual(['背包', '角色', '任务', '社交', '日常', '邮箱', '设置']);
  });
});

describe('panel host', () => {
  it('shows the open panel only', () => {
    // Arrange
    const { driver } = fakeDriver();
    const panels: PanelKey[] = ['bag', 'character', 'tasks', 'social', 'map', 'daily', 'mailbox', 'afk', 'settings'];

    // Act
    const shown = panels.map((open) => {
      mount(<PanelHost driver={driver} open={open} onClose={() => {}} readStatus={noStatus} />);
      return [...root.querySelectorAll('[data-panel]')].map((p) => p.getAttribute('data-panel'));
    });

    // Assert
    expect(shown).toEqual(panels.map((key) => [key]));
  });

  it('shows nothing when no panel and no server window is open', () => {
    // Arrange
    const { driver } = fakeDriver();

    // Act
    mount(<PanelHost driver={driver} open={null} onClose={() => {}} readStatus={noStatus} />);

    // Assert
    expect(root.innerHTML).toBe('');
  });

  it('shows a window the server opened (宝石镶嵌) without a menu panel', () => {
    // Arrange
    const { driver } = fakeDriver(snapshot({ scene: { inlay: { open: true, item_name: '', total_stacks: 0, rows: [], gems: [] } } }));

    // Act
    mount(<PanelHost driver={driver} open={null} onClose={() => {}} readStatus={noStatus} />);

    // Assert
    expect(root.querySelector('[data-testid="inlay-modal"]')).not.toBeNull();
  });

  it('closes the panel from its ✕', () => {
    // Arrange
    const { driver } = fakeDriver();
    const onClose = vi.fn();
    mount(<PanelHost driver={driver} open="tasks" onClose={onClose} readStatus={noStatus} />);

    // Act
    click('[data-action="close-panel"]');

    // Assert
    expect(onClose).toHaveBeenCalledOnce();
  });

  it('draws bag and equipment items with their original icons', () => {
    // Arrange
    const { driver } = fakeDriver(snapshot({
      sheet: {
        bag: [item(3, '金创药', { icon_id: '00175D637F51077E', usable: true })],
        equipment: [item(7, '青锋剑', { icon_id: '785020d5d6cab403', equippable: true })],
      },
    }));

    // Act
    mount(<PanelHost driver={driver} open="bag" onClose={() => {}} readStatus={noStatus} />);

    // Assert
    const sources = [...root.querySelectorAll('img.icon')].map((img) => img.getAttribute('src'));
    expect(sources).toContain('/static/icons/items/00175d637f51077e.png');
    expect(sources).toContain('/static/icons/items/785020d5d6cab403.png');
  });
});

describe('quick-bar editor (装配)', () => {
  const learned = () => snapshot({
    scene: {
      skills: [
        skill('儒家/火系/001', '烈焰', { quick_slot: 1 }),
        skill('儒家/火系/002', '炎爆'),
        skill('生活/挖矿', '采矿', { offensive: false, pick_refusal: '此技能无需拿起，在生活技能窗口中可以直接使用' }),
      ],
      quick_skills: ['儒家/火系/001', '', '', '', '', '', '', '', '', ''],
    },
  });

  it('binds the skill to the F-key picked (F3 is slot 2)', () => {
    // Arrange
    const { driver, calls } = fakeDriver(learned());
    mount(<CharacterSkillsPanel driver={driver} snap={driver.snapshot} onClose={() => {}} />);
    click('[data-skill="儒家/火系/002"] [data-action="assign-quick"]');

    // Act
    click('[data-pick-slot="2"]');

    // Assert
    expect(calls).toEqual(['quick_bar_assign("儒家/火系/002", 2)']);
    expect(root.querySelector('[data-slot-picker]')).toBeNull();
  });

  it('shows what each F-key holds in the picker', () => {
    // Arrange
    const { driver } = fakeDriver(learned());
    mount(<CharacterSkillsPanel driver={driver} snap={driver.snapshot} onClose={() => {}} />);

    // Act
    click('[data-skill="儒家/火系/002"] [data-action="assign-quick"]');

    // Assert
    const labels = [...root.querySelectorAll('[data-pick-slot]')].map((b) => b.textContent);
    expect(labels[0]).toBe('F1烈焰');
    expect(labels[1]).toBe('F2空');
    expect(labels).toHaveLength(10);
  });

  it('clears a bound skill with 卸下', () => {
    // Arrange
    const { driver, calls } = fakeDriver(learned());
    mount(<CharacterSkillsPanel driver={driver} snap={driver.snapshot} onClose={() => {}} />);

    // Act
    click('[data-skill="儒家/火系/001"] [data-action="clear-quick"]');

    // Assert
    expect(calls).toEqual(['clear_quick_skill("儒家/火系/001")']);
    expect(root.querySelector('[data-skill="儒家/火系/002"] [data-action="clear-quick"]')).toBeNull();
  });

  it('answers 装配 on a life skill with the skill window notice and sends nothing', () => {
    // Arrange
    const { driver, calls } = fakeDriver(learned());
    const notices: string[] = [];
    const listen = (e: Event) => notices.push((e as CustomEvent<string>).detail);
    window.addEventListener('xlqy-notice', listen);
    mount(<CharacterSkillsPanel driver={driver} snap={driver.snapshot} onClose={() => {}} />);

    // Act
    click('[data-skill="生活/挖矿"] [data-action="assign-quick"]');
    window.removeEventListener('xlqy-notice', listen);

    // Assert
    expect(notices).toEqual(['此技能无需拿起，在生活技能窗口中可以直接使用']);
    expect(calls).toEqual([]);
    expect(root.querySelector('[data-slot-picker]')).toBeNull();
  });
});

describe('upgrade window (装备升级 / 锻造神器)', () => {
  const upgrade = (over: Record<string, unknown> = {}) => ({
    open: true, mode_title: '装备升级', mode_is_forge: false, switch_label: '锻造神器',
    current_name: '霜冥刃', target_name: '古锭刀', gem: '完美升级宝石', gem_count: 5,
    cost_lines: ['升级宝石：完美升级宝石×5（现有6个）', '坐骑材料：坐骑灵羽×20（现有7个）', '金钱：1200（现有5000）', '元神：30（现有100）'],
    confirm_enabled: true, message: '', stats: [], ...over,
  });

  it('lists the cost lines the facade projects', () => {
    // Arrange
    const { driver } = fakeDriver(snapshot({ scene: { upgrade: upgrade() } }));

    // Act
    mount(<PanelHost driver={driver} open={null} onClose={() => {}} readStatus={noStatus} />);

    // Assert
    expect([...root.querySelectorAll('[data-testid="upgrade-cost-line"]')].map((line) => line.textContent)).toEqual([
      '升级宝石：完美升级宝石×5（现有6个）',
      '坐骑材料：坐骑灵羽×20（现有7个）',
      '金钱：1200（现有5000）',
      '元神：30（现有100）',
    ]);
  });

  it('switches to 锻造神器 through the facade', () => {
    // Arrange
    const { driver, calls } = fakeDriver(snapshot({ scene: { upgrade: upgrade() } }));
    mount(<PanelHost driver={driver} open={null} onClose={() => {}} readStatus={noStatus} />);

    // Act
    click('[data-testid="upgrade-switch-mode-btn"]');

    // Assert
    expect(root.querySelector('[data-testid="upgrade-switch-mode-btn"]')?.textContent).toBe('锻造神器');
    expect(calls).toEqual(['upgrade_switch_mode()']);
  });

  it('disables 确定 when the facade says the plan cannot be confirmed', () => {
    // Arrange
    const { driver } = fakeDriver(snapshot({ scene: { upgrade: upgrade({ confirm_enabled: false }) } }));

    // Act
    mount(<PanelHost driver={driver} open={null} onClose={() => {}} readStatus={noStatus} />);

    // Assert
    expect(root.querySelector<HTMLButtonElement>('[data-testid="upgrade-confirm-btn"]')?.disabled).toBe(true);
  });
});

describe('back (Android back / Escape)', () => {
  it('closes an equipment window before the open panel', () => {
    // Arrange
    const { driver, calls } = fakeDriver(snapshot({ scene: { refine: { open: true } } }));
    const closePanel = vi.fn();

    // Act
    const handled = closeTopSheet(driver, 'bag', closePanel);

    // Assert
    expect(handled).toBe(true);
    expect(calls).toEqual(['refine_close()']);
    expect(closePanel).not.toHaveBeenCalled();
  });

  it('closes the open panel before the shop and the dialogue', () => {
    // Arrange
    const { driver, calls } = fakeDriver(snapshot({ play: { shop: { title: '杂货' }, dialogue: { speaker: '掌柜' } } }));
    const closePanel = vi.fn();

    // Act
    const handled = closeTopSheet(driver, 'tasks', closePanel);

    // Assert
    expect(handled).toBe(true);
    expect(closePanel).toHaveBeenCalledOnce();
    expect(calls).toEqual([]);
  });

  it('closes the shop, then the dialogue', () => {
    // Arrange
    const shop = fakeDriver(snapshot({ play: { shop: { title: '杂货' }, dialogue: { speaker: '掌柜' } } }));
    const talk = fakeDriver(snapshot({ play: { dialogue: { speaker: '掌柜' } } }));

    // Act
    closeTopSheet(shop.driver, null, () => {});
    closeTopSheet(talk.driver, null, () => {});

    // Assert
    expect(shop.calls).toEqual(['close_panel()']);
    expect(talk.calls).toEqual(['dialogue_close()']);
  });

  it('reports nothing closed when no sheet is open', () => {
    // Arrange
    const { driver, calls } = fakeDriver();

    // Act
    const handled = closeTopSheet(driver, null, () => {});

    // Assert
    expect(handled).toBe(false);
    expect(calls).toEqual([]);
  });

  it('installs the shell hook while mounted and answers Escape', () => {
    // Arrange
    const handler = vi.fn(() => true);
    function Probe() {
      useBackHandler(handler);
      return null;
    }
    mount(<Probe />);
    const hook = (window as Window & { __xlqyHandleBack?: () => boolean }).__xlqyHandleBack;

    // Act
    const answer = hook?.();
    act(() => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    });
    render(null, root);

    // Assert
    expect(answer).toBe(true);
    expect(handler).toHaveBeenCalledTimes(2);
    expect((window as Window & { __xlqyHandleBack?: () => boolean }).__xlqyHandleBack).toBeUndefined();
  });
});

describe('panel redraw rate', () => {
  it('coalesces facade revisions inside one panel frame', () => {
    // Arrange
    vi.useFakeTimers();
    const fake = fakeDriver(snapshot());
    const seen: number[] = [];
    function Probe() {
      seen.push(useThrottledSnapshot(fake.driver, 100).revision);
      return null;
    }
    mount(<Probe />);
    act(() => fake.publish({ ...snapshot(), revision: 2 }));
    act(() => {
      vi.advanceTimersByTime(1);
    });

    // Act
    act(() => {
      fake.publish({ ...snapshot(), revision: 3 });
      fake.publish({ ...snapshot(), revision: 4 });
      fake.publish({ ...snapshot(), revision: 5 });
    });
    act(() => {
      vi.advanceTimersByTime(100);
    });

    // Assert
    expect(seen).toEqual([1, 2, 5]);
  });
});

describe('icon paths', () => {
  it('maps a 16-hex item icon id to its packaged file, anything else to none', () => {
    // Arrange
    const ids = ['00175D637F51077E', 'item-visual/00175d637f51077e', '', 'abc'];

    // Act
    const paths = ids.map(iconPath);

    // Assert
    expect(paths).toEqual(['/static/icons/items/00175d637f51077e.png', '', '', '']);
  });

  it('finds the icon of a learnable skill by its id', () => {
    // Arrange
    const ids = ['儒家/冰系/001', '怪物/不存在'];

    // Act
    const paths = ids.map(skillIconPath);

    // Assert
    expect(paths[0]).toMatch(/^\/static\/icons\/skills\/[0-9a-f]{16}\.png$/);
    expect(paths[1]).toBe('');
  });
});

describe('quick items', () => {
  const withQuick = (quick: Record<string, unknown>[]) => snapshot({
    sheet: { bag: [item(6, '金创药', { usable: true }), item(7, '青锋剑', { equippable: true })] },
    scene: { quick_items: quick },
  });
  const press = (selector: string) => {
    const el = root.querySelector<HTMLElement>(selector);
    if (!el) throw new Error(`no element ${selector}`);
    act(() => {
      el.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, cancelable: true }));
    });
  };

  it('uses the item of the slot pressed', () => {
    // Arrange
    const { driver, calls } = fakeDriver(withQuick([{ slot: 2, name: '金创药', icon_id: '00175d637f51077e', quantity: 8 }]));
    mount(<QuickItems driver={driver} scene={driver.snapshot.scene!} />);

    // Act
    press('[data-item-slot="2"]');

    // Assert
    expect(calls).toEqual(['use_quick_item(2)']);
    expect(root.querySelector('[data-item-slot="2"] .qty')?.textContent).toBe('8');
    expect(root.querySelectorAll('[data-item-slot]')).toHaveLength(5);
  });

  it('explains an empty slot instead of sending anything', () => {
    // Arrange
    const { driver, calls } = fakeDriver(withQuick([]));
    const notices: string[] = [];
    const listen = (e: Event) => notices.push((e as CustomEvent<string>).detail);
    window.addEventListener('xlqy-notice', listen);
    mount(<QuickItems driver={driver} scene={driver.snapshot.scene!} />);

    // Act
    press('[data-item-slot="0"]');
    window.removeEventListener('xlqy-notice', listen);

    // Assert
    expect(calls).toEqual([]);
    expect(notices).toHaveLength(1);
  });

  it('puts a usable bag item into the first free quick slot', () => {
    // Arrange
    const { driver, calls } = fakeDriver(withQuick([{ slot: 0, name: '回城符', icon_id: '', quantity: 1 }]));
    mount(<BagEquipPanel driver={driver} snap={driver.snapshot} onClose={() => {}} />);
    click('[data-testid="bag-item-金创药"]');

    // Act
    click('[data-action="to-quick"]');

    // Assert
    expect(calls).toEqual(['move_bag_to_quick(6, 1)']);
  });

  it('offers no 快捷栏 for an item that cannot be used', () => {
    // Arrange
    const { driver } = fakeDriver(withQuick([]));
    mount(<BagEquipPanel driver={driver} snap={driver.snapshot} onClose={() => {}} />);

    // Act
    click('[data-testid="bag-item-青锋剑"]');

    // Assert
    expect(root.querySelector('[data-action="to-quick"]')).toBeNull();
  });
});

describe('status card EXP bar', () => {
  it('reads a percentage or a ratio of the facade exp text', () => {
    // Arrange
    const texts = ['45.5%', '50/200', '经验 300 / 300', ''];

    // Act
    const widths = texts.map(expWidth);

    // Assert
    expect(widths).toEqual(['45.5%', '25%', '100%', '0%']);
  });
});
