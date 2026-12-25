// Everything the interface shows, in one place, and the ways to change it.

import { useSyncExternalStore } from 'react';
import { call, listen } from './api';
import { sameLook } from './recipes/look';
import type { AppEvent, ImportEvent, Look, Mark, Meta, Recipe, Schema, Settings, Shot, Source } from './types';

export type Tab = 'photos' | 'recipes' | 'log' | 'setup';

export interface Filter {
  mark: 'all' | 'open' | Mark;
  /** A look, as its key; see `lookKey`. */
  look: string | null;
  crop: number | null;
  only: 'raw' | 'new' | null;
}

export const noFilter: Filter = { mark: 'all', look: null, crop: null, only: null };

/** An opened camera, card or folder. */
export interface Desk {
  session: number;
  source: Source;
  shots: Shot[];
  /** Files in the camera's own memory that are not among the shots, or `null`
   *  where the camera could not be asked. */
  unseen: number | null;
  /** Folders that could not be read. */
  skipped: string[];
  metas: (Meta | undefined)[];
  /** Every shot's metadata has arrived. */
  read: boolean;
  filter: Filter;
  /** The shot under the frame. */
  cursor: number | null;
  /** Shots picked with shift or the command key, apart from the cursor. */
  picked: ReadonlySet<number>;
  viewing: boolean;
  /** A shot held beside the current one, to compare. */
  held: number | null;
}

export interface Notice {
  text: string;
  bad?: boolean;
  /** Something to do about it, as a button. */
  act?: { name: string; run: () => void };
}

interface State {
  ready: boolean;
  failed: string | null;
  version: string;
  platform: string;
  tab: Tab;
  schema: Schema;
  settings: Settings;
  recipes: Recipe[];
  sources: Source[];
  desk: Desk | null;
  opening: { id: string; percent: number } | null;
  importing: ImportEvent | null;
  removing: { done: number; of: number } | null;
  notice: Notice | null;
  /** Width of a photo in the contact sheet. */
  cell: number;
  /** What the recipe editor should open on, when another part of the app
   *  sends someone there. */
  start: Start | null;
}

export type Start =
  | { id: string }
  | {
      look: Look;
      name: string;
      from?: string;
      beside?: Recipe['beside'];
      /** The photo it came from: a shot of the open source, or a file. */
      shot?: number;
      photo?: { url: string; key: string };
    };

const savedCell = Number(localStorage.getItem('cell'));

let state: State = {
  ready: false,
  failed: null,
  version: '',
  platform: '',
  tab: 'photos',
  schema: { bases: [], params: {} },
  settings: { importTo: null, layout: 'year', kinds: ['jpeg', 'raw', 'movie'], reference: null, hasReference: false },
  recipes: [],
  sources: [],
  desk: null,
  opening: null,
  importing: null,
  removing: null,
  notice: null,
  cell: savedCell >= 120 && savedCell <= 420 ? savedCell : 212,
  start: null,
};

const watchers = new Set<() => void>();

export function set(change: Partial<State>): void {
  state = { ...state, ...change };
  watchers.forEach((w) => w());
}

export const get = (): State => state;

export function useStore<T>(pick: (s: State) => T): T {
  return useSyncExternalStore(
    (w) => {
      watchers.add(w);
      return () => watchers.delete(w);
    },
    () => pick(state),
  );
}

export function setDesk(change: Partial<Desk>): void {
  if (state.desk) set({ desk: { ...state.desk, ...change } });
}

let fading: ReturnType<typeof setTimeout> | undefined;

export function tell(notice: Notice): void {
  clearTimeout(fading);
  set({ notice });
  // Long enough to read, and to reach for its button.
  fading = setTimeout(() => set({ notice: null }), notice.act || notice.bad ? 9000 : 4500);
}

/** Runs something that can fail, and says so if it does. */
export async function attempt<T>(work: () => Promise<T>): Promise<T | undefined> {
  try {
    return await work();
  } catch (e) {
    tell({ text: e instanceof Error ? e.message : String(e), bad: true });
    return undefined;
  }
}

export async function start(): Promise<void> {
  listen(hear);
  try {
    const hello = await call<Pick<State, 'version' | 'platform' | 'schema' | 'settings' | 'recipes' | 'sources'>>('hello');
    set({ ...hello, ready: true });
  } catch (e) {
    set({ failed: e instanceof Error ? e.message : String(e) });
  }
}

function hear(event: AppEvent): void {
  const { desk } = state;
  switch (event.type) {
    case 'sources': {
      set({ sources: event.sources });
      const mine = desk && event.sources.find((s) => s.id === desk.source.id);
      // Windows only tells the battery once the camera has been opened.
      if (desk && mine) setDesk({ source: { ...mine, battery: mine.battery ?? desk.source.battery } });
      if (desk && !mine && desk.source.kind !== 'folder') {
        set({ desk: null });
        call('close').catch(() => {});
        tell({ text: `${desk.source.name} was disconnected. What you marked is kept.` });
      }
      break;
    }
    case 'listing':
      if (state.opening) set({ opening: { ...state.opening, percent: event.percent } });
      break;
    case 'metas':
      if (desk?.session === event.session) {
        const metas = desk.metas.slice();
        for (const [n, meta] of event.metas) metas[n] = meta;
        setDesk({ metas });
      }
      break;
    case 'read':
      if (desk?.session === event.session) setDesk({ read: true });
      break;
    case 'import': {
      if (event.shot && desk?.session === event.session) {
        const { n, files, imported } = event.shot;
        const shots = desk.shots.slice();
        // Its mark is left out: it may have been changed a moment ago.
        shots[n] = { ...shots[n]!, files, imported };
        setDesk({ shots });
      }
      if (event.state === 'running' || event.state === 'shot') {
        set({ importing: { ...event, name: event.name ?? state.importing?.name } as ImportEvent });
      } else {
        set({ importing: null });
        sayImported(event);
      }
      break;
    }
    case 'removing':
      set({ removing: { done: event.done, of: event.of } });
      break;
    case 'slots':
      break;
  }
}

function sayImported(e: ImportEvent): void {
  const { new: fresh = 0, already = 0, failed = [], left = 0 } = e;
  if (failed.length > 0) {
    const first = failed[0]!;
    const more = failed.length > 1 ? ` ${failed.length - 1} more also failed.` : '';
    const rest = left > 0 ? ` The other ${left} were not tried.` : '';
    tell({ text: `${first.name} was not imported. ${first.why}${more}${rest}`, bad: true });
    return;
  }
  const files = `${fresh} ${fresh === 1 ? 'file' : 'files'} imported and checked`;
  const rest = already > 0 ? `, ${already} already there` : '';
  tell({
    text: e.state === 'stopped' ? `Import stopped. ${files}${rest}.` : `${files}${rest}.`,
    act: { name: 'Open folder', run: () => void attempt(() => call('show', { folder: e.to })) },
  });
}

export async function openSource(id: string): Promise<void> {
  set({ opening: { id, percent: 0 } });
  const opened = await attempt(() => call<Pick<Desk, 'session' | 'source' | 'shots' | 'unseen' | 'skipped'>>('open', { id }));
  set({ opening: null });
  if (!opened) return;
  const { session, source, shots, unseen, skipped } = opened;
  const pending = shots.filter((s) => s.mark === 'remove');
  const waiting = source.removal !== 'never' && pending.length > 0;
  set({
    tab: 'photos',
    desk: {
      session,
      source,
      shots,
      unseen,
      skipped,
      metas: new Array<undefined>(shots.length).fill(undefined),
      read: false,
      filter: waiting ? { ...noFilter, mark: 'remove' } : noFilter,
      cursor: (waiting ? pending[0]?.n : shots.at(-1)?.n) ?? null,
      picked: new Set(),
      viewing: false,
      held: null,
    },
  });
  await attempt(() => call('read', { session }));
}

export async function closeSource(): Promise<void> {
  set({ desk: null });
  await attempt(() => call('close'));
}

export async function eject(): Promise<void> {
  const { desk } = state;
  if (!desk) return;
  await attempt(async () => {
    await call('eject', { session: desk.session });
    set({ desk: null });
    tell({ text: `${desk.source.name} can be taken out.` });
  });
}

/** Marks shots, at once on screen and then on disk. */
export function mark(numbers: number[], as: Mark | null): void {
  const { desk } = state;
  if (!desk || numbers.length === 0) return;
  const shots = desk.shots.slice();
  for (const n of numbers) shots[n] = { ...shots[n]!, mark: as };
  setDesk({ shots });
  void attempt(() => call('mark', { session: desk.session, shots: numbers, mark: as }));
}

/** Changes settings, at once on screen and then on disk. */
export async function saveSettings(change: Partial<Settings>): Promise<void> {
  const before = state.settings;
  set({ settings: { ...before, ...change } });
  const saved = await attempt(() => call<Settings>('settings', change));
  if (!saved) set({ settings: before });
}

export async function saveRecipe(recipe: Partial<Recipe> & Pick<Recipe, 'name' | 'look'>): Promise<Recipe | undefined> {
  const saved = await attempt(() => call<Recipe>('recipe.save', { recipe }));
  if (saved) {
    const known = state.recipes.some((r) => r.id === saved.id);
    set({ recipes: known ? state.recipes.map((r) => (r.id === saved.id ? saved : r)) : [...state.recipes, saved] });
  }
  return saved;
}

export async function removeRecipe(recipe: Recipe): Promise<void> {
  const done = await attempt(async () => {
    await call('recipe.remove', { id: recipe.id });
    return true;
  });
  if (!done) return;
  set({ recipes: state.recipes.filter((r) => r.id !== recipe.id) });
  tell({ text: `${recipe.name} was removed.`, act: { name: 'Undo', run: () => void saveRecipe(recipe) } });
}

/** The kept recipe with exactly this look, if there is one. */
export const recipeWith = (recipes: Recipe[], look: Look): Recipe | undefined => recipes.find((r) => sameLook(r.look, look));
