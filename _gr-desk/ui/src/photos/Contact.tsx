import { memo, useEffect, useLayoutEffect, useMemo, useRef, useState, type MouseEvent } from 'react';
import { picture } from '../api';
import { count, day, number } from '../format';
import { Icon, useKeys } from '../parts';
import { get, mark, noFilter, setDesk, useStore, type Desk } from '../store';
import type { Mark, Shot } from '../types';
import { layOut, neighbour, onward, shown, takenAt } from './filter';

/** What a key does to a photo, here and in the viewer. */
export const markFor: Record<string, Mark | null> = { p: 'keep', x: 'remove', u: null, Delete: 'remove', Backspace: 'remove' };

/** All photos at once, on black. Only the rows in view exist. */
export function Contact({ desk, shots }: { desk: Desk; shots: Shot[] }) {
  const cell = useStore((s) => s.cell);
  const box = useRef<HTMLDivElement>(null);
  const [view, setView] = useState({ top: 0, height: 800, width: 0 });
  const { cursor, picked, session } = desk;

  useLayoutEffect(() => {
    const el = box.current!;
    const measure = (): void => setView({ top: el.scrollTop, height: el.clientHeight, width: el.clientWidth - 36 });
    const size = new ResizeObserver(measure);
    size.observe(el);
    let frame = 0;
    const scroll = (): void => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(measure);
    };
    el.addEventListener('scroll', scroll, { passive: true });
    measure();
    return () => {
      size.disconnect();
      cancelAnimationFrame(frame);
      el.removeEventListener('scroll', scroll);
    };
  }, []);

  const laid = useMemo(() => layOut(shots, view.width, cell, (s) => takenAt(desk, s), day), [shots, view.width, cell, desk.read]);

  // The frame stays in view as it moves, and is there on opening.
  useEffect(() => {
    const row = laid.rows.find((r) => r.shots?.some((s) => s.n === cursor));
    const el = box.current;
    if (!row || !el || view.width === 0) return;
    const top = row.y + 14;
    const first = laid.rows.find((r) => r.shots) === row;
    if (top - 12 < el.scrollTop) el.scrollTop = first ? 0 : top - 12;
    else if (top + row.height > el.scrollTop + el.clientHeight) el.scrollTop = top + row.height - el.clientHeight;
  }, [cursor, laid]);

  // Marks go to everything picked, or to the shot under the frame, and never
  // to one that is not on the sheet.
  const targets = (): number[] => {
    const wanted = picked.size > 0 ? picked : new Set([cursor]);
    return shots.filter((s) => wanted.has(s.n)).map((s) => s.n);
  };

  useKeys((e) => {
    const arrows: Record<string, [number, number]> = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    const move = arrows[e.key];
    if (move) {
      e.preventDefault();
      const next = neighbour(laid.rows, cursor, ...move);
      if (next === null) return;
      if (e.shiftKey) setDesk({ cursor: next, picked: between(shots, cursor, next, picked) });
      else setDesk({ cursor: next, picked: new Set() });
    } else if ((e.metaKey || e.ctrlKey) && e.key === 'a') {
      e.preventDefault();
      setDesk({ picked: new Set(shots.map((s) => s.n)) });
    } else if (e.metaKey || e.ctrlKey || e.altKey) {
      return;
    } else if (e.key === 'Escape') {
      setDesk({ picked: new Set() });
    } else if ((e.key === 'Enter' || e.key === ' ') && !(e.target instanceof HTMLButtonElement && !e.target.dataset['n'])) {
      e.preventDefault();
      if (cursor !== null) setDesk({ viewing: true });
    } else if (e.key in markFor) {
      e.preventDefault();
      const numbers = targets();
      const as = markFor[e.key]!;
      mark(numbers, as);
      // With the sheet filtered by mark, they may just have left it.
      const { mark: only } = desk.filter;
      const left = only !== 'all' && (only === 'open' ? as !== null : as !== only);
      if (left) setDesk({ cursor: onward(shots, numbers, cursor), picked: new Set() });
      // Deciding about one photo goes on to the next.
      else if (numbers.length === 1 && as !== null) setDesk({ cursor: neighbour(laid.rows, cursor, 1, 0) });
    }
  });

  const near = laid.rows.filter((r) => r.y + r.height > view.top - 500 && r.y < view.top + view.height + 500);
  return (
    <div className="contact" ref={box} role="listbox" aria-label="Photos" aria-multiselectable tabIndex={-1}>
      {shots.length === 0 && <Nothing desk={desk} />}
      <div style={{ height: laid.height, position: 'relative' }}>
        {near.map((row) =>
          row.day ? (
            <h2 key={`day ${row.y}`} style={{ top: row.y }}>
              {row.day.title} <span className="faint">{count(row.day.count, 'shot')}</span>
            </h2>
          ) : (
            <div key={row.y} className="shots" style={{ top: row.y, gridTemplateColumns: `repeat(${laid.columns}, ${laid.size}px)` }}>
              {row.shots!.map((s) => (
                <Cell key={s.n} shot={s} session={session} here={s.n === cursor} picked={picked.has(s.n)} />
              ))}
            </div>
          ),
        )}
      </div>
    </div>
  );
}

/** Picks shots with the mouse. It looks up how things are at that moment and is
 *  given nothing by the sheet: a cell is only drawn again when it looks
 *  different, and would go on using what it was given before that. */
function click(e: MouseEvent, n: number): void {
  const { desk } = get();
  if (!desk) return;
  const { cursor, picked } = desk;
  if (e.shiftKey) setDesk({ cursor: n, picked: between(shown(desk), cursor, n, picked) });
  else if (e.metaKey || e.ctrlKey) {
    const next = new Set(picked.size > 0 || cursor === null ? picked : [cursor]);
    if (next.has(n)) next.delete(n);
    else next.add(n);
    setDesk({ cursor: n, picked: next });
  } else setDesk({ cursor: n, picked: new Set() });
}

const Cell = memo(
  function Cell({ shot, session, here, picked }: { shot: Shot; session: number; here: boolean; picked: boolean }) {
    const [broken, setBroken] = useState(false);
    const raw = shot.files.some((f) => f.kind === 'raw');
    const jpeg = shot.files.some((f) => f.kind === 'jpeg');
    return (
      <button
        type="button"
        role="option"
        aria-selected={here || picked}
        data-n={shot.n}
        data-mark={shot.mark ?? undefined}
        className={`cell${here ? ' here' : ''}${picked ? ' picked' : ''}`}
        tabIndex={here ? 0 : -1}
        onClick={(e) => click(e, shot.n)}
        onDoubleClick={() => setDesk({ cursor: shot.n, picked: new Set(), viewing: true })}
      >
        <span className="pic">
          {broken ? (
            <span className="faint">{shot.movie ? 'Movie' : 'No preview'}</span>
          ) : (
            <img src={picture(`small/${session}/${shot.n}`)} alt="" decoding="async" draggable={false} onError={() => setBroken(true)} />
          )}
          {here && <span className={`corners ${shot.mark ?? ''}`} />}
        </span>
        <span className="cap">
          <span className="dot">{shot.mark === 'remove' && <Icon name="close" size={8} />}</span>
          <span>{number(shot)}</span>
          <span className="spacer" />
          {shot.imported && <span className="faint" title={importedAs(shot)}><Icon name="copied" size={11} /></span>}
          <span className="faint">{shot.movie ? 'MOV' : raw && jpeg ? 'JPG+RAW' : raw ? 'RAW' : 'JPG'}</span>
        </span>
      </button>
    );
  },
  (a, b) => a.shot === b.shot && a.session === b.session && a.here === b.here && a.picked === b.picked,
);

/** "Imported", or which part of the shot was. */
const importedAs = (s: Shot): string =>
  s.files.every((f) => f.imported) ? 'Imported' : `${s.files.find((f) => f.imported)?.kind === 'raw' ? 'RAW' : 'JPG'} imported`;

/** Everything from one shot to another, added to what is picked already. */
function between(shots: Shot[], from: number | null, to: number, picked: ReadonlySet<number>): Set<number> {
  const a = shots.findIndex((s) => s.n === from);
  const b = shots.findIndex((s) => s.n === to);
  const next = new Set(picked);
  for (let i = Math.min(a < 0 ? b : a, b); i <= Math.max(a, b); i++) next.add(shots[i]!.n);
  return next;
}

function Nothing({ desk }: { desk: Desk }) {
  const left = desk.shots.some((s) => !s.gone);
  return (
    <div className="nothing">
      <p>{left ? 'No photo here fits the filters' : desk.source.kind === 'folder' ? 'There are no photos in this folder' : 'There are no photos on it'}</p>
      {left && <button type="button" className="button" onClick={() => setDesk({ filter: noFilter, picked: new Set() })}>Show all</button>}
    </div>
  );
}
