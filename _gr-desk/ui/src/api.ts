// The way to the core: Tauri's in the app, a small local server in a browser.

import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen as tauriListen } from '@tauri-apps/api/event';
import { open, save } from '@tauri-apps/plugin-dialog';
import type { AppEvent } from './types';

export const inApp = '__TAURI_INTERNALS__' in window;

/** Asks the core for something. What it throws is written to be shown. */
export async function call<T = unknown>(name: string, args: object = {}): Promise<T> {
  if (inApp) {
    try {
      return await invoke<T>('call', { name, args });
    } catch (e) {
      throw new Error(typeof e === 'string' ? e : String(e));
    }
  }
  const reply = await fetch(`/call/${name}`, { method: 'POST', body: JSON.stringify(args) });
  const answer = (await reply.json()) as { ok: T } | { error: string };
  if ('error' in answer) throw new Error(answer.error);
  return answer.ok;
}

const listeners = new Set<(event: AppEvent) => void>();

/** Hears everything the core has to say, from now on. */
export function listen(hear: (event: AppEvent) => void): void {
  listeners.add(hear);
  if (listeners.size > 1) return;
  const tell = (event: AppEvent): void => listeners.forEach((l) => l(event));
  if (inApp) {
    void tauriListen<AppEvent>('core', (e) => tell(e.payload));
    return;
  }
  void (async () => {
    for (let from = ''; ; ) {
      try {
        const news = (await (await fetch(`/events${from}`)).json()) as { had: number; events: AppEvent[] };
        from = `?had=${news.had}`;
        news.events.forEach(tell);
      } catch {
        await new Promise((r) => setTimeout(r, 1000));
      }
    }
  })();
}

/** The address of a picture: `small/1/20`, `full/1/20`, `sample/0`. */
export const picture = (path: string): string => (inApp ? convertFileSrc(path, 'gr') : `/picture/${path}`);

export async function pickFolder(title: string, from?: string | null): Promise<string | null> {
  if (inApp) return open({ directory: true, title, ...(from ? { defaultPath: from } : {}) });
  return window.prompt(title, from ?? '');
}

export async function saveFile(name: string, bytes: Uint8Array): Promise<boolean> {
  if (inApp) {
    const path = await save({ defaultPath: name });
    if (!path) return false;
    await call('file.write', { path, bytes: base64(bytes) });
    return true;
  }
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([bytes as BlobPart]));
  link.download = name;
  link.click();
  return true;
}

export function base64(bytes: Uint8Array): string {
  let text = '';
  // In pieces, because a call takes only so many arguments.
  for (let i = 0; i < bytes.length; i += 0x8000) text += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(text);
}

export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Some webviews keep the clipboard from pages they do not call secure.
    const area = document.createElement('textarea');
    area.value = text;
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.append(area);
    area.select();
    document.execCommand('copy');
    area.remove();
  }
}
