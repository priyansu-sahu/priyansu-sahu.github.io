// Renders previews off the window's thread. Holds the photos it was given, so
// that moving a slider sends only the recipe.

import { fit, Preview, standard, type Fit, type Look, type Pixels, type Steps } from '.';

export type Ask =
  | { kind: 'photo'; photo: string; pixels: Pixels; from: Look | null }
  | { kind: 'forget'; photo: string }
  | { kind: 'render'; id: number; photo: string; look: Look; steps: Steps };

export interface Answer {
  id: number;
  pixels: Pixels;
  fit: Fit;
}

const photos = new Map<string, { preview: Preview; from: Look }>();

self.onmessage = ({ data: ask }: MessageEvent<Ask>) => {
  if (ask.kind === 'photo') {
    photos.set(ask.photo, { preview: new Preview(ask.pixels, ask.from), from: ask.from ?? standard });
  } else if (ask.kind === 'forget') {
    photos.delete(ask.photo);
  } else {
    const photo = photos.get(ask.photo);
    if (!photo) return;
    const answer: Answer = { id: ask.id, pixels: photo.preview.render(ask.look, ask.steps), fit: fit(photo.from, ask.look) };
    self.postMessage(answer, { transfer: [answer.pixels.data.buffer] });
  }
};
