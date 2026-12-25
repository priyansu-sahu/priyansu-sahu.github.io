// Numbers and dates the way the camera shows them.

import type { Beside, Meta, Shot } from './types';

export const shutter = (s: number | null): string => {
  if (!s) return '–';
  if (s >= 0.3) return `${Number(s.toFixed(1))}″`;
  return `1/${Math.round(1 / s)}`;
};

export const aperture = (a: number | null): string => (a ? `F${a.toFixed(1)}` : '–');

export const ev = (v: number | null): string => {
  if (v === null) return '–';
  const n = Math.round(v * 10) / 10;
  return n === 0 ? '±0' : `${n > 0 ? '+' : '−'}${Math.abs(n).toFixed(1)}`;
};

/** A slider step with a real minus sign. */
export const signed = (n: number): string => (n === 0 ? '0' : n > 0 ? `+${n}` : `−${-n}`);

export function size(bytes: number): string {
  if (bytes < 1e6) return `${Math.max(1, Math.round(bytes / 1e3))} KB`;
  if (bytes < 1e9) return `${Math.round(bytes / 1e6)} MB`;
  return `${(bytes / 1e9).toFixed(1)} GB`;
}

export const count = (n: number, one: string, many = `${one}s`): string => `${n.toLocaleString('en')} ${n === 1 ? one : many}`;

/** Camera time has no zone, so it is taken apart and never converted. */
function parts(taken: string): Date {
  const [d, t] = taken.split('T') as [string, string];
  const [y, m, day] = d.split('-').map(Number) as [number, number, number];
  const [h, min, s] = t.split(':').map(Number) as [number, number, number];
  return new Date(y, m - 1, day, h, min, s);
}

const dayFormat = new Intl.DateTimeFormat('en-GB', { weekday: 'long', day: 'numeric', month: 'long', year: 'numeric' });
const shortDay = new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'short', year: 'numeric' });

export const day = (taken: string): string => dayFormat.format(parts(`${taken.slice(0, 10)}T00:00:00`));
export const dayShort = (taken: string): string => shortDay.format(parts(`${taken.slice(0, 10)}T00:00:00`));
export const clock = (taken: string): string => taken.slice(11, 19);

/** `100-0412`, as the camera numbers a photo in playback. */
export const number = (s: Shot): string => {
  const folder = /^(\d{3})/.exec(s.folder)?.[1];
  const file = /(\d{4})$/.exec(s.stem)?.[1];
  return folder && file ? `${folder}-${file}` : s.stem;
};

export const shift = (b: Beside): string => {
  const one = (n: number | undefined, plus: string, minus: string): string => (n ? `${n > 0 ? plus : minus}${Math.abs(n)}` : '');
  return one(b.shiftGreen, 'G', 'M') + one(b.shiftAmber, 'A', 'B');
};

/** The settings a recipe needs that are not Image Control's, by name. */
export function besideRows(b: Beside): [string, string][] {
  const rows: [string, string | undefined][] = [
    ['White Balance', [b.whiteBalance, shift(b)].filter(Boolean).join(', ')],
    ['Highlight Correction', b.highlightCorrection],
    ['Shadow Correction', b.shadowCorrection],
    ['Noise Reduction', b.noiseReduction],
    ['ISO', b.iso],
    ['Exposure', b.exposure?.replace(/^-/, '−')],
  ];
  return rows.filter((r): r is [string, string] => !!r[1]);
}

export const focusOf = (m: Meta): string | null => (m.focus === 'Snap' && m.snap ? `Snap ${m.snap}` : m.focus);
