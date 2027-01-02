import { useEffect, useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';

/** Re-render on every facade revision. */
export function useSnapshot(driver: GameDriver): Snapshot {
  const [snapshot, setSnapshot] = useState(driver.snapshot);
  useEffect(() => driver.subscribe(() => setSnapshot(driver.snapshot)), [driver]);
  return snapshot;
}
