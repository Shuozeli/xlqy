// @vitest-environment happy-dom
// i18n Phase 1: page text through the real WASM tables (`t`, `tf`) in English.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { render, screen } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { installTranslator, t, tf } from '../src/app/i18n';
import { initSync, WebFacade } from '../src/generated/facade/xlqy_web_facade.js';
import { App } from '../src/ui/App';
import { Providers } from '../src/ui/Root';
import { QUALITY } from '../src/ui/items/ItemGrid';
import { ACTIVITY_SHORTCUTS } from '../src/ui/shell/ActivityBar';
import { TABS } from '../src/ui/shell/TabNav';
import { FakeFacade, FakeSocket } from './support/fakes';

const CJK = /[㐀-鿿]/;

beforeAll(() => {
  // happy-dom has no file: import.meta.url; vitest runs in web-companion/.
  initSync({ module: readFileSync(join(process.cwd(), 'src/generated/facade/xlqy_web_facade_bg.wasm')) });
});

afterEach(() => installTranslator(null));

/** The fake session with the real WASM page tables in `locale`. */
class TableFacade extends FakeFacade {
  private readonly tables = new WebFacade(null);
  constructor(locale: string) {
    super();
    this.tables.set_locale(locale);
    this.chosen_locale = locale;
  }
  override t(source: string): string {
    return this.tables.t(source);
  }
  override tf(source: string, values: string[]): string {
    return this.tables.tf(source, values);
  }
  english(source: string): string {
    return this.tables.t(source);
  }
}

function renderLogin(locale: string) {
  const facade = new TableFacade(locale);
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts: { load: () => null, save: () => {} },
  });
  render(
    <Providers driver={driver} env="test">
      <App />
    </Providers>,
  );
  return facade;
}

describe('English page text', () => {
  it('shows the login screen in English', () => {
    // Arrange
    const facade = renderLogin('en');

    // Act
    const register = facade.english('注册新账号');
    const remember = facade.english('记住账号');

    // Assert
    expect(register).not.toMatch(CJK);
    expect(screen.getByText(register)).toBeTruthy();
    expect(screen.getByLabelText(remember)).toBeTruthy();
  });

  it('keeps the Chinese login screen unchanged', () => {
    // Arrange
    renderLogin('zh');

    // Act
    const register = screen.getByText('注册新账号');

    // Assert
    expect(register).toBeTruthy();
  });

  it('fills translated templates with their values', () => {
    // Arrange
    const facade = new TableFacade('en');
    installTranslator(facade);

    // Act
    const text = tf('本周活跃 ${welfare.weekPoints}', [37]);

    // Assert
    expect(text).toContain('37');
    expect(text).not.toMatch(CJK);
  });

  it('has English for every module-level label translated at its display site', () => {
    // Arrange: the Chinese keys of module-level arrays (evaluated before the
    // facade exists, so they stay keys and are passed through t() when shown)
    // and the templates split so that no Chinese hides in an argument.
    const facade = new TableFacade('en');
    const keys = [
      ...TABS.map((tab) => tab.label),
      ...ACTIVITY_SHORTCUTS.flatMap((entry) => [entry.label, entry.name]),
      ...QUALITY,
      '每日委托', '挂机内容', '基本', '吃药', '技能', '目标过滤', '打坐·逃跑·效率',
      '自动聊天', '仙侣助手', '挂机', '一', '二', '三', '四', '五', '六', '日', '世界', '区域', '附近',
      '队伍', '帮派', '私聊', '力量', '敏捷', '体质', '灵力', '好友', '交易', '未接', '进行中', '已完成',
    ];

    // Act
    const untranslated = keys.filter((key) => CJK.test(facade.english(key)));
    const account =
      facade.tf('本账号今日已有${w.account_claimers}/${w.account_claimers_max}个角色领取宝箱', ['2', '5']) + facade.english('（含本角色）');
    const slot = facade.tf('攻击技能${index + 1} 快捷键', ['3']);

    // Assert
    expect(untranslated).toEqual([]);
    expect(account).toContain('2');
    expect(account).not.toMatch(CJK);
    expect(slot).toContain('3');
    expect(slot).not.toMatch(CJK);
  });

  it('falls back to the filled Chinese template without a translator', () => {
    // Arrange
    installTranslator(null);

    // Act
    const plain = t('背包');
    const filled = tf('${chest.pointsRequired}点', [80]);

    // Assert
    expect(plain).toBe('背包');
    expect(filled).toBe('80点');
  });
});
