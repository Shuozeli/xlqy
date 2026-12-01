// Start-up milestones (ms since navigation start), kept on `window.__xlqyMarks`
// and logged once each as `[xlqy-mark] <name> <ms>` (the Android shell copies
// console lines to logcat, so a device run can time a cold start).
const marks: Record<string, number> = {};
Object.assign(window, { __xlqyMarks: marks });

export function mark(name: string): void {
  if (name in marks) return;
  marks[name] = Math.round(performance.now());
  console.info(`[xlqy-mark] ${name} ${marks[name]}`);
}
