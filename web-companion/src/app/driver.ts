// Pumps the WASM facade: UI intents in, socket actions and frames out, view
// snapshots to the renderer. No game rules here.
import type { SocketLike } from '../platform/socket';
import { SocketPipe } from '../platform/socket';
import type { AccountStore } from '../platform/remembered_account';
import type { LoginStore } from '../platform/remembered_login';
import { type LocaleStore, systemLocale } from '../platform/locale_pref';
import type { FacadePort } from './facade_port';
import { installTranslator } from './i18n';
import { TransportClose, TransportOpen } from './facade_port';
import { AssistantConfigActions, InventoryActions, SocialActions } from './actions';
import { LinkMonitor } from './link_monitor';
import { type AppSnapshot, toSnapshot } from './view_model';

/** Page clock: drives keep-alive, reconnect and the navigation Run (40 ms source ticks). */
export const TICK_MS = 50;

export interface DriverOptions {
  readonly facade: FacadePort;
  readonly url: string;
  /** Opens the game socket, offering `protocol` when given (the engine envelope). */
  readonly createSocket: (url: string, protocol?: string) => SocketLike;
  readonly accounts: AccountStore;
  /** 记住登录状态: the remembered login of this browser. */
  readonly logins?: LoginStore;
  /** Remembered display language (i18n); absent means Chinese. */
  readonly locales?: LocaleStore;
  /** Browser language (`navigator.language`): the default when nothing is remembered. */
  readonly systemLanguage?: string;
  readonly now?: () => number;
  /** Loads a static map navigation file (`nav/<hash>.fbs`) as bytes. */
  readonly loadAsset?: (path: string) => Promise<Uint8Array>;
}

export class GameDriver {
  private readonly facade: FacadePort;
  private readonly pipe: SocketPipe;
  private readonly accounts: AccountStore;
  private readonly logins: LoginStore | undefined;
  private readonly url: string;
  private readonly createSocket: (url: string) => SocketLike;
  private readonly locales: LocaleStore | undefined;
  private readonly now: () => number;
  private readonly loadAsset: ((path: string) => Promise<Uint8Array>) | undefined;
  private requestedAsset = '';
  private listeners: Array<(snapshot: AppSnapshot) => void> = [];
  private lastRevision = -1;
  private current: AppSnapshot;
  /** 移动/拆分/整理, 加点, 仓库金钱. */
  readonly inventory: InventoryActions;
  /** 挂机设置 form. */
  readonly assistantConfig: AssistantConfigActions;
  /** 好友, 队伍, 帮派, 交易. */
  readonly social: SocialActions;
  /** Connection state and approximate latency for the status bar. */
  readonly link = new LinkMonitor();

  constructor(options: DriverOptions) {
    this.facade = options.facade;
    installTranslator({
      t: (source) => this.facade.t(source),
      tf: (source, values) => this.facade.tf(source, values),
    });
    this.accounts = options.accounts;
    this.logins = options.logins;
    this.url = options.url;
    this.createSocket = options.createSocket;
    this.locales = options.locales;
    const remembered = this.locales?.load();
    if (remembered) this.facade.set_locale(remembered);
    else if (options.systemLanguage !== undefined) this.facade.set_locale(systemLocale(options.systemLanguage));
    this.now = options.now ?? (() => Date.now());
    this.loadAsset = options.loadAsset;
    this.pipe = new SocketPipe(
      options.url,
      options.createSocket,
      {
        onOpen: (protocol) => {
          this.link.opened();
          this.run(() => {
            this.facade.set_socket_protocol(protocol);
            this.facade.on_open();
          });
        },
        onBytes: (bytes) => {
          this.link.received(this.now());
          this.run(() => this.facade.on_message(bytes));
        },
        onClose: () => {
          this.link.closed();
          this.run(() => this.facade.on_close());
        },
      },
      this.facade.engine_subprotocol(),
    );
    this.current = toSnapshot(this.facade.view());
    this.lastRevision = this.facade.revision();
    const run = (call: () => void) => this.run(call);
    this.inventory = new InventoryActions(this.facade, run);
    this.assistantConfig = new AssistantConfigActions(this.facade, run);
    this.social = new SocialActions(this.facade, run);
    // 记住登录状态: reopening the page logs in again by itself.
    const stored = this.logins?.load();
    if (stored) {
      this.run(() => {
        if (!this.facade.restore_login(stored)) this.logins?.save(null);
      });
    }
  }

  get snapshot(): AppSnapshot {
    return this.current;
  }

  subscribe(listener: (snapshot: AppSnapshot) => void): () => void {
    this.listeners.push(listener);
    return () => {
      this.listeners = this.listeners.filter((other) => other !== listener);
    };
  }

  editAccount(value: string): void {
    this.run(() => this.facade.edit_account(value));
  }
  editPassword(value: string): void {
    this.run(() => this.facade.edit_password(value));
  }
  toggleRemember(): void {
    this.run(() => this.facade.toggle_remember());
  }
  toggleRememberLogin(): void {
    this.run(() => this.facade.toggle_remember_login());
  }
  /** 语言: `zh` or `en`; remembered, sent with the next login and at once in game. */
  setLocale(code: string): void {
    let accepted = false;
    this.run(() => {
      accepted = this.facade.set_locale(code);
    });
    if (accepted) this.locales?.save(code);
  }
  get locale(): string {
    return this.facade.locale();
  }
  /** Page text in the chosen language (tables live in the facade WASM). */
  t(source: string): string {
    return this.facade.t(source);
  }
  submitLogin(): void {
    this.run(() => this.facade.submit_login());
    const { account, rememberAccount } = this.current;
    this.accounts.save(rememberAccount ? account : null);
  }
  /** 注册: create the account, then continue like a login. */
  submitRegistration(): void {
    this.run(() => this.facade.submit_registration());
    const { account, rememberAccount } = this.current;
    this.accounts.save(rememberAccount ? account : null);
  }
  openCharacterCreate(): void {
    this.run(() => this.facade.open_character_create());
  }
  chooseProfession(value: number): void {
    this.run(() => this.facade.choose_profession(value));
  }
  chooseGender(value: number): void {
    this.run(() => this.facade.choose_gender(value));
  }
  editCharacterName(value: string): void {
    this.run(() => this.facade.edit_character_name(value));
  }
  submitCharacterCreate(): void {
    this.run(() => this.facade.submit_character_create());
  }
  backToCharacterSelect(): void {
    this.run(() => this.facade.back_to_character_select());
  }
  selectCharacter(index: number): void {
    this.run(() => this.facade.select_character(index));
  }
  enterGame(): void {
    this.run(() => this.facade.enter_game());
  }
  logout(): void {
    this.run(() => this.facade.logout());
  }
  tick(): void {
    this.run(() => this.facade.tick(this.now()));
  }

  // 导航
  travelToMapNpc(index: number, talk: boolean): void {
    this.run(() => this.facade.travel_to_map_npc(index, talk));
  }
  talkToNearby(index: number): void {
    this.run(() => this.facade.talk_to_nearby(index));
  }
  travelToPortal(index: number): void {
    this.run(() => this.facade.travel_to_portal(index));
  }
  stopTravel(): void {
    this.run(() => this.facade.stop_travel());
  }
  // 日志
  logOpen(): void {
    this.run(() => this.facade.log_open());
  }
  logMore(): void {
    this.run(() => this.facade.log_more());
  }
  logFilter(category: number): void {
    this.run(() => this.facade.log_filter(category));
  }
  // 福利
  welfareOpen(): void {
    this.run(() => this.facade.welfare_open());
  }
  welfareClaimChest(tier: number): void {
    this.run(() => this.facade.welfare_claim_chest(tier));
  }
  welfareSignIn(): void {
    this.run(() => this.facade.welfare_sign_in());
  }
  welfareClaimWeekly(tier: number): void {
    this.run(() => this.facade.welfare_claim_weekly(tier));
  }
  /** `level` 0 = 全部领取. */
  welfareClaimSeason(level: number): void {
    this.run(() => this.facade.welfare_claim_season(level));
  }
  welfareClaimAchievement(id: string): void {
    this.run(() => this.facade.welfare_claim_achievement(id));
  }
  /** Header 活动 shortcut: open the 活动大使 menu at `page`. */
  openAmbassador(page: string): void {
    this.run(() => this.facade.welfare_open_ambassador(page));
  }
  // 挂机
  afkOpen(): void {
    this.run(() => this.facade.afk_open());
  }
  afkSetOffline(enabled: boolean): void {
    this.run(() => this.facade.afk_set_offline(enabled));
  }
  /** 其他地图: load `name`'s NPC table ('' closes it). */
  browseMap(name: string): void {
    this.run(() => this.facade.browse_map(name));
  }
  /** 前往 an NPC of the browsed map through portals. */
  travelToBrowseNpc(index: number, talk: boolean): void {
    this.run(() => this.facade.travel_to_browse_npc(index, talk));
  }
  // 物品 / 仓库 / 商店
  useItem(slot: number): void {
    this.run(() => this.facade.use_item(slot));
  }
  equipItem(slot: number): void {
    this.run(() => this.facade.equip_item(slot));
  }
  unequipItem(slot: number): void {
    this.run(() => this.facade.unequip_item(slot));
  }
  dropItem(slot: number): void {
    this.run(() => this.facade.drop_item(slot));
  }
  depositItem(slot: number): void {
    this.run(() => this.facade.deposit_item(slot));
  }
  withdrawItem(slot: number): void {
    this.run(() => this.facade.withdraw_item(slot));
  }
  buyItem(index: number, quantity: number): void {
    this.run(() => this.facade.buy_item(index, quantity));
  }
  sellItem(slot: number, quantity: number): void {
    this.run(() => this.facade.sell_item(slot, quantity));
  }
  closePanel(): void {
    this.run(() => this.facade.close_panel());
  }
  // 对话
  dialogueSay(index: number): void {
    this.run(() => this.facade.dialogue_say(index));
  }
  dialogueInput(text: string): void {
    this.run(() => this.facade.dialogue_input(text));
  }
  dialogueCancel(): void {
    this.run(() => this.facade.dialogue_cancel());
  }
  dialogueClose(): void {
    this.run(() => this.facade.dialogue_close());
  }
  // 挂机 / 聊天
  assistantStart(): void {
    this.run(() => this.facade.assistant_start());
  }
  assistantStop(): void {
    this.run(() => this.facade.assistant_stop());
  }
  sendChat(channel: number, text: string, to: string): void {
    this.run(() => this.facade.send_chat(channel, text, to));
  }
  // PK 模式 / 退出倒计时
  setPkMode(mode: number): void {
    this.run(() => this.facade.set_pk_mode(mode));
  }
  cancelLogout(): void {
    this.run(() => this.facade.cancel_logout());
  }

  /** Apply one facade call, then drain its socket actions and frames. */
  private run(call: () => void): void {
    call();
    for (let action = this.facade.next_transport(); action !== undefined; action = this.facade.next_transport()) {
      if (action === TransportOpen) this.pipe.open();
      else if (action === TransportClose) this.pipe.close();
    }
    for (let frame = this.facade.next_outgoing(); frame !== undefined; frame = this.facade.next_outgoing()) {
      if (this.pipe.send(frame)) this.link.sent(this.now());
    }
    for (let stored = this.facade.take_login_store(); stored !== undefined; stored = this.facade.take_login_store()) {
      this.logins?.save(stored === '' ? null : stored);
    }
    for (let frame = this.facade.take_revoke_frame(); frame !== undefined; frame = this.facade.take_revoke_frame()) {
      this.sendRevoke(frame);
    }
    const revision = this.facade.revision();
    if (revision === this.lastRevision) return;
    this.lastRevision = revision;
    this.current = toSnapshot(this.facade.view());
    this.requestMapAsset(this.current.play?.mapAsset ?? '');
    for (const listener of this.listeners) listener(this.current);
  }

  /** Tell the server to forget a remembered login, on a socket of its own. */
  private sendRevoke(frame: Uint8Array): void {
    const socket = this.createSocket(this.url);
    socket.binaryType = 'arraybuffer';
    socket.onopen = () => {
      socket.send(frame);
      socket.close(1000, 'revoked');
    };
  }

  /** Fetch the current map's navigation file once; the facade ignores stale maps. */
  private requestMapAsset(path: string): void {
    // Nothing wanted: the last request was answered, so a later want of the
    // same file (browse a map again after leaving it) fetches again.
    if (path === '') this.requestedAsset = '';
    if (path === '' || path === this.requestedAsset || !this.loadAsset) return;
    this.requestedAsset = path;
    this.loadAsset(path).then(
      (bytes) => this.run(() => this.facade.on_map_digest(bytes)),
      () => {
        // Without the map table only 附近NPC and 传送点 are listed; retry later.
        this.requestedAsset = '';
      },
    );
  }
}
