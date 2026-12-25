// What an Image Control does to colour and tone, in the camera's order: the
// base's matrix on linear RGB, a correction by hue for four of the bases, the
// tone curve, the base's own curves, then saturation or the black-and-white
// mix, the hue rotation and the toning. And the way back, so that a photo
// taken with one recipe can be shown under another.
//
// Ported from GR Photo (MIT), which worked it out from firmware 1.20; see
// NOTICE.md. It is an approximation: nobody has compared it with the camera's
// own output photo by photo.

import { cinemaGreenKnots, cinemaYellowKnots, crossProcessKnots, highContrastKnots } from './curves';
import {
  apply, clamp, curveAt, curveInverse, fromYcc, identity, inverse, lumaOf, multiply, sample, toYcc,
  type Knots, type Mat3, type Vec,
} from './maths';
import { POINTS, toneCurve, WHITE } from './tone';

export interface Look {
  base: string;
  values: Readonly<Record<string, number>>;
}

/** How well a photo's own recipe can be taken out before another goes on. */
export type Fit = 'good' | 'rough' | 'unusable';

export type Transform = (rgb: Vec) => void;

const monochrome = new Set(['monotone', 'soft-monotone', 'hard-monotone', 'hi-contrast-bw']);

const value = (look: Look, name: string): number => look.values[name] ?? 0;
const step = (look: Look, name: string): number => clamp(value(look, name), -4, 4);

export function isMonochrome(look: Look): boolean {
  return monochrome.has(look.base) || (look.base === 'hdr-tone' && value(look, 'toningHdr') !== 0);
}

/** From white-balanced sensor RGB to the RGB the base matrices work on. */
const cameraMatrix: Mat3 = [1.6418, -0.8031, 0.1613, -0.1865, 1.4833, -0.2968, 0.0635, -0.5145, 1.451];
const cameraInverse = inverse(cameraMatrix);

const matrices = {
  standard: [1.0664, 0.0039, -0.0703, 0.0273, 1.0117, -0.0391, -0.0234, 0.0547, 0.9688],
  vivid: [1.1218, -0.007, -0.1149, -0.0022, 1.1348, -0.1326, -0.0481, -0.079, 1.1271],
  positive: [0.9688, 0.3047, -0.2734, -0.0195, 1.1758, -0.1562, -0.0703, 0.3945, 0.6758],
  negative: [1.0912, -0.2004, 0.1093, 0.1522, 0.722, 0.1257, 0.007, 0.2643, 0.7288],
  bleach: [0.5469, 0.3445, 0.1086, 0.1558, 0.7135, 0.1307, 0.1343, 0.3202, 0.5455],
  bleachCool: [0.4948, 0.3391, 0.1661, 0.1389, 0.7261, 0.135, 0.0962, 0.2999, 0.6039],
  bleachWarm: [0.5837, 0.3568, 0.0594, 0.1891, 0.6864, 0.1245, 0.2277, 0.3347, 0.4376],
  retro: [0.6182, 0.335, 0.0469, 0.1395, 0.8092, 0.0513, 0.0582, 0.3354, 0.6063],
  cinemaYellow: [0.7656, 0.2266, 0.0078, 0.0078, 0.9062, 0.0859, 0, 0.25, 0.75],
  cinemaGreen: [0.6758, 0.3008, 0.0234, 0.0234, 0.793, 0.1836, -0.0078, 0.2578, 0.75],
  hardMonotone: [0.7773, 0.9297, -0.707, 0.7773, 0.9297, -0.707, 0.7773, 0.9297, -0.707],
} satisfies Record<string, Mat3>;

/** The base's matrix times the camera's, cut to 1/256 as its registers are,
 *  with each row then made to sum to 1 so that greys stay grey. The camera
 *  leaves that out for the bases it turns black-and-white later on. */
function firstMatrix(base: Mat3, sumToOne = true): number[] {
  const m = multiply(base, cameraMatrix).map((x) => Math.trunc(Math.trunc(x * 8192 + 0.5) / 32) / 256);
  if (sumToOne) {
    m[0] = 1 - m[1]! - m[2]!;
    m[4] = 1 - m[3]! - m[5]!;
    m[8] = 1 - m[6]! - m[7]!;
  }
  return m;
}

/** The angles, as atan2(Cr, Cb), between the camera's 12 hue areas. */
const axes = [0, 30, 60, 90, 112.5, 145, 180, 210, 240, 270, 305, 325];

/** A gain on chroma and a turn in degrees on each axis, blended in between. */
class HueCorrection {
  private readonly from: number[] = [];
  private readonly to: number[] = [];
  private readonly forward: number[][] = [];
  private readonly back: number[][] = [];

  constructor(gainsAndTurns: readonly number[]) {
    const polar = (r: number, degrees: number): [number, number] => {
      const a = (degrees * Math.PI) / 180;
      return [r * Math.cos(a), r * Math.sin(a)];
    };
    const image = axes.map((axis, k) => {
      const angle = axis + gainsAndTurns[k * 2 + 1]!;
      this.from.push(axis);
      this.to.push(angle);
      return polar(gainsAndTurns[k * 2]!, angle);
    });
    for (let k = 0; k < 12; k++) {
      const next = (k + 1) % 12;
      const [ax, ay] = polar(1, axes[k]!);
      const [bx, by] = polar(1, axes[next]!);
      const [px, py] = image[k]!;
      const [qx, qy] = image[next]!;
      const det = ax * by - bx * ay;
      const m = [(px * by - qx * ay) / det, (qx * ax - px * bx) / det, (py * by - qy * ay) / det, (qy * ax - py * bx) / det];
      const d = m[0]! * m[3]! - m[1]! * m[2]!;
      this.forward.push(m);
      this.back.push([m[3]! / d, -m[1]! / d, -m[2]! / d, m[0]! / d]);
    }
  }

  apply(v: Vec): void {
    this.map(v, this.from, this.forward);
  }

  undo(v: Vec): void {
    this.map(v, this.to, this.back);
  }

  private map(v: Vec, starts: number[], maps: number[][]): void {
    toYcc(v);
    const cb = v[1]!, cr = v[2]!;
    if (cb !== 0 || cr !== 0) {
      const turn = (Math.atan2(cr, cb) * 180) / Math.PI - starts[0]!;
      const hue = ((turn % 360) + 360) % 360;
      let area = 11;
      while (area > 0 && starts[area]! - starts[0]! > hue) area--;
      const m = maps[area]!;
      v[1] = m[0]! * cb + m[1]! * cr;
      v[2] = m[2]! * cb + m[3]! * cr;
    }
    fromYcc(v);
  }
}

const corrections = {
  standard: new HueCorrection([
    0.9865, 0.38, 0.9713, -3.11, 0.9961, -5.54, 1.0175, 1.64, 1.0191, -0.77, 1.0949, -4.05,
    1.0179, -0.54, 0.9786, -3.5, 0.8953, -3.29, 0.8871, -3.71, 0.8999, -0.91, 0.9826, 0.51,
  ]),
  positive: new HueCorrection([
    0.9936, 0.26, 0.9599, -4.73, 0.801, -1.68, 0.9192, -0.07, 1.0363, -0.83, 1.1429, -7.07,
    1.0941, -10.15, 0.979, -4.14, 0.9808, 4.31, 0.9454, 10.27, 0.9574, 8.36, 1.0007, 2.39,
  ]),
  cinemaYellow: new HueCorrection([
    0.9907, 3.16, 0.9768, -3.35, 0.8557, -4.66, 0.9774, 1.03, 1.082, -0.39, 1.0635, -3.35,
    1.1123, -8.97, 0.9857, -13.73, 0.9188, -9.8, 0.805, -12.85, 0.763, 1.58, 0.7996, 3.92,
  ]),
  cinemaGreen: new HueCorrection([
    0.9474, 0.48, 0.9991, 0.08, 0.9568, -3.1, 0.8792, -6.14, 0.9417, -0.28, 0.9811, 3.11,
    1.0276, 10.83, 1.0557, 13.62, 1.1585, 10.71, 1.1214, 5.99, 1.115, -4.9, 1.0208, -4.47,
  ]),
};

// Toning, as Cb and Cr in 1/1024 of full scale.
type Pair = readonly [cb: number, cr: number];
const none: Pair = [0, 0];
const retroToning: readonly Pair[] = [[72, -24], [54, -18], [36, -12], [18, -6], none, [-20, 16], [-40, 32], [-60, 48], [-80, 64]];
const bleachToning: readonly Pair[] = [none, [12, -36], [40, -60], [-40, 0]];
const monoToning: readonly Pair[] = [none, [-24, 16], [-8, 28], [0, -24], [20, -8], [16, 4]];
const hdrSepia: Pair = [-36, 24];

const third = 1 / 3;
const hdrGrey: Mat3 = [0.3008, 0.5859, 0.1133, 0.3008, 0.5859, 0.1133, 0.3008, 0.5859, 0.1133];

/** What the camera's saturation matrices hold besides the scaling. */
const saturationSkew: Mat3 = [1.002, -0.0002, -0.0018, 0.0011, 0.9989, 0, 0.0029, -0.0029, 1];

/** Each step scales the distance from grey by 1.1. */
function saturation(steps: number): Mat3 {
  if (steps === 0) return identity;
  const s = 1.1 ** steps;
  const r = (1 - s) * lumaOf.r, g = (1 - s) * lumaOf.g, b = (1 - s) * lumaOf.b;
  return multiply([r + s, g, b, r, g + s, b, r, g, b + s], saturationSkew);
}

/** Encoded RGB to YCbCr with the Hue slider's turn of 2.46° a step, rounded
 *  where the camera rounds it. */
function yccMatrix(steps: number): number[] {
  const angle = (steps * 2.46 * Math.PI) / 180;
  const cos = Math.round(Math.cos(angle) * 256);
  const sin = Math.round(Math.sin(angle) * 256);
  // The camera's table holds 254 here where rounding gives 252.
  const cr = Math.abs(steps) === 4 ? 254 : cos;
  return multiply([256, 0, 0, 0, cos, -sin, 0, sin, cr], [77, 150, 29, -43, -85, 128, 128, -107, -21])
    .map((x) => Math.floor(x / 256 + 0.5) / 256);
}

function greyMix(look: Look): Mat3 {
  const w = value(look, 'filter') === 1
    ? [value(look, 'filterRed') / 100, value(look, 'filterGreen') / 100, value(look, 'filterBlue') / 100]
    : [third, third, third];
  return [...w, ...w, ...w];
}

/** The tone curve followed by a base's own curve, 0 to 1. */
const shaped = (tone: Int32Array, shape: Float64Array): Float64Array =>
  Float64Array.from(tone, (v) => curveAt(shape, v / 64) / WHITE);

/** Cinema's toning sets how far red and blue leave the green curve. */
function cinemaCurves(tone: Int32Array, knots: readonly Knots[], look: Look): Float64Array[] {
  const weight = clamp(value(look, 'toningCinema'), 0, 2) + 1;
  const [r, g, b] = knots.map((k) => sample(k, POINTS)) as [Float64Array, Float64Array, Float64Array];
  for (let i = 0; i < POINTS; i++) {
    r[i] = (weight * r[i]! + (3 - weight) * g[i]!) / 3;
    b[i] = (weight * b[i]! + (3 - weight) * g[i]!) / 3;
  }
  return [shaped(tone, r), shaped(tone, g), shaped(tone, b)];
}

/** A linear value of 1 on the tone curve's scale of points. */
const SCALE = 4095 / 16;

/** One look, worked out once. */
export class Stages {
  private readonly fromScene: number[];
  private readonly toScene: number[];
  private readonly toCamera: number[];
  private readonly fromCamera: number[];
  private readonly cb: number;
  private readonly cr: number;
  private grey: Float64Array | undefined;

  private constructor(
    first: number[],
    private readonly correction: HueCorrection | null,
    private readonly curves: readonly Float64Array[],
    mix: Mat3,
    /** Whether the toning replaces the colour, as black-and-white looks do,
     *  or is added to it. */
    readonly setsColour: boolean,
    hue: number,
    toning: Pair,
  ) {
    this.fromScene = multiply(first, cameraInverse);
    this.toScene = multiply(cameraMatrix, inverse(first));
    this.toCamera = multiply(yccMatrix(hue), mix);
    this.fromCamera = inverse(this.toCamera);
    this.cb = toning[0] / 1024;
    this.cr = toning[1] / 1024;
  }

  static of(look: Look): Stages {
    const hdr = look.base === 'hdr-tone';
    const s = (name: string): number => (hdr ? 0 : step(look, name));
    const tone = toneCurve(s('key'), s('contrast'), s('highlight'), s('shadow'));
    const curve = Float64Array.from(tone, (v) => v / WHITE);
    const plain = [curve, curve, curve];

    const colour = (m: Mat3, more: { correction?: HueCorrection; curves?: Float64Array[]; toning?: Pair } = {}): Stages =>
      new Stages(
        firstMatrix(m), more.correction ?? null, more.curves ?? plain, saturation(step(look, 'saturation')),
        false, step(look, 'hue'), more.toning ?? none,
      );
    const mono = monoToning[clamp(value(look, 'toningMono'), 0, 5)]!;
    const averaged = (curves: Float64Array[]): Stages =>
      new Stages(firstMatrix(identity, false), null, curves, greyMix(look), true, 0, mono);

    switch (look.base) {
      case 'vivid':
        return colour(matrices.vivid);
      case 'positive-film':
        return colour(matrices.positive, { correction: corrections.positive });
      case 'negative-film':
        return colour(matrices.negative);
      case 'bleach-bypass': {
        const t = clamp(value(look, 'toningBleach'), 0, 3);
        const m = t === 2 ? matrices.bleachCool : t === 3 ? matrices.bleachWarm : matrices.bleach;
        return colour(m, { toning: bleachToning[t]! });
      }
      case 'retro':
        return colour(matrices.retro, { toning: retroToning[step(look, 'toningRetro') + 4]! });
      case 'cinema-yellow':
        return colour(matrices.cinemaYellow, {
          correction: corrections.cinemaYellow, curves: cinemaCurves(tone, cinemaYellowKnots, look),
        });
      case 'cinema-green':
        return colour(matrices.cinemaGreen, {
          correction: corrections.cinemaGreen, curves: cinemaCurves(tone, cinemaGreenKnots, look),
        });
      case 'cross-processing': {
        const knots = crossProcessKnots[clamp(value(look, 'colorTone'), 0, 2)]!;
        return colour(matrices.standard, { curves: knots.map((k) => shaped(tone, sample(k, POINTS))) });
      }
      case 'hdr-tone': {
        const t = clamp(value(look, 'toningHdr'), 0, 2);
        if (t === 0) return colour(matrices.standard);
        return new Stages(firstMatrix(identity), null, plain, hdrGrey, true, 0, t === 2 ? hdrSepia : none);
      }
      case 'monotone':
      case 'soft-monotone':
        return averaged(plain);
      case 'hi-contrast-bw': {
        const c = shaped(tone, sample(highContrastKnots, POINTS));
        return averaged([c, c, c]);
      }
      case 'hard-monotone':
        return new Stages(firstMatrix(matrices.hardMonotone), null, plain, identity, true, 0, mono);
      default:
        return colour(matrices.standard, { correction: corrections.standard });
    }
  }

  private develop(v: Vec): void {
    apply(this.fromScene, v);
    this.correction?.apply(v);
    for (let c = 0; c < 3; c++) v[c] = curveAt(this.curves[c]!, v[c]! * SCALE);
    apply(this.toCamera, v);
  }

  /** Scene-linear RGB to what the camera would write, 0 to 1. */
  encode(v: Vec): void {
    this.develop(v);
    v[1] = this.setsColour ? this.cb : v[1]! + this.cb;
    v[2] = this.setsColour ? this.cr : v[2]! + this.cr;
    fromYcc(v);
    for (let c = 0; c < 3; c++) v[c] = clamp(v[c]!, 0, 1);
  }

  /** And back. What the look clipped stays clipped; a black-and-white photo
   *  gives the grey scene that would have looked like it. */
  decode(v: Vec): void {
    if (this.setsColour) {
      const luma = lumaOf.r * v[0]! + lumaOf.g * v[1]! + lumaOf.b * v[2]!;
      v.fill(curveInverse(this.greyResponse(), luma) / SCALE);
      return;
    }
    toYcc(v);
    v[1]! -= this.cb;
    v[2]! -= this.cr;
    apply(this.fromCamera, v);
    for (let c = 0; c < 3; c++) v[c] = curveInverse(this.curves[c]!, v[c]!) / SCALE;
    this.correction?.undo(v);
    apply(this.toScene, v);
  }

  /** The brightness this look gives greys. A filter whose shares do not add up
   *  to 100 makes the photo brighter or darker, and that comes out too. */
  private greyResponse(): Float64Array {
    if (!this.grey) {
      this.grey = new Float64Array(POINTS);
      const v = new Float64Array(3);
      let highest = -Infinity;
      for (let i = 0; i < POINTS; i++) {
        v.fill(i / SCALE);
        this.develop(v);
        highest = Math.max(highest, v[0]!);
        this.grey[i] = highest;
      }
    }
    return this.grey;
  }

  /** Whether the photo keeps enough greys to work back from. */
  get keepsGreys(): boolean {
    return this.greyResponse()[POINTS - 1]! - 0.25 > 1e-9;
  }

  /** Whether a curve reaches white well before the brightest highlights. */
  get clipsHighlights(): boolean {
    return this.curves.some((c) => curveInverse(c, c[POINTS - 1]!) < 0.9 * SCALE);
  }
}

export function fit(from: Look, to: Look): Fit {
  if (from.base === 'hdr-tone') return 'unusable';
  const stages = Stages.of(from);
  if (isMonochrome(from)) return isMonochrome(to) && stages.keepsGreys ? 'rough' : 'unusable';
  const lossy =
    from.base === 'bleach-bypass' || from.base === 'cross-processing' ||
    value(from, 'grain') !== 0 || value(from, 'shading') > 0 || value(from, 'saturation') <= -3;
  return lossy || stages.clipsHighlights ? 'rough' : 'good';
}
