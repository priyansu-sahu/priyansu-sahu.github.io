// The preview against results worked out from the camera's own tables. What
// these numbers are and where they come from is in reference.json.

import { describe, expect, it } from 'vitest';
import reference from './reference.json';
import { applyEffects, effectsOf, Plane, undoEffects, type Effects, type Picture } from '../src/render/effects';
import { Preview, fit, type Look, type Pixels } from '../src/render';
import { Stages } from '../src/render/look';
import { toneCurve, WHITE } from '../src/render/tone';

const looks = reference.cases as unknown as { name: string; from: Look; to: Look; colours: number[][] }[];

describe('against the camera’s tables', () => {
  it('draws the tone curve within half an 8-bit code', () => {
    for (const { steps, curve } of reference.tones) {
      const ours = toneCurve(...(steps as [number, number, number, number]));
      reference.tonePoints.forEach((point, i) => {
        const off = Math.abs(ours[point]! - curve[i]!) * (255 / WHITE);
        expect(off, `${steps} at ${point}`).toBeLessThan(0.5);
      });
    }
  });

  it.each(looks.map((c) => [c.name, c] as const))('%s: every colour within 2.5 codes', (_, c) => {
    const from = Stages.of(c.from);
    const to = Stages.of(c.to);
    reference.colours.forEach((colour, i) => {
      const v = Float64Array.from(colour, (x) => x / 255);
      from.decode(v);
      to.encode(v);
      for (let k = 0; k < 3; k++) {
        expect(Math.abs(v[k]! * 255 - c.colours[i]![k]!), `${colour}`).toBeLessThanOrEqual(2.5);
      }
    });
  });

  const picture = (at: (x: number, y: number) => number, w = 32, h = 24): Picture => {
    const y = new Plane(w, h);
    for (let i = 0; i < w * h; i++) y.values[i] = at(i % w, Math.floor(i / w));
    const flat = () => new Plane(w, h, new Float32Array(w * h).fill(128));
    return { y, cb: flat(), cr: flat() };
  };
  const testLuma = (x: number, y: number): number =>
    Math.min(255, Math.max(0,
      128 + 70 * Math.sin(0.35 * x + 0.2 * y) + 35 * Math.sin(0.07 * x * y) + (12 * (((7 * x + 13 * y) % 11) - 5)) / 5 + 2.5 * y));
  const plain: Effects = { shading: 0, clarity: 0, hdr: 0, grain: null };
  const worst = (p: Picture, want: number[]): number => Math.max(...want.map((v, i) => Math.abs(p.y.values[i]! - v)));

  it.each([
    ['Shading −4', { shading: -4 }, 8, 'shadingDark', 0.01],
    ['Shading +3', { shading: 3 }, 8, 'shadingBright', 0.01],
    ['Clarity +4 on the frame', { clarity: 4 }, 1, 'clarityFrame', 0.1],
    ['Clarity +4 at a quarter', { clarity: 4 }, 4, 'clarityQuarter', 0.1],
    ['Clarity −3 at an eighth', { clarity: -3 }, 8, 'clarityEighth', 0.1],
    ['Clarity +2 at a 64th', { clarity: 2 }, 64, 'clarityCoarse', 0.1],
    ['HDR Tone High at a quarter', { hdr: 3 }, 4, 'hdrQuarterHigh', 0.5],
    ['HDR Tone High at an eighth', { hdr: 3 }, 8, 'hdrEighthHigh', 0.5],
    ['HDR Tone Low at half', { hdr: 1 }, 2, 'hdrHalfLow', 0.5],
    ['HDR Tone Medium on the frame', { hdr: 2 }, 1, 'hdrFrameMedium', 0.5],
  ] as const)('%s', (_, effect, scale, name, tolerance) => {
    const p = picture(testLuma);
    applyEffects(p, { ...plain, ...effect }, scale);
    expect(worst(p, reference.effects[name])).toBeLessThan(tolerance);
  });

  it('gives grain the strength the camera’s has at this size', () => {
    for (const [scale, want] of [[4, reference.effects.grainDeviationAtQuarter], [8, reference.effects.grainDeviationAtEighth]] as const) {
      for (const grey of [false, true]) {
        want.forEach((deviation, size) => {
          const p = picture(() => 128, 256, 256);
          applyEffects(p, { ...plain, grain: { strength: 2, size, grey } }, scale);
          const ours = Math.sqrt(p.y.values.reduce((s, v) => s + (v - 128) ** 2, 0) / p.y.values.length);
          expect(ours / (deviation * (grey ? 2 : 1))).toBeCloseTo(1, 1);
        });
      }
    }
  });

  it('takes Shading and Clarity out again', () => {
    const gentle = (x: number, y: number): number => 128 + 30 * Math.sin(0.35 * x + 0.2 * y);
    const p = picture(gentle);
    const e = { ...plain, shading: -2, clarity: 3 };
    applyEffects(p, e, 4);
    undoEffects(p, e, 4);
    expect(worst(p, Array.from(picture(gentle).y.values))).toBeLessThan(0.6);
  });
});

describe('a photo under a recipe', () => {
  const photo = (w = 48, h = 32): Pixels => {
    const data = new Uint8ClampedArray(w * h * 4);
    for (let i = 0; i < w * h; i++) data.set([(i * 5) % 200 + 20, (i * 3) % 190 + 30, (i * 7) % 180 + 30, 255], i * 4);
    return { data, width: w, height: h };
  };

  it('does not change under the recipe it was taken with', () => {
    const own: Look = { base: 'positive-film', values: { saturation: 1, key: -1, contrast: 2, highlight: -1, shadow: -2 } };
    const p = photo();
    const out = new Preview(p, own).render(own);
    const off = p.data.reduce((m, v, i) => Math.max(m, Math.abs(v - out.data[i]!)), 0);
    expect(off).toBeLessThanOrEqual(3);
  });

  it('is black and white under a monochrome recipe, and toned if asked', () => {
    const grey = new Preview(photo(), null).render({ base: 'monotone', values: {} });
    const spread = (d: Uint8ClampedArray, i: number): number => Math.max(d[i]!, d[i + 1]!, d[i + 2]!) - Math.min(d[i]!, d[i + 1]!, d[i + 2]!);
    for (let i = 0; i < grey.data.length; i += 4) expect(spread(grey.data, i)).toBeLessThanOrEqual(1);
    const sepia = new Preview(photo(), null).render({ base: 'monotone', values: { toningMono: 1 } });
    expect(sepia.data[0]! - sepia.data[2]!).toBeGreaterThan(8);
  });

  it('is left as it is when its colour is already gone', () => {
    const mono: Look = { base: 'monotone', values: {} };
    const p = photo();
    expect(fit(mono, { base: 'vivid', values: {} })).toBe('unusable');
    expect(new Preview(p, mono).render({ base: 'vivid', values: {} }).data).toEqual(p.data);
    expect(fit(mono, { base: 'hi-contrast-bw', values: {} })).toBe('rough');
    expect(fit({ base: 'standard', values: {} }, mono)).toBe('good');
  });

  it('cannot be worked back from HDR Tone, which mixes neighbouring pixels', () => {
    expect(fit({ base: 'hdr-tone', values: { hdrLevel: 2 } }, { base: 'standard', values: {} })).toBe('unusable');
  });

  it('is warmer or cooler by the same amount with each step of Retro’s toning', () => {
    const grey = (toning: number): number[] => {
      const v = new Float64Array([0.5, 0.5, 0.5]);
      Stages.of({ base: 'standard', values: {} }).decode(v);
      Stages.of({ base: 'retro', values: { toningRetro: toning } }).encode(v);
      return [...v];
    };
    const warmth = [-4, -3, -2, -1, 0, 1, 2, 3, 4].map((t) => grey(t)[0]! - grey(t)[2]!);
    const steps = warmth.slice(1).map((w, i) => w - warmth[i]!);
    for (const side of [steps.slice(0, 4), steps.slice(4)]) {
      for (const s of side) expect(s).toBeCloseTo(side[0]!, 5);
    }
    expect(warmth[4]).toBeCloseTo(0, 2);
  });

  it('is softer under Soft Monotone, as the camera makes it', () => {
    expect(effectsOf({ base: 'soft-monotone', values: {} }).clarity).toBe(-3);
  });
});
