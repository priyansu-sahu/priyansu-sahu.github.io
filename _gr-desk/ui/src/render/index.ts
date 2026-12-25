// A photo taken with one recipe, shown under another.

import { applyEffects, canUndo, changes, effectsOf, FRAME, Plane, undoEffects, type Picture } from './effects';
import { fit, Stages, type Look } from './look';

export { fit, isMonochrome, type Fit, type Look } from './look';

/** 8-bit R, G, B, A, row by row. */
export interface Pixels {
  data: Uint8ClampedArray;
  width: number;
  height: number;
}

/** A photo with no recipe of its own is taken to be Standard, untouched. */
export const standard: Look = { base: 'standard', values: {} };

/** Colours are looked up in a table this many steps wide; a coarser one is
 *  quicker to fill while a slider is moving. */
export type Steps = 33 | 49;

/** One photo, ready to be shown under any recipe. */
export class Preview {
  private readonly from: Look;
  private readonly scene = new Map<Steps, Float64Array>();

  constructor(private readonly photo: Pixels, from: Look | null) {
    this.from = from ?? standard;
  }

  render(to: Look, steps: Steps = 49): Pixels {
    const { width, height, data } = this.photo;
    const out: Pixels = { data: new Uint8ClampedArray(data.length), width, height };
    if (fit(this.from, to) === 'unusable') {
      out.data.set(data);
      return out;
    }
    const table = this.table(to, steps);
    const before = effectsOf(this.from);
    const after = effectsOf(to);
    if (!canUndo(before) && !changes(after, before)) {
      throughTable(table, steps, data, out.data);
      return out;
    }
    const scale = FRAME / Math.max(width, height);
    let plain = data;
    if (canUndo(before)) {
      const p = split(this.photo);
      undoEffects(p, before, scale);
      plain = new Uint8ClampedArray(data.length);
      join(p, plain);
    }
    throughTable(table, steps, plain, out.data);
    if (changes(after, before)) {
      const p = split(out);
      applyEffects(p, after, scale, before);
      join(p, out.data);
    }
    return out;
  }

  /** The new colour of every colour of the photo's. */
  private table(to: Look, steps: Steps): Float32Array {
    let scene = this.scene.get(steps);
    const v = new Float64Array(3);
    if (!scene) {
      scene = new Float64Array(steps ** 3 * 3);
      const stages = Stages.of(this.from);
      let at = 0;
      for (let b = 0; b < steps; b++) {
        for (let g = 0; g < steps; g++) {
          for (let r = 0; r < steps; r++) {
            v[0] = r / (steps - 1);
            v[1] = g / (steps - 1);
            v[2] = b / (steps - 1);
            stages.decode(v);
            scene.set(v, at);
            at += 3;
          }
        }
      }
      this.scene.set(steps, scene);
    }
    const stages = Stages.of(to);
    const out = new Float32Array(scene.length);
    for (let at = 0; at < scene.length; at += 3) {
      v[0] = scene[at]!;
      v[1] = scene[at + 1]!;
      v[2] = scene[at + 2]!;
      stages.encode(v);
      out[at] = v[0]! * 255;
      out[at + 1] = v[1]! * 255;
      out[at + 2] = v[2]! * 255;
    }
    return out;
  }
}

function throughTable(table: Float32Array, steps: number, from: Uint8ClampedArray, to: Uint8ClampedArray): void {
  const perCode = (steps - 1) / 255;
  const nextG = steps * 3, nextB = steps * steps * 3;
  // The place of each 8-bit value in the table, worked out once.
  const low = new Int32Array(256), part = new Float32Array(256);
  for (let i = 0; i < 256; i++) {
    low[i] = Math.min(Math.floor(i * perCode), steps - 2);
    part[i] = i * perCode - low[i]!;
  }
  for (let i = 0; i < from.length; i += 4) {
    const r = from[i]!, g = from[i + 1]!, b = from[i + 2]!;
    const at = low[b]! * nextB + low[g]! * nextG + low[r]! * 3;
    const pr = part[r]!, pg = part[g]!, pb = part[b]!;
    for (let c = 0; c < 3; c++) {
      const k = at + c;
      const a0 = table[k]! + (table[k + 3]! - table[k]!) * pr;
      const a1 = table[k + nextG]! + (table[k + nextG + 3]! - table[k + nextG]!) * pr;
      const b0 = table[k + nextB]! + (table[k + nextB + 3]! - table[k + nextB]!) * pr;
      const b1 = table[k + nextB + nextG]! + (table[k + nextB + nextG + 3]! - table[k + nextB + nextG]!) * pr;
      const near = a0 + (a1 - a0) * pg;
      to[i + c] = near + (b0 + (b1 - b0) * pg - near) * pb;
    }
    to[i + 3] = 255;
  }
}

function split({ data, width, height }: Pixels): Picture {
  const p: Picture = { y: new Plane(width, height), cb: new Plane(width, height), cr: new Plane(width, height) };
  for (let i = 0, k = 0; k < data.length; i++, k += 4) {
    const r = data[k]!, g = data[k + 1]!, b = data[k + 2]!;
    const y = 0.299 * r + 0.587 * g + 0.114 * b;
    p.y.values[i] = y;
    p.cb.values[i] = (b - y) / 1.772 + 128;
    p.cr.values[i] = (r - y) / 1.402 + 128;
  }
  return p;
}

function join({ y, cb, cr }: Picture, data: Uint8ClampedArray): void {
  for (let i = 0, k = 0; k < data.length; i++, k += 4) {
    const l = y.values[i]!;
    const r = l + 1.402 * (cr.values[i]! - 128);
    const b = l + 1.772 * (cb.values[i]! - 128);
    data[k] = r;
    data[k + 1] = (l - 0.299 * r - 0.114 * b) / 0.587;
    data[k + 2] = b;
    data[k + 3] = 255;
  }
}
