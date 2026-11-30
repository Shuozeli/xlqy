// Which lines of a capped, newest-last log are new since the previous copy
// (the facade drops the oldest lines once its limit is reached). Used only to
// decide which notices/chat lines to toast.

/** Lines of `next` that were not in `previous`. */
export function freshLines(previous: readonly string[], next: readonly string[]): readonly string[] {
  if (previous === next) return [];
  // Smallest shift d such that previous[d..] is a prefix of next.
  for (let shift = 0; shift <= previous.length; shift += 1) {
    const kept = previous.length - shift;
    if (kept > next.length) continue;
    let matches = true;
    for (let index = 0; index < kept; index += 1) {
      if (previous[shift + index] !== next[index]) {
        matches = false;
        break;
      }
    }
    if (matches) return next.slice(kept);
  }
  return next;
}
