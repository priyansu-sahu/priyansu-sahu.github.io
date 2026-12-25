import type { Look } from './render';

export type { Look };

export type FileKind = 'jpeg' | 'raw' | 'movie';
export type Mark = 'keep' | 'remove';

export interface Source {
  id: string;
  kind: 'camera' | 'card' | 'folder';
  name: string;
  place: string;
  /** What happens to a file this source is asked to remove. */
  removal: 'forever' | 'trash' | 'never';
  battery: number | null;
  free: number | null;
  total: number | null;
  demo: boolean;
  /** Shots on it marked for removal, from last time or over the cable. */
  pending: number;
}

export interface Shot {
  n: number;
  folder: string;
  stem: string;
  internal: boolean;
  files: { kind: FileKind; size: number; imported: boolean }[];
  size: number;
  taken: string | null;
  mark: Mark | null;
  /** When any of its files was last copied to this computer. */
  imported: string | null;
  movie: boolean;
  gone?: true;
}

/** What a recipe asks for that a Custom slot cannot hold. */
export interface Beside {
  whiteBalance?: string;
  /** Toward amber above 0, toward blue below. */
  shiftAmber?: number;
  /** Toward green above 0, toward magenta below. */
  shiftGreen?: number;
  highlightCorrection?: string;
  shadowCorrection?: string;
  noiseReduction?: string;
  iso?: string;
  exposure?: string;
}

export interface Meta {
  model: string | null;
  firmware: string | null;
  taken: string | null;
  width: number;
  height: number;
  shutter: number | null;
  aperture: number | null;
  iso: number | null;
  ev: number | null;
  crop: number | null;
  focus: string | null;
  snap: string | null;
  shutterCount: number | null;
  recipe: { look: Look; beside: Beside; unsure: string[] } | null;
}

export interface Recipe {
  id: string;
  name: string;
  look: Look;
  beside: Beside;
  notes: string;
  from?: string;
  changed: string;
}

export interface ParamInfo {
  label: string;
  kind: 'steps' | 'percent' | 'choice';
  min: number;
  max: number;
  choices: string[] | null;
  dependsOn: string | null;
}

export interface BaseInfo {
  id: string;
  label: string;
  mono: boolean;
  params: string[];
  factory: Record<string, number>;
}

export interface Schema {
  bases: BaseInfo[];
  params: Record<string, ParamInfo>;
}

export type Layout = 'year' | 'day' | 'flat';

export interface Settings {
  importTo: string | null;
  layout: Layout;
  kinds: FileKind[];
  reference: Look | null;
  hasReference: boolean;
}

export interface Parsed {
  name: string | null;
  look: Look | null;
  beside: Beside;
  given: string[];
  problems: string[];
}

export interface ImportEvent {
  type: 'import';
  state: 'running' | 'shot' | 'done' | 'stopped';
  session: number;
  files: number;
  bytes: number;
  done: number;
  moved: number;
  name?: string;
  shot?: Shot;
  new?: number;
  already?: number;
  failed?: { name: string; why: string }[];
  /** Files not tried, after several had failed in a row. */
  left?: number;
  to?: string;
}

export type AppEvent =
  | { type: 'sources'; sources: Source[] }
  | { type: 'listing'; percent: number }
  | { type: 'metas'; session: number; metas: [number, Meta][] }
  | { type: 'read'; session: number }
  | ImportEvent
  | { type: 'removing'; session: number; done: number; of: number }
  | { type: 'slots'; [key: string]: unknown };
