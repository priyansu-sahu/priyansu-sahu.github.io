import { lookKey } from '../recipes/look';
import type { Desk } from '../store';
import type { Look, Meta, Shot } from '../types';

export function shown(desk: Desk): Shot[] {
  const { filter, metas } = desk;
  return desk.shots.filter((s) => {
    if (s.gone) return false;
    if (filter.mark === 'open' ? s.mark !== null : filter.mark !== 'all' && s.mark !== filter.mark) return false;
    if (filter.only === 'raw' && !s.files.some((f) => f.kind === 'raw')) return false;
    if (filter.only === 'new' && s.imported) return false;
    const meta = metas[s.n];
    if (filter.crop !== null && meta?.crop !== filter.crop) return false;
    if (filter.look !== null && !(meta?.recipe && lookKey(meta.recipe.look) === filter.look)) return false;
    return true;
  });
}

export interface FoundLook {
  key: string;
  look: Look;
  recipe: NonNullable<Meta['recipe']>;
  shots: number[];
}

/** The looks in the open photos, the most used first. */
export function looksIn(desk: Desk): FoundLook[] {
  const found = new Map<string, FoundLook>();
  desk.metas.forEach((meta, n) => {
    if (!meta?.recipe || desk.shots[n]?.gone) return;
    const key = lookKey(meta.recipe.look);
    const known = found.get(key);
    if (known) known.shots.push(n);
    else found.set(key, { key, look: meta.recipe.look, recipe: meta.recipe, shots: [n] });
  });
  return [...found.values()].sort((a, b) => b.shots.length - a.shots.length);
}

export interface Row {
  y: number;
  height: number;
  day?: { title: string; count: number };
  shots?: Shot[];
}

export const GAP = 14;
const CAPTION = 24;
const DAY = 46;

/** Places the shots in rows under their days. */
export function layOut(shots: Shot[], width: number, cell: number, title: (taken: string) => string): { rows: Row[]; height: number; columns: number; size: number } {
  const columns = Math.max(1, Math.floor((width + GAP) / (cell + GAP)));
  const size = Math.floor((width - GAP * (columns - 1)) / columns);
  const height = Math.round((size * 2) / 3) + CAPTION + GAP;
  const rows: Row[] = [];
  let y = 0;
  let at = 0;
  while (at < shots.length) {
    const date = shots[at]!.taken?.slice(0, 10) ?? '';
    let end = at;
    while (end < shots.length && (shots[end]!.taken?.slice(0, 10) ?? '') === date) end++;
    rows.push({ y, height: DAY, day: { title: date ? title(date) : 'No date', count: end - at } });
    y += DAY;
    for (; at < end; at += columns) {
      rows.push({ y, height, shots: shots.slice(at, Math.min(at + columns, end)) });
      y += height;
    }
    at = end;
  }
  return { rows, height: y, columns, size };
}

/** The shot one step from `from` in a direction, as the rows lie. */
export function neighbour(rows: Row[], from: number | null, dx: number, dy: number): number | null {
  const lines = rows.flatMap((r) => (r.shots ? [r.shots] : []));
  const all = lines.flat();
  if (all.length === 0) return null;
  const at = all.findIndex((s) => s.n === from);
  if (at < 0) return all.at(-1)!.n;
  if (dx !== 0) return all[Math.min(all.length - 1, Math.max(0, at + dx))]!.n;
  const line = lines.findIndex((l) => l.some((s) => s.n === from));
  const column = lines[line]!.findIndex((s) => s.n === from);
  const next = lines[line + dy];
  return next ? next[Math.min(column, next.length - 1)]!.n : from;
}

/** The shot to go on to from one, when some leave the sheet: the next that
 *  stays, or the last one before. */
export function onward(shots: Shot[], leaving: number[], from: number | null): number | null {
  const gone = new Set(leaving);
  const at = shots.findIndex((s) => s.n === from);
  const stays = (s: Shot): boolean => !gone.has(s.n);
  return (shots.slice(at + 1).find(stays) ?? shots.slice(0, at + 1).findLast(stays))?.n ?? null;
}
