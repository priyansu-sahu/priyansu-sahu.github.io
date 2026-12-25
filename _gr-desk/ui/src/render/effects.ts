// What an Image Control does to a photo beyond each pixel's colour: Shading,
// Clarity, Grain and HDR Tone, on the brightness of the developed picture.
//
// The camera works on its full frame and a preview on a picture a fraction of
// that size, so each effect is done as that picture would show it. Sharpness
// is left out: it changes edges a pixel or two wide, which a small picture
// does not hold. Ported from GR Photo (MIT); see NOTICE.md.

import { clamp } from './maths';
import type { Look } from './look';

/** The long side of the GR IV's frame. */
export const FRAME = 6192;

export class Plane {
  readonly values: Float32Array;
  constructor(readonly width: number, readonly height: number, values?: Float32Array) {
    this.values = values ?? new Float32Array(width * height);
  }

  /** Half the size, each value the mean of a 2 × 2 block. */
  halved(): Plane {
    const { width, height, values } = this;
    const out = new Plane((width + 1) >> 1, (height + 1) >> 1);
    let at = 0;
    for (let y = 0; y < out.height; y++) {
      const top = 2 * y * width;
      const bottom = Math.min(2 * y + 1, height - 1) * width;
      for (let x = 0; x < out.width; x++) {
        const left = 2 * x;
        const right = Math.min(left + 1, width - 1);
        out.values[at++] = (values[top + left]! + values[top + right]! + values[bottom + left]! + values[bottom + right]!) / 4;
      }
    }
    return out;
  }

  /** Every other value of every other row. */
  everyOther(): Plane {
    const out = new Plane((this.width + 1) >> 1, (this.height + 1) >> 1);
    let at = 0;
    for (let y = 0; y < out.height; y++) {
      for (let x = 0; x < out.width; x++) out.values[at++] = this.values[2 * y * this.width + 2 * x]!;
    }
    return out;
  }

  /** Twice the size, undoing the placement of `halved`. */
  doubled(width: number, height: number): Plane {
    return this.enlarged(width, height, -0.5);
  }

  /** Twice the size, undoing the placement of `everyOther`. */
  spread(width: number, height: number): Plane {
    return this.enlarged(width, height, 0);
  }

  private enlarged(width: number, height: number, shift: number): Plane {
    const taps = (count: number, from: number) => {
      const low = new Int32Array(count), high = new Int32Array(count), part = new Float32Array(count);
      for (let i = 0; i < count; i++) {
        const position = (i + shift) / 2;
        const floor = Math.floor(position);
        low[i] = clamp(floor, 0, from - 1);
        high[i] = clamp(floor + 1, 0, from - 1);
        part[i] = position - floor;
      }
      return { low, high, part };
    };
    const columns = taps(width, this.width);
    const rows = taps(height, this.height);
    const wide = new Float32Array(width * this.height);
    for (let y = 0; y < this.height; y++) {
      const from = y * this.width;
      const to = y * width;
      for (let x = 0; x < width; x++) {
        const a = this.values[from + columns.low[x]!]!;
        wide[to + x] = a + (this.values[from + columns.high[x]!]! - a) * columns.part[x]!;
      }
    }
    const out = new Plane(width, height);
    for (let y = 0; y < height; y++) {
      const low = rows.low[y]! * width, high = rows.high[y]! * width, part = rows.part[y]!, to = y * width;
      for (let x = 0; x < width; x++) {
        const a = wide[low + x]!;
        out.values[to + x] = a + (wide[high + x]! - a) * part;
      }
    }
    return out;
  }

  /** Each value replaced by a weighted sum of the square around it. */
  filtered(kernel: readonly number[]): Plane {
    const side = Math.round(Math.sqrt(kernel.length));
    const reach = side >> 1;
    const { width, height, values } = this;
    const across = width + 2 * reach;
    const padded = new Float32Array(across * (height + 2 * reach));
    for (let y = 0; y < height + 2 * reach; y++) {
      const from = clamp(y - reach, 0, height - 1) * width;
      for (let x = 0; x < across; x++) padded[y * across + x] = values[from + clamp(x - reach, 0, width - 1)]!;
    }
    const out = new Plane(width, height);
    const sums = new Float64Array(width);
    for (let y = 0; y < height; y++) {
      sums.fill(0);
      for (let k = 0; k < kernel.length; k++) {
        const weight = kernel[k]!;
        const from = (y + Math.floor(k / side)) * across + (k % side);
        for (let x = 0; x < width; x++) sums[x]! += weight * padded[from + x]!;
      }
      out.values.set(sums, y * width);
    }
    return out;
  }
}

/** Brightness and colour as JPEG holds them, 0 to 255 with colour about 128. */
export interface Picture {
  y: Plane;
  cb: Plane;
  cr: Plane;
}

export interface Effects {
  shading: number;
  clarity: number;
  hdr: number;
  grain: { strength: number; size: number; grey: boolean } | null;
}

export function effectsOf(look: Look): Effects {
  const v = (name: string, low: number, high: number): number => clamp(look.values[name] ?? 0, low, high);
  // The camera holds everything else at neutral under HDR Tone.
  if (look.base === 'hdr-tone') return { shading: 0, clarity: 0, grain: null, hdr: v('hdrLevel', 0, 3) };
  return {
    shading: v('shading', -4, 4),
    // Soft Monotone is soft because the camera holds its Clarity at −3.
    clarity: look.base === 'soft-monotone' ? -3 : v('clarity', -4, 4),
    hdr: 0,
    grain: v('grain', 0, 1) === 0 ? null : {
      strength: v('grainStrength', 0, 2),
      size: v('grainSize', 0, 2),
      grey: look.base.endsWith('monotone') || look.base === 'monotone' || look.base === 'hi-contrast-bw',
    },
  };
}

const levelOf = (scale: number): number => (scale <= 1 ? 0 : Math.round(Math.log2(scale)));

export const canUndo = (e: Effects): boolean => e.shading !== 0 || e.clarity !== 0;

const sameGrain = (a: Effects['grain'], b: Effects['grain']): boolean =>
  a === b || (!!a && !!b && a.strength === b.strength && a.size === b.size && a.grey === b.grey);

/** Whether `e` changes a photo that already went through `over`. */
export const changes = (e: Effects, over: Effects): boolean =>
  canUndo(e) || e.hdr !== 0 || (e.grain !== null && !sameGrain(e.grain, over.grain));

/** Puts the effects on a photo that was taken with `over`, whose grain is
 *  still in it. `scale` is how many of the frame's pixels lie across one of
 *  the picture's. */
export function applyEffects(p: Picture, e: Effects, scale: number, over?: Effects): void {
  const level = levelOf(scale);
  shade(p.y, e.shading);
  if (e.clarity !== 0) replace(p.y, bands(p.y, clarityGains(e.clarity), level));
  if (e.grain) addGrain(p, grainAt(e.grain, scale), over?.grain ? grainAt(over.grain, scale) : null);
  if (e.hdr !== 0) hdrTone(p.y, e.hdr, level);
}

/** Takes out what can be taken out: Clarity, and Shading where it did not
 *  clip. */
export function undoEffects(p: Picture, e: Effects, scale: number): void {
  if (e.clarity !== 0) replace(p.y, bands(p.y, clarityGains(e.clarity).map((g) => 1 / g), levelOf(scale)));
  shade(p.y, e.shading, true);
}

function replace(plane: Plane, by: Plane): void {
  for (let i = 0; i < plane.values.length; i++) plane.values[i] = clamp(by.values[i]!, 0, 255);
}

/** A gain that grows with the square of the distance from the centre, to
 *  −2 stops or +1⅓ in the corners at the ends of the slider. */
export function shade(plane: Plane, step: number, undo = false): void {
  if (step === 0) return;
  const corner = 2 ** (step < 0 ? step / 2 : step / 3);
  const cx = (plane.width - 1) / 2, cy = (plane.height - 1) / 2;
  const reach = cx * cx + cy * cy;
  if (reach === 0) return;
  const { values } = plane;
  let i = 0;
  for (let y = 0; y < plane.height; y++) {
    for (let x = 0; x < plane.width; x++, i++) {
      const share = Math.min(((x - cx) ** 2 + (y - cy) ** 2) / reach, 1);
      const v = values[i]!;
      if (!undo) {
        values[i] = v + share * (Math.min(255, corner * v) - v);
        continue;
      }
      const plain = v / (1 + share * (corner - 1));
      if (corner * plain <= 255) {
        values[i] = plain;
      } else {
        // It clipped: the darkest value that would have.
        const least = 255 / corner;
        values[i] = share < 1 ? clamp((v - 255 * share) / (1 - share), least, 255) : least;
      }
    }
  }
}

/** The gain on each band of detail, finest first. */
const clarityGains = (step: number): number[] => [0, 0.08, 0.1, 0.1, 0.1, 0.1, 0.08, 0.07].map((e) => 2 ** (e * step));

/** What enlarging a plane and halving it again does to it. */
const softened = [1, 6, 1, 6, 36, 6, 1, 6, 1].map((n) => n / 64);

/** The picture with its bands of detail multiplied by `gains`. It is level
 *  `level` of the camera's own pyramid, so its finest band is that one; the
 *  band just finer still leaves a trace. */
export function bands(picture: Plane, gains: readonly number[], level: number): Plane {
  const gain = (band: number): number => gains[band] ?? 1;
  let last = gains.length - 1;
  while (last >= 0 && gains[last] === 1) last--;

  const rebuilt = (from: Plane, band: number): Plane => {
    if (band > last || from.width < 2 || from.height < 2) return from;
    const coarse = from.halved();
    const smooth = coarse.doubled(from.width, from.height);
    const below = rebuilt(coarse, band + 1);
    const under = below === coarse ? smooth : below.doubled(from.width, from.height);
    const out = new Plane(from.width, from.height);
    const g = gain(band);
    for (let i = 0; i < out.values.length; i++) {
      out.values[i] = under.values[i]! + (from.values[i]! - smooth.values[i]!) * g;
    }
    return out;
  };

  const own = rebuilt(picture, level);
  const finer = level >= 1 ? gain(level - 1) : 1;
  if (finer === 1) return own;
  const rest = new Plane(picture.width, picture.height);
  for (let i = 0; i < rest.values.length; i++) rest.values[i] = own.values[i]! - finer * picture.values[i]!;
  const out = rest.filtered(softened);
  for (let i = 0; i < out.values.length; i++) out.values[i]! += finer * picture.values[i]!;
  return out;
}

// By intensity, then size: the most the camera's grain moves brightness and,
// on colour looks, colour.
const colourLimit = [[8, 10, 13], [15, 20, 25], [30, 40, 50]];
const greyLimit = [[15, 20, 25], [30, 40, 50], [60, 80, 100]];
const chromaLimit = [[1, 2, 3], [3, 5, 6], [6, 9, 12]];

interface GrainAt {
  spread: number;
  y: number;
  c: number;
}

/** The camera's grain once its frame is averaged down to the picture. */
function grainAt(g: NonNullable<Effects['grain']>, scale: number): GrainAt {
  const edge = [0.55, 0.83, 1.03][g.size]!;
  const whole = [0.506, 0.356, 0.291][g.size]!;
  const atTwo = (2 - edge) / 4;
  const left = scale >= 2
    ? (scale - edge) / (scale * scale)
    : whole + (atTwo - whole) * (clamp(scale, 1, 2) - 1);
  return {
    spread: left / Math.sqrt(3),
    y: (g.grey ? greyLimit : colourLimit)[g.strength]![g.size]!,
    c: g.grey ? 0 : chromaLimit[g.strength]![g.size]!,
  };
}

/** The same noise every time, so that a preview does not flicker. */
function noise(count: number, seed: number): Float32Array {
  const out = new Float32Array(count);
  let s = seed >>> 0;
  for (let i = 0; i < count; i++) {
    let sum = 0;
    for (let k = 0; k < 4; k++) {
      s ^= s << 13;
      s ^= s >>> 17;
      s ^= s << 5;
      sum += s & 0xffff;
    }
    out[i] = (sum / 0x10000 - 2) * Math.sqrt(3);
  }
  return out;
}

function addGrain(p: Picture, grain: GrainAt, already: GrainAt | null): void {
  const count = p.y.values.length;
  // Grain never clips: it moves a pixel by no more than its distance from
  // black or white.
  const lumaBy = (g: GrainAt, y: number): number => clamp(Math.min(y, 255 - y), 0, g.y) * g.spread;
  // And it thins near grey.
  const chromaBy = (g: GrainAt, c: number): number =>
    Math.trunc(g.c * clamp(0.72 + 0.04 * (Math.abs(c - 127) - 3), 0.72, 1)) * g.spread;
  const add = (plane: Plane, seed: number, by: (g: GrainAt, v: number) => number, limit: boolean): void => {
    const n = noise(count, seed);
    for (let i = 0; i < count; i++) {
      const v = limit ? clamp(plane.values[i]!, 0, 255) : plane.values[i]!;
      const had = already ? by(already, v) : 0;
      const wanted = by(grain, v);
      if (wanted > had) plane.values[i] = v + Math.sqrt(wanted * wanted - had * had) * n[i]!;
    }
  };
  add(p.y, 0x9e3779b9, lumaBy, true);
  if (grain.c !== 0) {
    add(p.cb, 0x7f4a7c15, chromaBy, false);
    add(p.cr, 0x7f4a7c16, chromaBy, false);
  }
}

const hdrSmooth = [4, 28, 4, 28, 128, 28, 4, 28, 4].map((n) => n / 256);
const hdrBlur = [4, 8, 8, 8, 4, 8, 12, 16, 12, 8, 8, 16, 32, 16, 8, 8, 12, 16, 12, 8, 4, 8, 8, 8, 4].map((n) => n / 256);

type Bend = readonly [at: readonly number[], to: readonly number[]];
const finest: Bend = [[0, 0.5, 1, 1.5, 2.5, 18, 127.5], [0, 1.9375, 12.9375, 17.1051, 17.4747, 18.0055, 72.8637]];
const fine: Bend = [[0, 0.5, 1, 1.5, 2.5, 18, 127.5], [0, 1.5, 12.375, 17.1051, 17.4747, 18.0055, 72.8637]];
const coarse: Bend = [[0, 18, 127.5], [0, 6.2791, 25.4813]];

/** What HDR Tone makes of a difference between neighbours: small ones are
 *  pushed up, large ones held back. */
function bent([at, to]: Bend, difference: number): number {
  const size = Math.abs(difference);
  let i = 1;
  while (i < at.length - 1 && size > at[i]!) i++;
  const part = clamp((size - at[i - 1]!) / (at[i]! - at[i - 1]!), 0, 1);
  const v = to[i - 1]! + (to[i]! - to[i - 1]!) * part;
  return difference < 0 ? -v : v;
}

function hdrRebuilt(from: Plane, level: number): Plane {
  if (level > 10 || from.width < 2 || from.height < 2) return from;
  const smooth = from.filtered(hdrSmooth);
  const next = smooth.everyOther();
  const { width, height } = from;
  const spread = next.spread(width, height).filtered(hdrBlur);
  const below = hdrRebuilt(next, level + 1).spread(width, height).filtered(hdrBlur);
  const gain = level < 5 ? 0x1333 / 4096 : 1;
  const bend = level < 2 ? finest : level < 7 ? fine : coarse;
  const out = new Plane(width, height);
  for (let i = 0; i < out.values.length; i++) {
    const z = smooth.values[i]!;
    const band = clamp(gain * (from.values[i]! - z) + bent(bend, z - spread.values[i]!), -512, 512);
    out.values[i] = clamp(below.values[i]! + band, -512, 512);
  }
  return out;
}

function hdrTone(y: Plane, strength: number, level: number): void {
  const weight = 2 ** (strength - 1) / 4;
  const start = level === 0 ? y.everyOther() : y;
  const change = hdrRebuilt(start, Math.max(level - 1, 0));
  for (let i = 0; i < change.values.length; i++) {
    change.values[i] = clamp(change.values[i]! - (0x100a / 4096) * start.values[i]!, -256, 255.94);
  }
  const whole = level === 0 ? change.spread(y.width, y.height) : change;
  for (let i = 0; i < y.values.length; i++) y.values[i] = clamp(y.values[i]! + weight * whole.values[i]!, 0, 255);
}
