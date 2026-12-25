import { useCallback, useEffect, useMemo, useRef, useState, type PointerEvent } from 'react';
import { call, picture } from '../api';
import { aperture, ev, focusOf, number, shutter } from '../format';
import { baseOf } from '../recipes/look';
import { Icon, useKeys } from '../parts';
import { attempt, mark, recipeWith, setDesk, useStore, type Desk } from '../store';
import type { Mark, Shot } from '../types';
import { markFor } from './Contact';

/** Where the photo is looked at closely: a point of it, 0 to 1 each way. */
interface Zoom {
  x: number;
  y: number;
}

/** One photo on the whole LCD, or two side by side. */
export function Viewer({ desk, shots }: { desk: Desk; shots: Shot[] }) {
  const { cursor, held, session } = desk;
  const [zoom, setZoom] = useState<Zoom | null>(null);
  const [plain, setPlain] = useState(false);
  // The sheet's order when the viewer opened, so that marking a shot under a
  // filter does not pull it from under the frame.
  const [order] = useState(() => shots.map((s) => s.n));
  const list = useMemo(() => order.filter((n) => !desk.shots[n]?.gone), [order, desk.shots]);
  const at = list.indexOf(cursor ?? -1);
  const shot = cursor === null ? undefined : desk.shots[cursor];

  const go = (step: number): void => {
    const next = list[at + step];
    // Someone who goes on to another photo means that one, and no longer those
    // picked before.
    if (next !== undefined) setDesk({ cursor: next, picked: new Set() });
  };
  const close = (): void => {
    // A photo marked here may have left the sheet. The frame does not stay on
    // what cannot be seen.
    const seen = new Set(shots.map((s) => s.n));
    const here = list.slice(at).find((n) => seen.has(n)) ?? list.slice(0, at).findLast((n) => seen.has(n)) ?? null;
    setDesk({ cursor: here, viewing: false, held: null });
  };
  const decide = (as: Mark | null): void => {
    if (cursor === null) return;
    mark([cursor], as);
    if (as !== null) go(1);
  };

  useKeys((e) => {
    if (e.metaKey || e.ctrlKey || e.altKey) return;
    if (e.key === 'ArrowRight' || e.key === 'ArrowDown') go(1);
    else if (e.key === 'ArrowLeft' || e.key === 'ArrowUp') go(-1);
    else if (e.key === 'Escape') close();
    else if (e.key === 'Enter' || e.key === ' ') {
      // Someone who tabbed to a button means the button.
      if (e.target instanceof HTMLButtonElement && e.target.matches(':focus-visible')) return;
      close();
    }
    else if (e.key === 'z') setZoom(zoom ? null : { x: 0.5, y: 0.5 });
    else if (e.key === 'c') setDesk({ held: held === null ? cursor : null });
    else if (e.key === 'i') setPlain(!plain);
    else if (e.key in markFor) decide(markFor[e.key]!);
    else return;
    e.preventDefault();
  });

  // The next photo is on its way before it is asked for.
  useEffect(() => {
    for (const step of [1, -1, 2]) {
      const n = list[at + step];
      if (n !== undefined && !desk.shots[n]?.movie) new Image().src = picture(`full/${session}/${n}`);
    }
  }, [cursor]);

  if (!shot) return null;
  const heldShot = held === null || held === cursor ? undefined : desk.shots[held];
  return (
    <div className="viewer">
      <div className="stage">
        {heldShot && <Photo shot={heldShot} desk={desk} zoom={zoom} setZoom={setZoom} plain={plain} note="Held" />}
        <Photo shot={shot} desk={desk} zoom={zoom} setZoom={setZoom} plain={plain} />
      </div>
      <div className="viewer-bar">
        <button type="button" className="button plain" onClick={close}><Icon name="left" /> All photos</button>
        <span className="faint">{at + 1} of {list.length}</span>
        <span className="spacer" />
        <button type="button" className="button plain" aria-pressed={held !== null} onClick={() => setDesk({ held: held === null ? cursor : null })}>
          {held === null ? 'Hold to compare' : 'Let go'} <kbd>C</kbd>
        </button>
        <button type="button" className="button plain" aria-pressed={!!zoom} onClick={() => setZoom(zoom ? null : { x: 0.5, y: 0.5 })}>
          {zoom ? 'Whole photo' : 'Look closer'} <kbd>Z</kbd>
        </button>
        <span className="spacer" />
        <button type="button" className="button" disabled={shot.mark === null} onClick={() => decide(null)}>Unmark <kbd>U</kbd></button>
        <button type="button" className="button" onClick={() => decide('remove')}><span className="warn">Remove</span> <kbd>X</kbd></button>
        <button type="button" className="button" onClick={() => decide('keep')}><span className="lock">Keep</span> <kbd>P</kbd></button>
      </div>
    </div>
  );
}

function Photo({ shot, desk, zoom, setZoom, plain, note }: {
  shot: Shot;
  desk: Desk;
  zoom: Zoom | null;
  setZoom: (z: Zoom | null) => void;
  plain: boolean;
  note?: string;
}) {
  const schema = useStore((s) => s.schema);
  const recipes = useStore((s) => s.recipes);
  const box = useRef<HTMLDivElement>(null);
  const [room, setRoom] = useState({ w: 0, h: 0 });
  const [natural, setNatural] = useState({ w: 3, h: 2 });
  const [sharp, setSharp] = useState(false);
  const [broken, setBroken] = useState(false);
  const meta = desk.metas[shot.n];
  const own = meta?.recipe && recipeWith(recipes, meta.recipe.look);

  useEffect(() => {
    setSharp(false);
    setBroken(false);
  }, [shot.n]);
  useEffect(() => {
    const size = new ResizeObserver(([e]) => setRoom({ w: e!.contentRect.width, h: e!.contentRect.height }));
    size.observe(box.current!);
    return () => size.disconnect();
  }, []);

  const learn = useCallback((e: { currentTarget: HTMLImageElement }) => {
    setNatural({ w: e.currentTarget.naturalWidth, h: e.currentTarget.naturalHeight });
  }, []);

  // Fitted into the room, or one photo pixel to one screen pixel. A photo
  // smaller than that is at least doubled, or closer would not be closer.
  const fitted = Math.min(room.w / natural.w, room.h / natural.h);
  const close = Math.max(1 / window.devicePixelRatio, fitted * 2);
  const scale = zoom ? close : fitted;
  const w = natural.w * scale;
  const h = natural.h * scale;
  const place = (length: number, space: number, at: number): number =>
    length <= space ? (space - length) / 2 : Math.min(0, Math.max(space - length, space / 2 - at * length));
  const left = place(w, room.w, zoom?.x ?? 0.5);
  const top = place(h, room.h, zoom?.y ?? 0.5);

  const from = useRef<{ x: number; y: number; zoom: Zoom | null; moved: boolean } | null>(null);
  const down = (e: PointerEvent): void => {
    if (e.button !== 0 || shot.movie) return;
    e.currentTarget.setPointerCapture(e.pointerId);
    from.current = { x: e.clientX, y: e.clientY, zoom, moved: false };
  };
  const move = (e: PointerEvent): void => {
    const f = from.current;
    if (!f) return;
    const dx = e.clientX - f.x;
    const dy = e.clientY - f.y;
    if (Math.abs(dx) + Math.abs(dy) > 4) f.moved = true;
    if (!f.zoom || !f.moved) return;
    const limit = (v: number, half: number): number => Math.min(1 - half, Math.max(half, v));
    setZoom({
      x: limit(f.zoom.x - dx / w, Math.min(0.5, room.w / 2 / w)),
      y: limit(f.zoom.y - dy / h, Math.min(0.5, room.h / 2 / h)),
    });
  };
  const up = (e: PointerEvent): void => {
    const f = from.current;
    from.current = null;
    if (!f || f.moved) return;
    if (zoom) {
      setZoom(null);
      return;
    }
    const r = box.current!.getBoundingClientRect();
    const inside = (v: number): number => Math.min(1, Math.max(0, v));
    setZoom({ x: inside((e.clientX - r.left - left) / w), y: inside((e.clientY - r.top - top) / h) });
  };

  const src = (kind: string): string => picture(`${kind}/${desk.session}/${shot.n}`);
  const style = { width: w, height: h, left, top };
  return (
    <figure className="photo">
      <div ref={box} className={`room${zoom ? ' close' : ''}`} onPointerDown={down} onPointerMove={move} onPointerUp={up}>
        {shot.movie && (
          <div className="play">
            {desk.source.kind === 'camera' ? (
              <p>Import this movie to play it</p>
            ) : (
              <button type="button" className="button" onClick={() => void attempt(() => call('play', { session: desk.session, shot: shot.n }))}>
                Play in your movie player
              </button>
            )}
          </div>
        )}
        {broken ? (
          !shot.movie && <p className="nothing">This photo could not be read</p>
        ) : (
          <>
            {!sharp && (
              <img
                key={`s${shot.n}`}
                src={src('small')}
                alt=""
                style={style}
                onLoad={learn}
                onError={() => shot.movie && setBroken(true)}
                draggable={false}
              />
            )}
            {!shot.movie && (
              <img
                key={`f${shot.n}`}
                src={src('full')}
                alt={`Photo ${number(shot)}`}
                style={{ ...style, opacity: sharp ? 1 : 0 }}
                draggable={false}
                onLoad={(e) => {
                  learn(e);
                  setSharp(true);
                }}
                onError={() => setBroken(true)}
              />
            )}
          </>
        )}
        {shot.mark && !zoom && <span className={`corners ${shot.mark}`} style={{ inset: 'auto', left: left - 7, top: top - 7, width: w + 14, height: h + 14 }} />}
      </div>
      {!plain && (
        <figcaption>
          <span>{note && <b>{note} </b>}{number(shot)}</span>
          {meta?.shutter && (
            <>
              <span>{shutter(meta.shutter)}</span>
              <span>{aperture(meta.aperture)}</span>
              <span>ISO {meta.iso}</span>
              <span>{ev(meta.ev)}</span>
              {meta.crop && <span>{meta.crop}mm</span>}
              {focusOf(meta) && <span className="wide">{focusOf(meta)}</span>}
            </>
          )}
          <span className="spacer" />
          {meta?.recipe && <span>{own?.name ?? baseOf(schema, meta.recipe.look).label}</span>}
        </figcaption>
      )}
    </figure>
  );
}
