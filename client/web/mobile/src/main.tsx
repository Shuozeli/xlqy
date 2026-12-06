import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import { act, api, MobileSnapshot, syncHudExport } from "./bridge";
import { ChatDrawer } from "./chat_drawer";
import { ActiveSheet, OuterTouchHud } from "./hud";
import { PregameScreens } from "./pregame";
import {
  BagEquipSheet,
  CharacterSheet,
  SkillsSheet,
  TasksSheet,
} from "./sheets/PrimarySheets";
import {
  CraftWorkshopSheet,
  DialogueSheet,
  MapSearchSheet,
  PromptModal,
  ShopSheet,
  SocialGuildSheet,
  StorageSheet,
  UtilitySheet,
  VendingSheet,
} from "./sheets/SecondarySheets";

let lastSafeAreaSig = "";

function applySafeAreaCssVars(): void {
  const sa = window.__XLQY_SAFE_AREA__;
  if (!sa) return;
  const sig = `${sa.top ?? 0},${sa.right ?? 0},${sa.bottom ?? 0},${sa.left ?? 0}`;
  if (sig === lastSafeAreaSig) return;
  lastSafeAreaSig = sig;
  const root = document.documentElement.style;
  if (typeof sa.top === "number" && sa.top > 0) root.setProperty("--safe-top", `${sa.top}px`);
  if (typeof sa.right === "number" && sa.right > 0) root.setProperty("--safe-right", `${sa.right}px`);
  if (typeof sa.bottom === "number" && sa.bottom > 0) root.setProperty("--safe-bottom", `${sa.bottom}px`);
  if (typeof sa.left === "number" && sa.left > 0) root.setProperty("--safe-left", `${sa.left}px`);
}

function MobileRootApp({ host }: { host: HTMLElement }) {
  const [snap, setSnap] = useState<MobileSnapshot | null>(null);
  const [activeSheet, setActiveSheet] = useState<ActiveSheet>(null);
  const [moreOpen, setMoreOpen] = useState(false);

  const snapRef = useRef<MobileSnapshot | null>(null);
  const lastRevRef = useRef<number>(0);
  const prevServerFlagsRef = useRef({
    shop: false,
    storage: false,
    workshop: false,
    trade: false,
    vendingBuyer: false,
  });

  // Poll Rust WASM delta snapshot via requestAnimationFrame (zero allocations when unchanged).
  useEffect(() => {
    let raf = 0;
    const tick = () => {
      applySafeAreaCssVars();
      const bridge = api();
      if (bridge) {
        const next = bridge.poll(lastRevRef.current);
        if (next) {
          lastRevRef.current = next.rev;
          const prevSnap = snapRef.current;
          const merged: MobileSnapshot =
            prevSnap && prevSnap.inGame === next.inGame
              ? { ...prevSnap, ...next }
              : next;
          snapRef.current = merged;
          setSnap(merged);

          // Auto-open sheets pushed by server NPC interactions (Shop, Storage, Ouyezi Workshop, Trade, Vending)
          const hasShop = Boolean(merged.shop);
          const hasStorage = Boolean(merged.storage?.open);
          const hasWorkshop = Boolean(merged.workshop?.open);
          const hasTrade = Boolean(merged.social?.trade.active);
          const hasVendingBuyer = Boolean(merged.vending?.buyerOpen);
          const prev = prevServerFlagsRef.current;

          if (hasShop && !prev.shop) setActiveSheet("shop");
          else if (!hasShop && prev.shop) setActiveSheet((cur) => (cur === "shop" ? null : cur));

          if (hasStorage && !prev.storage) setActiveSheet("storage");
          else if (!hasStorage && prev.storage) setActiveSheet((cur) => (cur === "storage" ? null : cur));

          if (hasWorkshop && !prev.workshop) setActiveSheet("craft");
          if (hasTrade && !prev.trade) setActiveSheet("social");
          if (hasVendingBuyer && !prev.vendingBuyer) setActiveSheet("vending");

          prevServerFlagsRef.current = {
            shop: hasShop,
            storage: hasStorage,
            workshop: hasWorkshop,
            trade: hasTrade,
            vendingBuyer: hasVendingBuyer,
          };
        }
      }
      raf = window.requestAnimationFrame(tick);
    };
    raf = window.requestAnimationFrame(tick);
    return () => window.cancelAnimationFrame(raf);
  }, []);

  const hasBridge = snap !== null;

  // Inform Rust which sheet is open so sheet-specific projections stay fresh while closed sheets sleep.
  useEffect(() => {
    api()?.setActiveSheet?.(activeSheet ?? "");
  }, [hasBridge, activeSheet]);

  // Register Android hardware Back button handler (`window.__xlqyHandleBack()`).
  useEffect(() => {
    const bridge = api();
    if (!bridge) return;
    bridge.setBackHandler(() => {
      const cur = snapRef.current;
      if (!cur) return false;
      if (!cur.inGame) {
        if (cur.session.deletePrompt !== null) {
          act("session_delete_cancel");
          return true;
        }
        if (cur.session.screen === "create") {
          act("session_back_select");
          return true;
        }
        if (cur.session.screen === "select") {
          act("session_back_login");
          return true;
        }
        return false;
      }
      if (cur.prompt) {
        act("modal_cancel");
        return true;
      }
      if (cur.convo) {
        act("dialogue_close");
        return true;
      }
      if (activeSheet !== null) {
        if (activeSheet === "shop") act("shop_close");
        if (activeSheet === "storage") act("storage_close");
        if (activeSheet === "vending") act("vending_close");
        if (activeSheet === "craft" && cur.workshop?.open) act("workshop_close");
        if (activeSheet === "craft" && cur.recycle) act("recycle_close");
        setActiveSheet(null);
        return true;
      }
      if (moreOpen) {
        setMoreOpen(false);
        return true;
      }
      return false;
    });
  }, [hasBridge, activeSheet, moreOpen]);

  // Sync interactive rects & modal blocking flag to Bevy ScreenInputCapture ONLY when
  // structural UI layout changes (DOM childList mutation, modal/sheet toggle, or resize)
  // — NEVER on 60Hz/20Hz walking or HP/EXP text updates.
  const isModalBlocking =
    !snap ||
    !snap.inGame ||
    Boolean(snap.prompt) ||
    Boolean(snap.convo) ||
    activeSheet !== null;
  const blockingRef = useRef<boolean>(isModalBlocking);
  blockingRef.current = isModalBlocking;

  const layoutSig = `${hasBridge}:${snap?.inGame ?? false}:${snap?.session.screen ?? ""}:${snap?.session.versionGate ?? ""}:${activeSheet ?? ""}:${moreOpen}:${isModalBlocking}`;

  useEffect(() => {
    const runSync = () => syncHudExport(host, blockingRef.current);
    const id = window.requestAnimationFrame(runSync);
    return () => window.cancelAnimationFrame(id);
  }, [host, layoutSig]);

  useEffect(() => {
    let rafId = 0;
    const scheduleSync = () => {
      if (rafId !== 0) return;
      rafId = window.requestAnimationFrame(() => {
        rafId = 0;
        syncHudExport(host, blockingRef.current);
      });
    };
    const observer = new MutationObserver(scheduleSync);
    observer.observe(host, { childList: true, subtree: true });
    window.addEventListener("resize", scheduleSync);
    return () => {
      if (rafId !== 0) window.cancelAnimationFrame(rafId);
      observer.disconnect();
      window.removeEventListener("resize", scheduleSync);
    };
  }, [host]);

  if (!snap) {
    return null;
  }

  if (!snap.inGame || !snap.hero) {
    return <PregameScreens session={snap.session} />;
  }

  return (
    <>
      <OuterTouchHud
        snap={snap}
        activeSheet={activeSheet}
        onOpenSheet={(s) => {
          setMoreOpen(false);
          setActiveSheet(s);
        }}
        moreOpen={moreOpen}
        setMoreOpen={setMoreOpen}
      />

      {activeSheet === "chat" && snap.chat && (
        <ChatDrawer chat={snap.chat} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "tasks" && (
        <TasksSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "character" && snap.character && (
        <CharacterSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "skills" && snap.skills && (
        <SkillsSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "bag" && snap.bag && (
        <BagEquipSheet
          snap={snap}
          onClose={() => setActiveSheet(null)}
          onOpenSheet={setActiveSheet}
        />
      )}
      {activeSheet === "craft" && snap.craft && snap.workshop && (
        <CraftWorkshopSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "map" && snap.minimap && (
        <MapSearchSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "shop" && snap.shop && (
        <ShopSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {activeSheet === "storage" && snap.storage && (
        <StorageSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {(activeSheet === "social" || activeSheet === "guild") && snap.social && (
        <SocialGuildSheet
          snap={snap}
          initialTab={activeSheet === "guild" ? "guild" : "team"}
          onOpenSheet={setActiveSheet}
          onClose={() => setActiveSheet(null)}
        />
      )}
      {activeSheet === "vending" && snap.vending && (
        <VendingSheet snap={snap} onClose={() => setActiveSheet(null)} />
      )}
      {(activeSheet === "activity" ||
        activeSheet === "mail" ||
        activeSheet === "assistant" ||
        activeSheet === "ranking" ||
        activeSheet === "log" ||
        activeSheet === "settings") && (
        <UtilitySheet
          kind={activeSheet}
          snap={snap}
          onClose={() => setActiveSheet(null)}
        />
      )}

      {snap.convo && <DialogueSheet convo={snap.convo} />}
      {snap.prompt && <PromptModal prompt={snap.prompt} />}
    </>
  );
}

function mount(): void {
  if (new URLSearchParams(window.location.search).get("hud") !== "mobile") {
    return;
  }
  const frame = document.getElementById("game-frame") ?? document.body;
  let host = document.getElementById("xlqy-mobile-root");
  if (!host) {
    host = document.createElement("div");
    host.id = "xlqy-mobile-root";
    frame.appendChild(host);
  }
  applySafeAreaCssVars();
  render(<MobileRootApp host={host} />, host);
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", mount, { once: true });
} else {
  mount();
}
