import { useEffect, useState } from "preact/hooks";

export interface LobbyChar {
  index: number;
  name: string;
  level: number;
  profession: number;
  sectLabel: string;
  gender: number;
  genderLabel: string;
  map: string;
  portrait: number;
  archetype: string;
}

export interface SessionSnap {
  screen: "login" | "connecting" | "select" | "create" | "entering" | "game";
  versionGate?: "checking" | "ok" | "outdated";
  outdatedReason?: string;
  loginVersion?: number;
  busy: boolean;
  account: string;
  password: string;
  rememberAccount: boolean;
  rememberLogin: boolean;
  status: string;
  selected: number;
  newCharacterName: string;
  archetype: string;
  deletePrompt: string | null;
  characters: LobbyChar[];
}

export interface NativeUpdaterState {
  phase: "idle" | "checking" | "updating" | "up_to_date" | "error";
  pct: number;
  detail: string;
  release: string;
  remoteRelease?: string;
}

export interface ItemDto {
  slot: number;
  id: string;
  name: string;
  icon: string;
  qty: number;
  enchant: number;
  quality: number;
  itemClass: number;
  category: "equip" | "usable" | "task" | "material" | "other";
  equippable: boolean;
  equipSlot: number;
  usable: boolean;
  bound: boolean;
  unidentified: boolean;
  wear: number;
  wearMax: number;
  petName?: string;
  petLevel?: number;
  petLife?: number;
  salePrice: number;
  reqLevel: number;
  reqMet: boolean;
  desc: string;
  stats: string[];
}

export interface SkillDto {
  id: string;
  name: string;
  page: number;
  level: number;
  maxLevel: number;
  learned: boolean;
  isLife: boolean;
  isPassive: boolean;
  canAdvance: boolean;
  nextCost: number;
  nextReqLevel: number;
  nextReqNumen: number;
  castMana: number;
  castThew: number;
  cd: number;
  wuXing: string;
  desc: string;
  boundSlot: number;
}

export interface QuestDto {
  idx: number;
  id: string;
  activity?: boolean;
  revision?: number;
  title: string;
  status: string;
  category: string;
  npc: string;
  text: string;
  desc: string;
  rewardText: string;
  exp: number;
  gold: number;
  items: [string, number][];
  objectives: { target: string; progress: number; required: number; complete: boolean }[];
}

export interface QueryDto {
  idx: number;
  npc: string;
  task: string;
  level: number;
  taken: boolean;
  map: string;
  x: number;
  y: number;
}

export interface MobileSnapshot {
  rev: number;
  inGame: boolean;
  conn: "connecting" | "live" | "lost";
  reconnectMsg: string | null;
  session: SessionSnap;
  hero?: {
    name: string;
    prof: string;
    level: number;
    title: string;
    gender: string;
    portrait: number;
    portraitUri: string;
    map: string;
    posLabel: string;
    x: number;
    y: number;
    dead: boolean;
    mount: boolean;
    autoplay: boolean;
    pkMode: number;
    gold: number;
    itemGold: number;
    storeGold: number;
    itemLocked: boolean;
    basePts: number;
    fightPts: number;
    livePts: number;
    hp: [number, number];
    mp: [number, number];
    thew: [number, number];
    dander: [number, number];
    expLabel: string;
    expPct: number;
    stateText: string;
    buffs: { id: string; level: number; secs: number; hint: string }[];
  };
  cast?: { name: string; pct: number } | null;
  target?: {
    id: string;
    name: string;
    level: number;
    hp: number;
    hpMax: number;
    hpPct: number;
    kind: string;
    boss: boolean;
  } | null;
  interact?: {
    talk: { id: string; name: string; verb: string; label: string; dist: number }[];
    pickup: { id: string; name: string } | null;
  };
  quickSkills?: ({
    slot: number;
    id: string;
    name: string;
    cd: number;
    cdMax: number;
    level: number;
  } | null)[];
  quickItems?: ({
    slot: number;
    name: string;
    icon: string;
    qty: number;
  } | null)[];
  minimap?: {
    map: string;
    imgUri: string;
    worldW: number;
    worldH: number;
    heroX: number;
    heroY: number;
    dest: [number, number] | null;
    dots: { id: string; x: number; y: number; kind: string; name: string }[];
    npcs: { name: string; x: number; y: number; hasTask: boolean }[];
    portals: { x: number; y: number; to: string }[];
  };
  chat?: {
    channel: string;
    channelId: number;
    target: string;
    latest: { ch: number; chTag: string; from: string; text: string } | null;
    lines: { ch: number; chTag: string; from: string; to: string; text: string }[];
  };
  character?: {
    potential: number;
    staged: number;
    stats: { key: string; label: string; desc: string; value: number; pending: number }[];
    accuracy: number;
    dodge: number;
    phys: [number, number];
    magic: [number, number];
    fire: [number, number];
    thunder: [number, number];
    ice: [number, number];
    poison: [number, number];
    numen: number;
    fame: number;
    honor: number;
    rank: number;
    guildName: string;
    guildTitle: string;
    partner: string;
    master: string;
    attackWuXing: string;
    defendWuXing: string;
  };
  equip?: { slotIdx: number; label: string; item: ItemDto | null }[];
  bag?: { capacity: number; locked: boolean; items: ItemDto[] };
  skills?: { fightPts: number; livePts: number; tabs: string[]; list: SkillDto[] };
  tasks?: { quests: QuestDto[]; query: QueryDto[] };
  convo?: {
    npcId: string;
    speaker: string;
    portraitUri: string;
    text: string;
    kind: string;
    choices: { idx: number; label: string }[];
    inputMax: number;
    requiresResponse: boolean;
    allowCancel: boolean;
    password: boolean;
  } | null;
  shop?: {
    shopId: string;
    kind: string;
    npcId: string;
    npcName: string;
    items: {
      idx: number;
      id: string;
      name: string;
      icon: string;
      itemKind: string;
      price: number;
      currency: string;
      available: boolean;
      qty: number;
    }[];
    notice: string | null;
  } | null;
  storage?: { open: boolean; storeGold: number; items: ItemDto[] };
  craft?: {
    selectedOp: number;
    selectedRecipe: number;
    operations: { action: number; label: string }[];
    recipes: {
      idx: number;
      action: number;
      recipe: string;
      outName: string;
      outQty: number;
      reqSkill: string;
      reqLevel: number;
      learnedLevel: number;
      available: boolean;
      reqs: { name: string; req: number; owned: number; ok: boolean }[];
    }[];
    slots: ItemDto[];
    result: { ok: boolean; output: string; reason: string } | null;
  };
  workshop?: {
    open: boolean;
    activeTab: string;
    enhance: {
      hasItem: boolean;
      itemName: string;
      star: number;
      nextStar: number;
      starCap: number;
      successPct: number;
      gemsReq: number;
      gemsOwned: number;
      goldReq: number;
      numenReq: number;
      canEnhance: boolean;
      reason: string;
      notice: { ok: boolean; text: string } | null;
    };
    autoEnhance?: {
      available: boolean;
      targetStar: number;
      running: boolean;
      attempts: number;
      successes: number;
      summary: string | null;
    };
    inlay?: {
      itemLine: string;
      message: string;
      isError: boolean;
      rows: {
        statWire: number;
        label: string;
        gem: string;
        stacks: number;
        totalBonus: number;
        nextBonus: number;
        nextCost: number;
        gemsOwned: number;
        canInlay: boolean;
      }[];
    } | null;
    refine?: {
      itemName: string;
      lockMask: number;
      costLine: string;
      pityLine: string;
      message: string;
      rollEnabled: boolean;
      choiceEnabled: boolean;
      rows: {
        idx: number;
        current: string;
        candidate: string;
        locked: boolean;
        lockable: boolean;
        toggledMask: number;
      }[];
    } | null;
    equippedItems: { slot: string; name: string; icon: string; tag: string; star: number; selected: boolean }[];
    bagItems: { slot: string; name: string; icon: string; tag: string; star: number; selected: boolean }[];
  };
  recycle?: {
    classMask: number;
    counts: [number, number, number, number];
    previewItems: number;
    previewGold: number;
    previewNumen: number;
    canRecycle: boolean;
    canDecompose: boolean;
    message: string;
  } | null;
  social?: {
    nearby: { idx: number; id: string; name: string; level: number; prof: string; onSale?: boolean; saleAd?: string }[];
    team: {
      leader: string;
      isLeader: boolean;
      expMode?: number;
      itemMode?: number;
      members: { idx: number; name: string; level: number; prof: string; hpPct: number; isLeader: boolean }[];
    };
    friends: { idx: number; name: string; level: number; online: boolean; favor: number }[];
    enemies?: { idx: number; name: string; level: number; online: boolean; favor: number }[];
    blocked?: { idx: number; name: string; level: number; online: boolean; favor: number }[];
    inspectedGuild?: { name: string; master: string; level: number; fame: number; memberCount: number } | null;
    userData?: {
      name: string;
      level: number;
      prof: string;
      guild: string;
      fame: number;
      favor: number;
      location: string;
      x: number;
      y: number;
      equipNames: string[];
    } | null;
    guild: {
      joined: boolean;
      name: string;
      master: string;
      level: number;
      fame: number;
      money: number;
      memberCount: number;
      members: { idx: number; name: string; rank: string; title: string; level: number; online: boolean; contrib: number }[];
      notices: { idx: number; id?: number; author: string; text: string }[];
    };
    trade: {
      active: boolean;
      partner: string;
      mineGold: number;
      mineLocked: boolean;
      mineConfirmed: boolean;
      mineItems: ItemDto[];
      theirsGold: number;
      theirsLocked: boolean;
      theirsConfirmed: boolean;
      theirsItems: ItemDto[];
      reason: string;
    };
  };
  vending?: {
    sellerOpen: boolean;
    buyerOpen: boolean;
    onSale: boolean;
    saleAd: string;
    selfSellerId: string;
    saleItems: ItemDto[];
    buyer: {
      sellerId: string;
      sellerName: string;
      ad: string;
      listings: { slot: number; price: number; item: ItemDto }[];
      notice: string | null;
    } | null;
    words: {
      sellerId: string;
      sellerName: string;
      rows: { idx: number; author: string; word: string }[];
    } | null;
  };
  assistant?: {
    synchronized?: boolean;
    running: boolean;
    runCheckboxChecked?: boolean;
    exchanging?: boolean;
    exchangeKind?: number;
    exchangeLabel?: string;
    learningDiscipline?: number;
    phase: string;
    phaseRaw?: string;
    dirty?: boolean;
    saving?: boolean;
    conflict?: boolean;
    feedback?: string;
    kills: number;
    targetName: string;
    autoAttack: boolean;
    autoPickup: boolean;
    autoEat: boolean;
    autoSit: boolean;
    autoGather: boolean;
    autoDig: boolean;
    autoPeel: boolean;
    autoEscape?: boolean;
    escapeGreen?: boolean;
    escapeBlue?: boolean;
    escapePurple?: boolean;
    escapeGold?: boolean;
    autoTeam?: boolean;
    autoMount?: boolean;
    autoOpenPackage?: boolean;
    autoRepair?: boolean;
    autoIdentify?: boolean;
    autoCapture?: boolean;
    autoChat?: boolean;
    showLife?: boolean;
    chatLines?: string;
    chatInterval?: number;
    attackSkills?: { idx: number; enabled: boolean; quickSlot: number; label: string; intervalSec: number }[];
    supportSkills?: { idx: number; enabled: boolean; quickSlot: number; label: string; intervalSec: number }[];
    filters?: {
      combat: { enabled: boolean; text: string };
      pickup: { enabled: boolean; text: string };
      gather: { enabled: boolean; text: string };
      mine: { enabled: boolean; text: string };
    };
    medicine?: {
      key: string;
      label: string;
      enabled: boolean;
      threshold: number;
      itemName: string;
      intervalSec: number;
      choices: string[];
    }[];
    items?: {
      container: number;
      shop: number;
      feedback: string;
      rows: { idx: number; slot: number; name: string; qty: number; kindLabel: string; priceLabel: string; selected: boolean }[];
    };
    tasks?: {
      listedMap: string;
      canRefresh: boolean;
      selectedNpc: string | null;
      feedback: string;
      npcs: string[];
      rows: { name: string; level: number; npc: string; completed: number | null }[];
    };
    statsKills?: number;
    statsExp?: number;
    statsNumen?: number;
    statsDeaths?: number;
    statsPickups?: number;
    namedItems?: { name: string; amount: number }[];
    namedKills?: { name: string; amount: number }[];
    namedUses?: { name: string; amount: number }[];
  };
  mailbox?: {
    badge: number;
    unclaimed: number;
    unread: number;
    notice: string;
    canClaimAll: boolean;
    canDeleteRead: boolean;
    rows: { id: number; title: string; time: string; unread: boolean; claimable: boolean; selected: boolean }[];
    detail: { id: number; title: string; sender: string; time: string; body: string; rewards: string[]; claimable: boolean } | null;
  };
  activity?: {
    activeTab?: string;
    badge: number;
    points: number;
    pointsCap: number;
    unsignedToday: boolean;
    notice: string;
    chests?: { tier: number; pointsRequired: number; claimed: boolean; claimable: boolean; contents: string }[];
    cycleDone?: number;
    cycleMax?: number;
    offlineEnabled?: boolean;
    commissions: { idx: number; isGather?: boolean; target: string; map: string; progress: number; required: number; accepted: boolean; completed: boolean; reward: string }[];
    quests: { id: string; revision?: number; title: string; status: string; completed: boolean; location: string; reward: string; progress: number; required: number }[];
    welfare?: {
      signedToday: boolean;
      signToday: number;
      signMonthDays: number;
      signMask: number;
      signedCount: number;
      signDailyContents: string;
      milestones: { days: number; reached: boolean; contents: string }[];
      weekItemGold: number;
      weekItemGoldCap: number;
      accountClaimers: number;
      accountClaimersMax: number;
      atLevelCap: boolean;
      expPerNumen: number;
    };
    weekly?: {
      weekPoints: number;
      chests: { tier: number; pointsRequired: number; claimed: boolean; claimable: boolean; contents: string }[];
      seasonName: string;
      seasonLevel: number;
      seasonLevelMax: number;
      claimableSeasonLevels: number;
      achievements: { id: string; name: string; desc: string; progress: number; target: number; achieved: boolean; claimed: boolean; contents: string }[];
    };
    dungeon?: {
      towerTopFloor: number;
      trialDifficulty: [number, number];
      trials: { id: string; name: string; topGradeContents: string }[];
    };
    calendar?: { name: string; place: string; hours: string; sundayOnly: boolean; statusLabel: string }[];
    guideEntry?: number;
    guides?: { idx: number; id?: string; title: string; summary?: string; sections?: { heading: string; lines: string[] }[] }[];
  };
  ranking?: {
    category: number;
    loading: boolean;
    columns: string[];
    rows: string[][];
  };
  playerLog?: {
    filter: number;
    loading: boolean;
    total: number;
    rows: { seq: number; time: string; cat: string; text: string }[];
  };
  settings?: {
    pkMode: number;
    zoomPct: number;
    locale?: string;
    uiScale: string;
    options: { idx: number; label: string; checked: boolean }[];
  };
  prompt?: {
    kind: "confirm" | "input" | "server_invite";
    subKind?: string;
    target?: string;
    title: string;
    msg: string;
    draft?: string;
  } | null;
}

interface RawMobileApi {
  poll: (lastRev: number) => MobileSnapshot | null;
  act: (verb: string, arg?: string, a?: number, b?: number) => void;
  setActiveSheet?: (sheet: string) => void;
  setBlocking: (flag: boolean) => void;
  setInteractiveRects: (coords: number[]) => void;
  setHudSnapshot: (text: string) => void;
  setBackHandler: (fn: () => boolean) => void;
  assetUrl: (ref: string) => Promise<string | null>;
}

declare global {
  interface Window {
    __xlqyMobile?: RawMobileApi;
    __XLQY_SAFE_AREA__?: { top?: number; right?: number; bottom?: number; left?: number };
    __xlqyUpdaterState?: NativeUpdaterState;
    __xlqySetUpdaterState?: (state: NativeUpdaterState) => void;
    XlqyUpdater?: {
      startOnlineUpdate: (force: boolean) => void;
      currentRelease: () => string;
    };
  }
}

export function api(): RawMobileApi | undefined {
  return window.__xlqyMobile;
}

export function act(verb: string, arg = "", a = 0, b = 0): void {
  window.__xlqyMobile?.act(verb, arg, a, b);
}

const urlCache = new Map<string, string | null>();
const urlInflight = new Map<string, Promise<string | null>>();

export function resolveAssetUrl(ref: string): Promise<string | null> {
  if (!ref) return Promise.resolve(null);
  if (urlCache.has(ref)) {
    return Promise.resolve(urlCache.get(ref) ?? null);
  }
  const existing = urlInflight.get(ref);
  if (existing) return existing;
  const bridge = window.__xlqyMobile;
  if (!bridge) {
    return Promise.resolve(null);
  }
  const req = bridge
    .assetUrl(ref)
    .then((res) => {
      if (res) {
        urlCache.set(ref, res);
      }
      urlInflight.delete(ref);
      return res ?? null;
    })
    .catch(() => {
      urlInflight.delete(ref);
      return null;
    });
  urlInflight.set(ref, req);
  return req;
}

export function getCachedAssetUrl(ref: string): string | null {
  return urlCache.get(ref) ?? null;
}

export function useAssetUrl(ref: string | undefined | null): string | null {
  const key = ref ?? "";
  const [url, setUrl] = useState<string | null>(() =>
    key ? (urlCache.get(key) ?? null) : null,
  );
  useEffect(() => {
    if (!key) {
      setUrl(null);
      return;
    }
    const cached = urlCache.get(key);
    if (cached !== undefined) {
      setUrl(cached);
      return;
    }
    let cancelled = false;
    let retries = 0;
    const load = () => {
      resolveAssetUrl(key).then((resolved) => {
        if (cancelled) return;
        if (resolved) {
          setUrl(resolved);
        } else if (retries < 12) {
          retries += 1;
          window.setTimeout(load, 250);
        }
      });
    };
    load();
    return () => {
      cancelled = true;
    };
  }, [key]);
  return url;
}

export const HERO_FRAME_COUNTS: Record<string, { standing: number; action: number }> = {
  "warrior-male": { standing: 10, action: 24 },
  "warrior-female": { standing: 10, action: 29 },
  "mage-male": { standing: 16, action: 19 },
  "mage-female": { standing: 11, action: 20 },
  "taoist-male": { standing: 11, action: 29 },
  "taoist-female": { standing: 11, action: 25 },
};

export function heroFrameRef(archetype: string, phase: "standing" | "action", idx: number): string {
  const padded = String(idx).padStart(3, "0");
  return `assets/ui/character-creation/heroes/${archetype}_${phase}_f${padded}.png`;
}

export async function preloadHeroArchetype(
  archetype: string,
  isCancelled?: () => boolean,
): Promise<boolean> {
  const counts = HERO_FRAME_COUNTS[archetype];
  if (!counts) return false;
  // Resolve frame 0 first so the character stage renders without waiting on 35 frames.
  const first = await resolveAssetUrl(heroFrameRef(archetype, "standing", 0));
  if (isCancelled?.()) return first !== null;
  const refs: string[] = [];
  for (let i = 1; i < counts.standing; i++) {
    refs.push(heroFrameRef(archetype, "standing", i));
  }
  for (let i = 0; i < counts.action; i++) {
    refs.push(heroFrameRef(archetype, "action", i));
  }
  let anyOk = first !== null;
  const BATCH = 8;
  for (let offset = 0; offset < refs.length; offset += BATCH) {
    if (isCancelled?.()) break;
    const batch = refs.slice(offset, offset + BATCH);
    const res = await Promise.all(batch.map((r) => resolveAssetUrl(r)));
    if (res.some((u) => u !== null)) anyOk = true;
  }
  return anyOk;
}

let lastBlockingSent: boolean | null = null;
let lastHudJsonSent = "";
let lastHitSigSent = "";

export function syncHudExport(root: HTMLElement | null, blocking: boolean): void {
  const bridge = window.__xlqyMobile;
  if (!bridge) return;
  if (lastBlockingSent !== blocking) {
    lastBlockingSent = blocking;
    bridge.setBlocking(blocking);
  }
  if (!root) {
    if (lastHitSigSent !== "") {
      lastHitSigSent = "";
      bridge.setInteractiveRects([]);
    }
    if (lastHudJsonSent !== "{}") {
      lastHudJsonSent = "{}";
      bridge.setHudSnapshot("{}");
    }
    return;
  }
  const namedEls = root.querySelectorAll<HTMLElement>("[data-hud-id]");
  const entries: string[] = [];
  for (const el of namedEls) {
    const id = el.dataset.hudId;
    if (!id) continue;
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) continue;
    const x = Math.round(r.left * 10) / 10;
    const y = Math.round(r.top * 10) / 10;
    const w = Math.round(r.width * 10) / 10;
    const h = Math.round(r.height * 10) / 10;
    entries.push(`"${id}":[${x},${y},${w},${h}]`);
  }
  const hudJson = `{${entries.join(",")}}`;
  if (hudJson !== lastHudJsonSent) {
    lastHudJsonSent = hudJson;
    bridge.setHudSnapshot(hudJson);
  }

  // While a blocking modal/sheet or pregame screen covers the viewport, Bevy already
  // captures the entire viewport (`MODAL_BLOCKING == true`), so measuring `[data-hit='1']`
  // inside scrolling 300-row lists is unnecessary.
  if (blocking) {
    return;
  }

  const hitEls = root.querySelectorAll<HTMLElement>("[data-hit='1']");
  const coords: number[] = [];
  const sigParts: string[] = [];
  for (const el of hitEls) {
    const r = el.getBoundingClientRect();
    if (r.width <= 0 || r.height <= 0) continue;
    coords.push(r.left, r.top, r.right, r.bottom);
    sigParts.push(`${Math.round(r.left)},${Math.round(r.top)},${Math.round(r.right)},${Math.round(r.bottom)}`);
  }
  const hitSig = sigParts.join(";");
  if (hitSig !== lastHitSigSent) {
    lastHitSigSent = hitSig;
    bridge.setInteractiveRects(coords);
  }
}
