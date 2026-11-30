// The real WASM facade (built by `pnpm run wasm`) loaded in Node: the shared
// session logic answers through the typed boundary.
import { readFileSync } from 'node:fs';
import { beforeAll, describe, expect, it } from 'vitest';
import { initSync, WebFacade } from '../src/generated/facade/xlqy_web_facade.js';
import { Screen, toSnapshot } from '../src/app/view_model';
import { TransportOpen } from '../src/app/facade_port';

beforeAll(() => {
  const url = new URL('../src/generated/facade/xlqy_web_facade_bg.wasm', import.meta.url);
  initSync({ module: readFileSync(url) });
});

describe('WebFacade (wasm)', () => {
  it('starts on the login screen with the remembered account', () => {
    // Arrange
    const facade = new WebFacade('webplayer');

    // Act
    const snapshot = toSnapshot(facade.view());

    // Assert
    expect(snapshot.screen).toBe(Screen.Login);
    expect(snapshot.account).toBe('webplayer');
    expect(snapshot.rememberAccount).toBe(true);
    facade.free();
  });

  it('logs in over a new socket with a size-prefixed C2sLogin frame', () => {
    // Arrange
    const facade = new WebFacade(null);
    facade.edit_account('webplayer');
    facade.edit_password('secret');

    // Act
    facade.submit_login();
    const action = facade.next_transport();
    facade.on_open();
    const frame = facade.next_outgoing();

    // Assert
    expect(action).toBe(TransportOpen);
    expect(toSnapshot(facade.view()).screen).toBe(Screen.Connecting);
    expect(frame).toBeInstanceOf(Uint8Array);
    const length = new DataView(frame!.buffer, frame!.byteOffset).getUint32(0, true);
    expect(length).toBe(frame!.length - 4);
    facade.free();
  });

  it('refuses an empty login with the shared Chinese message', () => {
    // Arrange
    const facade = new WebFacade(null);

    // Act
    facade.submit_login();

    // Assert
    expect(toSnapshot(facade.view()).status).toBe('请输入游戏账号和密码');
    expect(facade.next_transport()).toBeUndefined();
    facade.free();
  });
});

describe('WebFacade gameplay (wasm)', () => {
  it('ignores in-world intents before entering the world', () => {
    // Arrange
    const facade = new WebFacade(null);

    // Act
    facade.talk_to_nearby(0);
    facade.use_item(0);
    facade.assistant_start();
    facade.send_chat(0, '你好', '');
    facade.on_map_digest(new Uint8Array([1, 2, 3]));

    // Assert
    expect(facade.next_outgoing()).toBeUndefined();
    expect(toSnapshot(facade.view()).play).toBeNull();
    facade.free();
  });
});

describe('WebFacade social, inventory and config (wasm)', () => {
  it('exports the typed intents and ignores them before entering the world', () => {
    // Arrange
    const facade = new WebFacade(null);

    // Act
    facade.browse_map('花雨洞');
    facade.travel_to_browse_npc(0, true);
    facade.split_item(0, 1);
    facade.allocate_points(0, 1);
    facade.assistant_set_activity(4, true);
    facade.assistant_save();
    facade.team_invite('甲');
    facade.guild_leave('原因');
    facade.trade_request(0);

    // Assert
    expect(facade.next_outgoing()).toBeUndefined();
    expect(toSnapshot(facade.view()).play).toBeNull();
    facade.free();
  });

  it('translates page text only after English is chosen', () => {
    // Arrange
    const facade = new WebFacade(null);
    const before = facade.t('登录');

    // Act
    const accepted = facade.set_locale('en');

    // Assert
    expect(before).toBe('登录');
    expect(accepted).toBe(true);
    expect(facade.locale()).toBe('en');
    expect(facade.t('登录')).toBe('Log in');
    expect(facade.t('没有翻译的文字')).toBe('没有翻译的文字');
    facade.free();
  });

  it('refuses an unknown language and keeps Chinese', () => {
    // Arrange
    const facade = new WebFacade(null);

    // Act
    const accepted = facade.set_locale('fr');

    // Assert
    expect(accepted).toBe(false);
    expect(facade.locale()).toBe('zh');
    facade.free();
  });
});
