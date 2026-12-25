import { useState } from 'react';
import { call, picture } from '../api';
import { count, number, size } from '../format';
import { Pick, Sheet } from '../parts';
import { attempt, noFilter, openSource, set, setDesk, tell, useStore, type Desk } from '../store';
import type { FileKind, Shot } from '../types';

export function RemoveSheet({ desk, onClose }: { desk: Desk; onClose: () => void }) {
  const shots = desk.shots.filter((s) => !s.gone && s.mark === 'remove');
  return desk.source.removal === 'never' ? (
    <OnCamera shots={shots} desk={desk} onClose={onClose} />
  ) : (
    <Remove shots={shots} desk={desk} onClose={onClose} />
  );
}

/** The camera refuses, so this says how to finish. */
function OnCamera({ shots, desk, onClose }: { shots: Shot[]; desk: Desk; onClose: () => void }) {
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
      {internal.length > 0 && (
        <section>
          <h3>In the camera’s own memory: {count(internal.length, 'shot')}</h3>
          <p className="quiet">These can only be removed on the camera. Play them back and press the Fn/Delete button.</p>
          <ul className="thumbs">
            {internal.map((s) => (
              <li key={s.n}>
                <img src={picture(`small/${desk.session}/${s.n}`)} alt="" />
                {number(s)}
              </li>
            ))}
          </ul>
        </section>
      )}
    </Sheet>
  );
}

interface Removed {
  files: number;
  freed: number;
  failed: { name: string; why: string }[];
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
  const kinds: FileKind[] = only === 'raw' ? ['raw'] : ['jpeg', 'raw', 'movie'];
  const chosen = only === 'raw' ? pairs : shots;
  const files = chosen.flatMap((s) => s.files.filter((f) => kinds.includes(f.kind)));
  const bytes = files.reduce((sum, f) => sum + f.size, 0);
  const forever = source.removal === 'forever';
  const what = only === 'raw' ? count(chosen.length, 'RAW file') : count(chosen.length, 'shot');

  const go = async (): Promise<void> => {
    setBusy(true);
    set({ removing: null });
    const done = await attempt(() => call<Removed>('remove', { session: desk.session, shots: chosen.map((s) => s.n), kinds }));
    setBusy(false);
    set({ removing: null });
    if (!done) return;
    const next = desk.shots.slice();
    for (const s of done.shots) next[s.n] = s.gone ? { ...next[s.n]!, gone: true, mark: null } : { ...s, mark: null };
    // Shots that keep their JPEG are dealt with; their marks have done their work.
    const kept = done.shots.filter((s) => !s.gone && !done.failed.some((f) => f.name.startsWith(s.stem)));
    if (kept.length > 0) void call('mark', { session: desk.session, shots: kept.map((s) => s.n), mark: null });
    for (const f of done.failed) {
      const n = next.findIndex((s) => f.name.startsWith(s.stem) && !s.gone);
      if (n >= 0) next[n] = { ...next[n]!, mark: 'remove' };
    }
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
      intro={forever ? 'This cannot be undone.' : 'They go to the trash, where you can still get them back.'}
      onClose={() => busy || onClose()}
      foot={
        <>
          {busy && removing && (
            <progress value={removing.done} max={removing.of} aria-label="Removing" />
          )}
          <button type="button" className="button plain" disabled={busy} onClick={onClose}>Cancel</button>
          <button type="button" className="button danger" disabled={busy || importing || chosen.length === 0} onClick={() => void go()}>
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
      {forever && <Unsaved files={files} shots={chosen} />}
    </Sheet>
  );
}

/** Says what would be gone for good. A shot whose JPEG alone was imported
 *  still has a raw file that is nowhere else. */
function Unsaved({ files, shots }: { files: Shot['files']; shots: Shot[] }) {
  const missing = files.filter((f) => !f.imported);
  if (missing.length === 0) return null;
  const onlyRaw = missing.every((f) => f.kind === 'raw') && shots.some((s) => s.files.some((f) => f.imported));
  const number = onlyRaw ? missing.length : shots.filter((s) => s.files.some((f) => missing.includes(f))).length;
  const all = onlyRaw ? files.filter((f) => f.kind === 'raw').length : shots.length;
  const what = onlyRaw ? 'RAW files' : 'shots';
  return (
    <p className="warn">
      {number === all
        ? all === 1
          ? `${onlyRaw ? 'Its RAW file' : 'It'} has not been imported to this computer.`
          : `None of the ${what} has been imported to this computer.`
        : `${number} of the ${all} ${what} ${number === 1 ? 'has' : 'have'} not been imported to this computer.`}
    </p>
  );
}
