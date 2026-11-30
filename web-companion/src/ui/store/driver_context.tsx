// The only bridge between React and the game: components read the facade's
// plain snapshot through these hooks and dispatch GameDriver methods.
import { createContext, useContext, useSyncExternalStore, type ReactNode } from 'react';
import type { GameDriver } from '../../app/driver';
import type { LinkState } from '../../app/link_monitor';
import type { AppSnapshot } from '../../app/view_model';

const DriverContext = createContext<GameDriver | null>(null);

export function DriverProvider({ driver, children }: { readonly driver: GameDriver; readonly children: ReactNode }) {
  return <DriverContext value={driver}>{children}</DriverContext>;
}

export function useDriver(): GameDriver {
  const driver = useContext(DriverContext);
  if (!driver) throw new Error('useDriver outside DriverProvider');
  return driver;
}

/** The latest facade snapshot; re-renders only when the facade revision changes. */
export function useSnapshot(): AppSnapshot {
  const driver = useDriver();
  return useSyncExternalStore(
    (notify) => driver.subscribe(notify),
    () => driver.snapshot,
  );
}

/** Socket state and approximate latency. */
export function useLink(): LinkState {
  const driver = useDriver();
  return useSyncExternalStore(
    (notify) => driver.link.subscribe(notify),
    () => driver.link.state,
  );
}
