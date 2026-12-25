// The arithmetic behind a recipe preview: 3×3 matrices held row by row,
// BT.601 YCbCr as JPEG uses it, and curves. Ported from GR Photo (MIT); see
// NOTICE.md.

export type Mat3 = readonly number[];
export type Vec = Float64Array;

export const identity: Mat3 = [1, 0, 0, 0, 1, 0, 0, 0, 1];

/** `a · b`: b applies first. */
export function multiply(a: Mat3, b: Mat3): number[] {
  const out = new Array<number>(9);
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 3; c++) {
      out[r * 3 + c] = a[r * 3]! * b[c]! + a[r * 3 + 1]! * b[3 + c]! + a[r * 3 + 2]! * b[6 + c]!;
    }
  }
  return out;
}

export function inverse(m: Mat3): number[] {
  const [a, b, c, d, e, f, g, h, i] = m as unknown as [number, number, number, number, number, number, number, number, number];
  const c0 = e * i - f * h;
  const c1 = f * g - d * i;
  const c2 = d * h - e * g;
  const det = a * c0 + b * c1 + c * c2;
  return [
    c0 / det, (c * h - b * i) / det, (b * f - c * e) / det,
    c1 / det, (a * i - c * g) / det, (c * d - a * f) / det,
    c2 / det, (b * g - a * h) / det, (a * e - b * d) / det,
  ];
}

export function apply(m: Mat3, v: Vec): void {
  const a = v[0]!, b = v[1]!, c = v[2]!;
  v[0] = m[0]! * a + m[1]! * b + m[2]! * c;
  v[1] = m[3]! * a + m[4]! * b + m[5]! * c;
  v[2] = m[6]! * a + m[7]! * b + m[8]! * c;
}

export const clamp = (x: number, low: number, high: number): number => (x < low ? low : x > high ? high : x);

export const lumaOf = { r: 0.299, g: 0.587, b: 0.114 } as const;

/** R, G, B of 0 to 1 to Y of 0 to 1 and Cb, Cr of ±0.5. */
export function toYcc(v: Vec): void {
  const r = v[0]!, g = v[1]!, b = v[2]!;
  const y = lumaOf.r * r + lumaOf.g * g + lumaOf.b * b;
  v[0] = y;
  v[1] = (b - y) / 1.772;
  v[2] = (r - y) / 1.402;
}

export function fromYcc(v: Vec): void {
  const y = v[0]!;
  const r = y + 1.402 * v[2]!;
  const b = y + 1.772 * v[1]!;
  v[0] = r;
  v[1] = (y - lumaOf.r * r - lumaOf.b * b) / lumaOf.g;
  v[2] = b;
}

/** A curve given by a few points: x rises from 0 to the last index. */
export type Knots = readonly [x: readonly number[], y: readonly number[]];

/** The monotone cubic through `knots`, at 0, 1, … count − 1. */
export function sample([x, y]: Knots, count: number): Float64Array {
  const last = x.length - 1;
  const width: number[] = [];
  const slope: number[] = [];
  for (let i = 0; i < last; i++) {
    width.push(x[i + 1]! - x[i]!);
    slope.push((y[i + 1]! - y[i]!) / width[i]!);
  }
  const tangent = new Float64Array(x.length);
  tangent[0] = slope[0]!;
  tangent[last] = slope[last - 1]!;
  for (let i = 1; i < last; i++) {
    if (slope[i - 1]! * slope[i]! <= 0) continue;
    const before = 2 * width[i]! + width[i - 1]!;
    const after = width[i]! + 2 * width[i - 1]!;
    tangent[i] = (before + after) / (before / slope[i - 1]! + after / slope[i]!);
  }
  const out = new Float64Array(count);
  let s = 0;
  for (let i = 0; i < count; i++) {
    while (s < last - 1 && i >= x[s + 1]!) s++;
    const w = width[s]!;
    const t = (i - x[s]!) / w;
    const t2 = t * t;
    const t3 = t2 * t;
    out[i] =
      (2 * t3 - 3 * t2 + 1) * y[s]! +
      (t3 - 2 * t2 + t) * w * tangent[s]! +
      (-2 * t3 + 3 * t2) * y[s + 1]! +
      (t3 - t2) * w * tangent[s + 1]!;
  }
  return out;
}

/** The curve's value at a fractional index; its end values beyond its ends. */
export function curveAt(curve: Float64Array, position: number): number {
  const last = curve.length - 1;
  if (position <= 0) return curve[0]!;
  if (position >= last) return curve[last]!;
  const i = Math.floor(position);
  const low = curve[i]!;
  return low + (curve[i + 1]! - low) * (position - i);
}

/** The lowest index at which a rising curve reaches `value`. What a curve
 *  clipped stays at the point where it clipped. */
export function curveInverse(curve: Float64Array, value: number): number {
  const last = curve.length - 1;
  if (value <= curve[0]!) return 0;
  const reached = value > curve[last]! ? curve[last]! : value;
  let low = 0;
  let high = last;
  while (high - low > 1) {
    const mid = (low + high) >> 1;
    if (curve[mid]! >= reached) high = mid;
    else low = mid;
  }
  return low + (reached - curve[low]!) / (curve[high]! - curve[low]!);
}
