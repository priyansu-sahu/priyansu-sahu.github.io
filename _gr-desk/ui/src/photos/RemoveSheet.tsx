import { useEffect, useState } from 'react';
import { call, picture } from '../api';
import { count, number, size } from '../format';
import { Pick, Sheet } from '../parts';
import { attempt, noFilter, openSource, set, setDesk, tell, useStore, type Desk } from '../store';
import type { FileKind, Shot } from '../types';

export function RemoveSheet({ desk, onClose, onImport }: {
  desk: Desk;
  onClose: () => void;
  /** Asks for these to be imported first. */
  onImport: (shots: Shot[]) => void;
}) {
  const shots = desk.shots.filter((s) => !s.gone && s.mark === 'remove');
  return desk.source.removal === 'never' ? (
    <OnCamera shots={shots} desk={desk} onClose={onClose} onImport={onImport} />
  ) : (
    <Remove shots={shots} desk={desk} onClose={onClose} />
  );
}

/** The files of these shots that are on this computer now, and not only were
 *  imported once. `null` until they have been looked for. */
function useCopies(desk: Desk, shots: Shot[]): Map<number, FileKind[]> | null {
  const [found, setFound] = useState<Map<number, FileKind[]> | null>(null);
  useEffect(() => {
    let current = true;
    const numbers = shots.map((s) => s.n);
    void attempt(() => call<[number, FileKind[]][]>('copies', { session: desk.session, shots: numbers })).then((r) => {
      if (current && r) setFound(new Map(r));
    });
    return () => {
      current = false;
    };
  }, []);
  return found;
}

/** The camera refuses, so this says how to finish. */
function OnCamera({ shots, desk, onClose, onImport }: {
  shots: Shot[];
  desk: Desk;
  onClose: () => void;
  onImport: (shots: Shot[]) => void;
}) {
  const demoCard = useStore((s) => s.sources.find((o) => o.demo && o.kind === 'card'));
  const card = shots.filter((s) => !s.internal);
  const internal = shots.filter((s) => s.internal);
  return (
    <Sheet
      wide={internal.length > 0}
      title="The GR IV does not let a computer remove its files"
      intro={
        internal.length === 0
          ? 'Your marks are kept. Put the card in a reader and GR Desk will offer to remove them there.'
          : 'Your marks are kept. How to finish depends on where the photos are.'
      }
      onClose={onClose}
      foot={
        <>
          {desk.source.demo && demoCard && (
            <button
              type="button"
              className="button"
              onClick={() => {
                onClose();
                void openSource(demoCard.id);
              }}
            >
              Open the demo card
            </button>
          )}
          <button type="button" className="button main" onClick={onClose}>Done</button>
        </>
      }
    >
      {internal.length > 0 && card.length > 0 && (
        <section>
          <h3>On the card: {count(card.length, 'shot')}</h3>
          <p className="quiet">Put the microSD card in a reader. GR Desk recognises these photos and offers to remove them.</p>
        </section>
      )}
      {internal.length > 0 && <InMemory shots={internal} desk={desk} onImport={onImport} />}
    </Sheet>
  );
}

/** Photos in the camera's own memory never come near a reader. One by one is
 *  slow, so this gets everything else out of there and has it cleared. */
function InMemory({ shots, desk, onImport }: { shots: Shot[]; desk: Desk; onImport: (shots: Shot[]) => void }) {
  const others = desk.shots.filter((s) => !s.gone && s.internal && s.mark !== 'remove');
  const copies = useCopies(desk, others);
  const missing = copies && others.filter((s) => s.files.some((f) => !copies.get(s.n)?.includes(f.kind)));
  const partly = missing?.some((s) => copies!.get(s.n)?.length);
  return (
    <section>
      <h3>In the camera’s own memory: {count(shots.length, 'shot')}</h3>
      <p className="quiet">Only the camera can remove these. Clearing its memory in one go is quickest.</p>
      <ol className="steps">
        <li>
          {others.length === 0 && 'Nothing else is in there, so nothing else will be lost.'}
          {others.length > 0 && !missing && `Looking for copies of the other ${count(others.length, 'shot')} in there.`}
          {missing?.length === 0 && others.length > 0 && (
            <span className="lock">
              {others.length === 1 ? 'The other shot in there is' : `The other ${others.length} shots in there are`} on this
              computer. This was checked just now.
            </span>
          )}
          {!!missing?.length && (
            <>
              Import what else is in there: {count(missing.length, 'shot is', 'shots are')} not {partly && 'completely '}on
              this computer.{' '}
              <button type="button" className="button" onClick={() => onImport(missing)}>Import {missing.length === 1 ? 'it' : 'them'}…</button>
            </>
          )}
        </li>
        {desk.unseen !== 0 && (
          <li className="warn">
            {desk.unseen === null
              ? 'Look through that memory on the camera. It did not say whether everything in there is shown here.'
              : `Look through that memory on the camera. It holds ${count(desk.unseen, 'file')} that GR Desk cannot show or copy.`}
          </li>
        )}
        <li>
          On the camera press MENU and go to E1. Choose Format, then Internal Memory. This removes everything in it,
          protected photos too.
        </li>
      </ol>
      <p className="quiet">
        Or remove just these: in playback press − to see many at once, press Fn/Delete, pick them and choose Execute.
      </p>
      <ul className="thumbs">
        {shots.map((s) => (
          <li key={s.n}>
            <img src={picture(`small/${desk.session}/${s.n}`)} alt="" />
            {number(s)}
          </li>
        ))}
      </ul>
    </section>
  );
}

interface Removed {
  files: number;
  freed: number;
  failed: { n: number; name: string; why: string }[];
  shots: (Shot & { gone?: true })[];
  free: number | null;
}

function Remove({ shots, desk, onClose }: { shots: Shot[]; desk: Desk; onClose: () => void }) {
  const { source } = desk;
  const pairs = shots.filter((s) => s.files.length > 1);
  const [only, setOnly] = useState<'all' | 'raw'>('all');
  const [busy, setBusy] = useState(false);
  const removing = useStore((s) => s.removing);
  const importing = useStore((s) => s.importing !== null);
  const bin = useStore((s) => (s.platform === 'windows' ? 'Recycle Bin' : 'Trash'));
  const kinds: FileKind[] = only === 'raw' ? ['raw'] : ['jpeg', 'raw', 'movie'];
  const chosen = only === 'raw' ? pairs : shots;
  const bytes = chosen.flatMap((s) => s.files).filter((f) => kinds.includes(f.kind)).reduce((sum, f) => sum + f.size, 0);
  const copies = useCopies(desk, shots);
  const forever = source.removal === 'forever';
  const what = only === 'raw' ? count(chosen.length, 'RAW file') : count(chosen.length, 'shot');

  const go = async (): Promise<void> => {
    setBusy(true);
    set({ removing: null });
    const done = await attempt(() => call<Removed>('remove', { session: desk.session, shots: chosen.map((s) => s.n), kinds }));
    setBusy(false);
    set({ removing: null });
    if (!done) return;
    const failed = new Set(done.failed.map((f) => f.n));
    const next = desk.shots.slice();
    for (const s of done.shots) {
      next[s.n] = s.gone ? { ...next[s.n]!, gone: true, mark: null } : { ...s, mark: failed.has(s.n) ? 'remove' : null };
    }
    // Shots that keep their JPEG are dealt with; their marks have done their work.
    const kept = done.shots.filter((s) => !s.gone && !failed.has(s.n)).map((s) => s.n);
    if (kept.length > 0) void attempt(() => call('mark', { session: desk.session, shots: kept, mark: null }));
    const cursor = desk.cursor !== null && next[desk.cursor]?.gone
      ? (next.find((s) => !s.gone && s.n > desk.cursor!) ?? next.findLast((s) => !s.gone))?.n ?? null
      : desk.cursor;
    setDesk({ shots: next, picked: new Set(), cursor, filter: desk.filter.mark === 'remove' ? noFilter : desk.filter });
    onClose();
    if (done.failed.length > 0) {
      const first = done.failed[0]!;
      const more = done.failed.length > 1 ? ` ${count(done.failed.length - 1, 'more')} also stayed.` : '';
      tell({ text: `${first.name} was not removed. ${first.why}${more}`, bad: true });
    } else {
      const space = done.free !== null && forever && !source.demo ? ` ${size(done.free)} free.` : '';
      tell({ text: `${count(done.files, 'file')} removed, ${size(done.freed)} back.${space}` });
    }
  };

  return (
    <Sheet
      title={`Remove ${what} from ${source.kind === 'card' ? 'the card' : source.name}?`}
      intro={forever ? 'This cannot be undone.' : `They go to the ${bin}, where you can still get them back.`}
      onClose={() => busy || onClose()}
      foot={
        <>
          {busy && removing && (
            <progress value={removing.done} max={removing.of} aria-label="Removing" />
          )}
          <button type="button" className="button plain" disabled={busy} onClick={onClose}>Cancel</button>
          <button type="button" className="button danger" disabled={busy || importing || !copies || chosen.length === 0} onClick={() => void go()}>
            {busy ? 'Removing' : `Remove ${what}, ${size(bytes)}`}
          </button>
        </>
      }
    >
      <ul className="thumbs">
        {shots.slice(0, 18).map((s) => (
          <li key={s.n}><img src={picture(`small/${desk.session}/${s.n}`)} alt={number(s)} /></li>
        ))}
        {shots.length > 18 && <li className="more">+{shots.length - 18}</li>}
      </ul>
      {pairs.length > 0 && (
        <div className="lines">
          <span className="name">Remove</span>
          <Pick
            label="Remove"
            value={only}
            options={[['all', 'The whole shot'], ['raw', 'RAW only, keep the JPEG']]}
            onPick={setOnly}
          />
        </div>
      )}
      {importing && <p className="warn">An import is still running. They can be removed when it is done.</p>}
      {forever && copies && <Unsaved shots={chosen} kinds={kinds} copies={copies} />}
    </Sheet>
  );
}

/** Says what would be gone for good. A shot whose JPEG alone was imported
 *  still has a raw file that is nowhere else. */
function Unsaved({ shots, kinds, copies }: { shots: Shot[]; kinds: FileKind[]; copies: Map<number, FileKind[]> }) {
  const lacks = (s: Shot, kind?: FileKind): boolean =>
    s.files.some((f) => kinds.includes(f.kind) && (!kind || f.kind === kind) && !copies.get(s.n)?.includes(f.kind));
  const missing = shots.filter((s) => lacks(s));
  if (missing.length === 0) return null;
  // Everything but raw files is there: then it is only about those.
  const onlyRaw = !missing.some((s) => lacks(s, 'jpeg') || lacks(s, 'movie') || s.files.length === 1);
  const all = onlyRaw ? shots.filter((s) => s.files.some((f) => f.kind === 'raw')).length : shots.length;
  const n = missing.length;
  const text =
    n < all
      ? `${n} of the ${all} ${onlyRaw ? 'RAW files' : 'shots'} ${n === 1 ? 'is' : 'are'} not on this computer.`
      : all === 1
        ? `${onlyRaw ? 'Its RAW file' : 'It'} is not on this computer.`
        : `None of the ${onlyRaw ? 'RAW files' : 'shots'} is on this computer.`;
  return <p className="warn">{text}</p>;
}
