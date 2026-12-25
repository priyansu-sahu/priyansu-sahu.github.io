// Recipes from outside: a dropped photo, a file someone sent, a text.

import { base64, call } from '../api';
import { count } from '../format';
import { attempt, saveRecipe, set, tell } from '../store';
import type { Meta, Parsed, Recipe } from '../types';

type Read = { recipes: Recipe[] } | { photo: Meta } | { text: Parsed };

export async function readFile(file: File): Promise<void> {
  // The recipe is in the first part of a photo, and a recipe file is small.
  const head = new Uint8Array(await file.slice(0, 1 << 20).arrayBuffer());
  const read = await attempt(() => call<Read>('file.read', { bytes: base64(head) }));
  if (!read) return;
  if ('recipes' in read) {
    let first: Recipe | undefined;
    for (const r of read.recipes) {
      const saved = await saveRecipe(r);
      first ??= saved;
    }
    if (first) {
      set({ tab: 'recipes', start: { id: first.id } });
      tell({ text: `${count(read.recipes.length, 'recipe')} added.` });
    }
  } else if ('photo' in read) {
    const found = read.photo.recipe;
    if (!found) {
      tell({ text: `${file.name} has no recipe in it. Only photos straight from a GR III, IIIx or IV do.`, bad: true });
      return;
    }
    set({
      tab: 'recipes',
      start: {
        look: found.look,
        beside: found.beside,
        name: '',
        from: file.name,
        ...(file.type === 'image/jpeg' ? { photo: { url: URL.createObjectURL(file), key: `${file.name} ${file.size}` } } : {}),
      },
    });
  } else if (read.text.look) {
    set({ tab: 'recipes', start: { look: read.text.look, beside: read.text.beside, name: read.text.name ?? '', from: file.name } });
  } else {
    tell({ text: `No recipe was found in ${file.name}.`, bad: true });
  }
}
