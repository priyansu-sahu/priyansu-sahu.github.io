// The tone curve the GR IV builds for its four tone sliders, following the
// camera's integer arithmetic step by step. Ported from GR Photo (MIT); see
// NOTICE.md.

import { toneKnots } from './curves';
import { clamp, sample } from './maths';

export const POINTS = 256;
export const WHITE = 0x4000;

/** Where every level table puts mid-grey: 118 of 255, times 64. */
const MID_GREY = 118 * 64;
/** The table value that becomes WHITE. */
const TABLE_WHITE = 0x3f02;

const tables = toneKnots.map((set) => set.map((k) => Int32Array.from(sample(k, POINTS), Math.round)));

/** How far Highlight or Shadow contrast has come in, of 2048, by distance from
 *  mid-grey in 1/32 of it. */
const ramp = Int32Array.from({ length: 97 }, (_, i) =>
  Math.round(2048 * (1 - (1 - Math.log2(1 + i / 32) / 2) ** 2)),
);

const div = (a: number, b: number): number => Math.trunc(a / b);

/** A blend of two neighbouring contrast sets, given in twelfths. */
function blend(twelfths: number): (level: number, point: number) => number {
  const first = twelfths > 0 ? 0 : 1;
  const weight = div((twelfths > 0 ? twelfths : twelfths + 12) * 512, 12);
  return (level, point) =>
    (weight * tables[first]![level - 1]![point]! + (512 - weight) * tables[first + 1]![level - 1]![point]! + 256) >> 9;
}

function crossFade(centre: number, side: number, distance: number): number {
  const weight = ramp[clamp(distance, 0, 96)]!;
  return (side * weight + 1024 + centre * (2048 - weight)) >> 11;
}

/** 256 points from 0 to WHITE; point i is the 12-bit linear input 16 · i. */
export function toneCurve(key: number, contrast: number, highlight: number, shadow: number): Int32Array {
  // A quarter of a stop per step of High/Low Key.
  const pivot = 2 * Math.round(512 * 2 ** (-(key + 4) / 4));
  const lower = pivot >= 1024 ? 3 : pivot >= 512 ? 2 : 1;
  const upper = lower + 1;

  // Above mid-grey, at it and below it. A positive Shadow step lightens the
  // shadows, which is less contrast there.
  const blends = [blend(2 * contrast + highlight), blend(2 * contrast), blend(2 * contrast - shadow)];
  const share = blends.map((at) => {
    const low = at(lower, pivot >> 4);
    const high = at(upper, pivot >> 4);
    if (low <= high) return 512;
    return high < MID_GREY ? div((MID_GREY - high) * 512, low - high) : 0;
  });
  const level = (k: number, point: number): number =>
    (share[k]! * blends[k]!(lower, point) + (512 - share[k]!) * blends[k]!(upper, point) + 256) >> 9;

  const curve = new Int32Array(POINTS);
  for (let i = 0; i < POINTS; i++) {
    const input = i * 16;
    const centre = level(1, i);
    let value = centre;
    if (input > pivot && highlight !== 0) {
      const side = level(0, i);
      value = input >= pivot * 4 ? side : crossFade(centre, side, div(i * 512, pivot) - 32);
    }
    if (input < pivot && shadow !== 0) {
      const side = level(2, i);
      value = input <= pivot >> 2 ? side : crossFade(centre, side, div(pivot * 32, input) - 32);
    }
    curve[i] = Math.min(div(value * WHITE, TABLE_WHITE), WHITE);
  }
  return curve;
}
