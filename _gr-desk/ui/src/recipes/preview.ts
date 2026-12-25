// Photos shown under recipes, for the editor and the list.

import { useEffect, useRef, useState } from 'react';
import type { Fit, Look, Pixels, Steps } from '../render';
import type { Answer, Ask } from '../render/worker';

/** A photo to show recipes on, and the recipe it was taken with if known. */
export interface Subject {
  /** Names the photo at this size; the same key is never loaded twice. */
  key: string;
  url: string;
  look: Look | null;
}

const worker = new Worker(new URL('../render/worker.ts', import.meta.url), { type: 'module' });
const waiting = new Map<number, (a: Answer) => void>();
const loaded = new Map<string, Promise<Pixels>>();
let last = 0;

worker.onmessage = ({ data }: MessageEvent<Answer>) => {
  waiting.get(data.id)?.(data);
  waiting.delete(data.id);
};
const ask = (a: Ask): void => worker.postMessage(a);

/** Decodes a photo and hands it to the worker, once for each size. */
function load(subject: Subject, long: number): { name: string; pixels: Promise<Pixels> } {
  const name = `${subject.key}@${long}`;
  let pixels = loaded.get(name);
  if (!pixels) {
    pixels = (async () => {
      const image = new Image();
      image.crossOrigin = 'anonymous';
      image.src = subject.url;
      await image.decode();
      const scale = Math.min(1, long / Math.max(image.naturalWidth, image.naturalHeight));
      const width = Math.max(1, Math.round(image.naturalWidth * scale));
      const height = Math.max(1, Math.round(image.naturalHeight * scale));
      const canvas = document.createElement('canvas');
      canvas.width = width;
      canvas.height = height;
      const pen = canvas.getContext('2d', { willReadFrequently: true })!;
      pen.imageSmoothingQuality = 'high';
      pen.drawImage(image, 0, 0, width, height);
      const p: Pixels = { data: pen.getImageData(0, 0, width, height).data, width, height };
      ask({ kind: 'photo', photo: name, pixels: p, from: subject.look });
      return p;
    })();
    pixels.catch(() => loaded.delete(name));
    loaded.set(name, pixels);
    // The editor's photos are large; a handful is plenty to keep.
    if (loaded.size > 14) {
      const oldest = loaded.keys().next().value!;
      loaded.delete(oldest);
      ask({ kind: 'forget', photo: oldest });
    }
  }
  return { name, pixels };
}

export async function render(subject: Subject, look: Look, long: number, steps: Steps = 49): Promise<Answer> {
  const { name, pixels } = load(subject, long);
  await pixels;
  const id = ++last;
  return new Promise((done) => {
    waiting.set(id, done);
    ask({ kind: 'render', id, photo: name, look, steps });
  });
}

export function paint(canvas: HTMLCanvasElement, { data, width, height }: Pixels): void {
  if (canvas.width !== width) canvas.width = width;
  if (canvas.height !== height) canvas.height = height;
  canvas.getContext('2d')!.putImageData(new ImageData(data as Uint8ClampedArray<ArrayBuffer>, width, height), 0, 0);
}

/** Keeps a canvas showing `subject` under `look`: a quick rough picture while
 *  a slider moves, the full one when it rests. */
export function usePreview(subject: Subject, look: Look): {
  canvas: React.RefObject<HTMLCanvasElement | null>;
  shape: { width: number; height: number } | null;
  fit: Fit;
  failed: boolean;
} {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [shape, setShape] = useState<{ width: number; height: number } | null>(null);
  const [fits, setFits] = useState<Fit>('good');
  const [failed, setFailed] = useState(false);
  const wanted = useRef({ subject, look, changed: 0 });
  const busy = useRef(false);

  useEffect(() => {
    wanted.current = { subject, look, changed: wanted.current.changed + 1 };
    if (busy.current) return;
    busy.current = true;
    void (async () => {
      let done = -1;
      try {
        while (done !== wanted.current.changed) {
          const now = wanted.current;
          setFailed(false);
          const show = (a: Answer): void => {
            if (!canvas.current || wanted.current.subject !== now.subject) return;
            paint(canvas.current, a.pixels);
            setFits(a.fit);
          };
          const quick = await render(now.subject, now.look, 774, 33);
          setShape({ width: quick.pixels.width, height: quick.pixels.height });
          show(quick);
          if (wanted.current.changed === now.changed) {
            const full = await render(now.subject, now.look, 1548);
            if (wanted.current.changed === now.changed) show(full);
          }
          done = now.changed;
        }
      } catch {
        setFailed(true);
      } finally {
        busy.current = false;
      }
    })();
  }, [subject, look]);

  return { canvas, shape, fit: fits, failed };
}
