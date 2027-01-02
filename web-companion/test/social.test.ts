import { describe, expect, it } from 'vitest';
import { GameDriver } from '../src/app/driver';
import { toPlay } from '../src/app/play_model';
import type { PlayView } from '../src/generated/facade/xlqy_web_facade.js';
import type { AccountStore } from '../src/platform/remembered_account';
import { FakeFacade, FakeSocket, fakeAssistantConfig, fakePlay, fakeSocial, freeable } from './support/fakes';

const accounts: AccountStore = { load: () => null, save: () => {} };

function setup() {
  const facade = new FakeFacade();
  const driver = new GameDriver({
    facade,
    url: 'ws://example.test/ws',
    createSocket: (url) => new FakeSocket(url),
    accounts,
    now: () => 0,
  });
  return { facade, driver };
}

describe('social, inventory and 挂机设置 intents', () => {
  it('forwards every intent to the facade unchanged', () => {
    // Arrange
    const { facade, driver } = setup();

    // Act
    driver.browseMap('花雨洞');
    driver.travelToBrowseNpc(0, true);
    driver.inventory.move(1, 9);
    driver.inventory.split(2, 3);
    driver.inventory.sort();
    driver.inventory.allocate(3, 2);
    driver.inventory.storeGold(false, 50);
    driver.assistantConfig.activity(4, true);
    driver.assistantConfig.basic('auto_repair', true);
    driver.assistantConfig.medicine(0, true, 40, 3, '金创药');
    driver.assistantConfig.skillSlot(false, 0, 2);
    driver.assistantConfig.save();
    driver.social.friendAdd('好友丙');
    driver.social.teamInvite('好友丙');
    driver.social.teamKick(1);
    driver.social.guildKick(2, '长期离线');
    driver.social.tradeRequest(0);
    driver.social.tradeOfferItem(5);
    driver.social.tradeGold(500);
    driver.social.tradeLock();
    driver.social.tradeConfirm();

    // Assert
    expect(facade.calls).toEqual([
      'browse_map:花雨洞',
      'travel_to_browse_npc:0:true',
      'move_item:1:9',
      'split_item:2:3',
      'sort_bag',
      'allocate_points:3:2',
      'store_gold:false:50',
      'assistant_set_activity:4:true',
      'assistant_set_basic:auto_repair:true',
      'assistant_set_medicine:0:true:40:3:金创药',
      'assistant_set_skill_slot:false:0:2',
      'assistant_save',
      'friend_add:好友丙',
      'team_invite:好友丙',
      'team_kick:1',
      'guild_kick:2:长期离线',
      'trade_request:0',
      'trade_offer_item:5',
      'trade_gold:500',
      'trade_lock',
      'trade_confirm',
    ]);
  });
});

describe('social and config projections', () => {
  it('copies team presence, trade sides and the config form, freeing the views', () => {
    // Arrange
    const member = freeable({ name: '客户端队友', level: 30, presence: '客户端在线', note: '' });
    const team = freeable({ in_team: true, is_leader: true, members: [member], invitations: [], applications: [] });
    const social = fakeSocial({ team, friend_requests: ['好友丙'] });
    const toggle = freeable({ key: '0', label: '自动拾取', on: true, note: '全部目标' });
    const config = fakeAssistantConfig({ synchronized: true, editable: true, activities: [toggle] }) as { freed: boolean };
    const assistant = freeable({ synchronized: true, running: false, status: '空闲', statistics: [], config });
    const view = fakePlay({ social, assistant }) as PlayView;

    // Act
    const play = toPlay(view);

    // Assert
    expect(play.social.friendRequests).toEqual(['好友丙']);
    expect(play.social.team.members).toEqual([{ name: '客户端队友', level: 30, presence: '客户端在线', note: '' }]);
    expect(play.social.trade.mine.gold).toBe('0');
    expect(play.assistant.config.activities).toEqual([{ key: '0', label: '自动拾取', on: true, note: '全部目标' }]);
    expect([member.freed, team.freed, toggle.freed, config.freed]).toEqual([true, true, true, true]);
  });

  it('copies the 其他地图 navigation fields', () => {
    // Arrange
    const npc = freeable({ name: '洞中隐士', where_text: '7,10', mark: '' });
    const navigation = freeable({
      status: '',
      active: true,
      map: '杭州城',
      map_loaded: true,
      map_npcs: [],
      nearby: [],
      guide: [],
      portals: [],
      maps: ['天目山', '花雨洞'],
      browse_map: '花雨洞',
      browse_loaded: true,
      browse_npcs: [npc],
      route: ['天目山', '花雨洞'],
    });
    const view = fakePlay({ navigation }) as PlayView;

    // Act
    const play = toPlay(view);

    // Assert
    expect(play.navigation.browseNpcs).toEqual([{ name: '洞中隐士', where: '7,10', mark: '' }]);
    expect(play.navigation.route).toEqual(['天目山', '花雨洞']);
    expect(play.navigation.maps).toEqual(['天目山', '花雨洞']);
    expect(npc.freed).toBe(true);
  });
});
