// Source rich text in NPC/task strings: `<color=r,g,b>…</color>` and `<BR>`.
import type { ComponentChildren } from 'preact';

export interface Run {
  text: string;
  color: string | null;
  br: boolean;
}

export function parseMarkup(source: string): Run[] {
  const runs: Run[] = [];
  const colors: string[] = [];
  const pattern = /<color=(\d+),(\d+),(\d+)>|<\/color>|<br\s*\/?>/gi;
  let last = 0;
  for (let m = pattern.exec(source); m; m = pattern.exec(source)) {
    if (m.index > last) runs.push({ text: source.slice(last, m.index), color: colors.at(-1) ?? null, br: false });
    if (m[1] !== undefined) colors.push(`rgb(${m[1]},${m[2]},${m[3]})`);
    else if (m[0].toLowerCase().startsWith('</color')) colors.pop();
    else runs.push({ text: '', color: null, br: true });
    last = m.index + m[0].length;
  }
  if (last < source.length) runs.push({ text: source.slice(last), color: colors.at(-1) ?? null, br: false });
  return runs;
}

export function plainText(source: string): string {
  return parseMarkup(source).map((r) => (r.br ? '\n' : r.text)).join('');
}

export function Markup({ text }: { text: string }): ComponentChildren {
  return parseMarkup(text).map((run, i) => (run.br ? <br key={i} /> : run.color ? <span key={i} style={{ color: run.color }}>{run.text}</span> : run.text));
}
