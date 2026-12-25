// Questions about looks that need the camera's schema to answer.

import { signed } from '../format';
import type { BaseInfo, Look, ParamInfo, Schema } from '../types';

export const baseOf = (schema: Schema, look: Look): BaseInfo =>
  schema.bases.find((b) => b.id === look.base) ?? schema.bases[0]!;

/** Whether a parameter does anything in this look: grain size does not while
 *  grain is off. */
export const inUse = (schema: Schema, look: Look, param: string): boolean => {
  const needs = schema.params[param]?.dependsOn;
  return !needs || look.values[needs] === 1;
};

/** The same for two looks that make the same picture, whatever is stored for
 *  effects that are off. */
export function lookKey(look: Look): string {
  const v = look.values;
  const idle = (name: string): boolean =>
    (v['grain'] === 0 && (name === 'grainSize' || name === 'grainStrength')) ||
    (v['filter'] === 0 && name.startsWith('filter') && name !== 'filter');
  const values = Object.keys(v).sort().filter((name) => !idle(name)).map((name) => `${name}${v[name]}`);
  return `${look.base} ${values.join(' ')}`;
}

export const sameLook = (a: Look, b: Look): boolean => lookKey(a) === lookKey(b);

export function show(info: ParamInfo, value: number): string {
  if (info.kind === 'choice') return info.choices?.[value - info.min] ?? String(value);
  return info.kind === 'percent' ? `${signed(value)}%` : signed(value);
}

/** The parameters where a look differs from the camera's own, in words. */
export function differences(schema: Schema, look: Look): { label: string; value: string }[] {
  const base = baseOf(schema, look);
  return base.params
    .filter((p) => look.values[p] !== base.factory[p] && inUse(schema, look, p))
    .map((p) => ({ label: schema.params[p]!.label, value: show(schema.params[p]!, look.values[p] ?? 0) }));
}

/** The look on another base: what both have is kept, the rest is the new
 *  base's own. */
export function onBase(schema: Schema, look: Look, id: string): Look {
  const base = schema.bases.find((b) => b.id === id)!;
  const values: Record<string, number> = {};
  for (const p of base.params) values[p] = look.values[p] ?? base.factory[p]!;
  return { base: id, values };
}
