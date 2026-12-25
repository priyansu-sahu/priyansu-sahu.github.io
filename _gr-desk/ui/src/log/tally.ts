// How often each setting was used, counted into the steps the camera has.

import type { Meta } from '../types';

export interface Bin {
  label: string;
  /** Written under the column; the others are named when pointed at. */
  tick?: string;
  count: number;
}

const apertures = [2.8, 3.2, 3.5, 4, 4.5, 5, 5.6, 6.3, 7.1, 8, 9, 10, 11, 13, 14, 16];
const wholeStops = new Set([2.8, 4, 5.6, 8, 11, 16]);

const closest = (values: readonly number[], to: number): number =>
  values.reduce((best, v, i) => (Math.abs(Math.log(v / to)) < Math.abs(Math.log(values[best]! / to)) ? i : best), 0);

const count = <T>(values: readonly T[], bins: number, place: (v: T) => number): number[] => {
  const out = new Array<number>(bins).fill(0);
  for (const v of values) out[place(v)]!++;
  return out;
};

const has = <K extends keyof Meta>(metas: Meta[], key: K): NonNullable<Meta[K]>[] =>
  metas.map((m) => m[key]).filter((v): v is NonNullable<Meta[K]> => v !== null && v !== undefined);

export function byAperture(metas: Meta[]): Bin[] {
  const counts = count(has(metas, 'aperture'), apertures.length, (a) => closest(apertures, a));
  return apertures.map((a, i) => ({
    label: `F${a.toFixed(1)}`,
    ...(wholeStops.has(a) ? { tick: a < 10 ? a.toFixed(1) : String(a) } : {}),
    count: counts[i]!,
  }));
}

const speeds = [1, 2, 4, 8, 15, 30, 60, 125, 250, 500, 1000, 2000, 4000];

export function byShutter(metas: Meta[]): Bin[] {
  const counts = count(has(metas, 'shutter'), speeds.length, (s) => closest(speeds, 1 / s));
  return speeds.map((s, i) => {
    const label = s === 1 ? '1″' : `1/${s}`;
    return { label, ...(i % 3 === 0 ? { tick: label } : {}), count: counts[i]! };
  });
}

const isos = [100, 200, 400, 800, 1600, 3200, 6400, 12800, 25600, 51200, 102400];

export function byIso(metas: Meta[]): Bin[] {
  const counts = count(has(metas, 'iso'), isos.length, (n) => closest(isos, n));
  return isos.map((n, i) => ({
    label: `ISO ${n.toLocaleString('en')}`,
    ...(i % 2 === 0 ? { tick: n >= 10000 ? `${Math.round(n / 1000)}K` : String(n) } : {}),
    count: counts[i]!,
  }));
}

export function byHour(metas: Meta[]): Bin[] {
  const counts = count(has(metas, 'taken'), 24, (t) => Number(t.slice(11, 13)));
  return counts.map((n, h) => ({
    label: `${h}:00 to ${h + 1}:00`,
    ...(h % 6 === 0 ? { tick: `${h}:00` } : {}),
    count: n,
  }));
}

/** Only the crops this body has, narrowest view last. */
export function byCrop(metas: Meta[]): Bin[] {
  const crops = has(metas, 'crop');
  const steps = crops.some((c) => c === 40 || c === 71) ? [40, 50, 71] : [28, 35, 50];
  return steps.map((mm) => ({ label: `${mm}mm`, tick: `${mm}mm`, count: crops.filter((c) => c === mm).length }));
}

export const most = (bins: Bin[]): Bin | null => {
  const top = bins.reduce<Bin | null>((a, b) => (b.count > (a?.count ?? 0) ? b : a), null);
  return top;
};
