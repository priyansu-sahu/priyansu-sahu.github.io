import { useState } from 'react';
import { call, pickFolder } from '../api';
import { count, size } from '../format';
import { Pick, Sheet } from '../parts';
import { attempt, saveSettings, useStore, type Desk } from '../store';
import type { FileKind, Layout, Shot } from '../types';

type Which = 'given' | 'keep' | 'new' | 'picked' | 'shown';

const layouts: readonly (readonly [Layout, string])[] = [['year', 'Year and day'], ['day', 'Day'], ['flat', 'None']];
const kindNames: readonly (readonly [FileKind, string])[] = [['jpeg', 'JPEG'], ['raw', 'RAW'], ['movie', 'Movies']];

export function ImportSheet({ desk, shots, given, onClose }: {
  desk: Desk;
  shots: Shot[];
  /** Shots to be imported whole, so that the camera can be cleared. */
  given?: Shot[];
  onClose: () => void;
}) {
  const settings = useStore((s) => s.settings);
  const kinds: FileKind[] = given ? ['jpeg', 'raw', 'movie'] : settings.kinds;
  const live = desk.shots.filter((s) => !s.gone);
  const sets: Record<Which, Shot[]> = {
    given: given ?? [],
    keep: live.filter((s) => s.mark === 'keep'),
    new: live.filter((s) => s.mark !== 'remove' && s.files.some((f) => !f.imported && settings.kinds.includes(f.kind))),
    picked: shots.filter((s) => desk.picked.has(s.n)),
    shown: shots,
  };
  const names: Record<Which, string> = {
    given: 'In the camera’s memory',
    keep: 'Marked keep',
    new: 'Not imported yet',
    picked: 'Selected',
    shown: 'All shown',
  };
  const [which, setWhich] = useState<Which>(given ? 'given' : sets.picked.length ? 'picked' : sets.keep.length ? 'keep' : 'new');
  const chosen = sets[which];
  const files = chosen.flatMap((s) => s.files).filter((f) => kinds.includes(f.kind));
  const bytes = files.reduce((sum, f) => sum + f.size, 0);
  const has = (kind: FileKind): boolean => live.some((s) => s.files.some((f) => f.kind === kind));

  const choose = async (): Promise<string | null> => {
    const to = await pickFolder('Import photos to', settings.importTo);
    if (to) await saveSettings({ importTo: to });
    return to;
  };
  const go = async (): Promise<void> => {
    const to = settings.importTo ?? (await choose());
    if (!to) return;
    const started = await attempt(() =>
      call('import.start', {
        session: desk.session,
        shots: chosen.map((s) => s.n),
        order: { to, layout: settings.layout, kinds },
      }).then(() => true),
    );
    if (started) onClose();
  };

  return (
    <Sheet
      title="Import to this computer"
      intro="Every copy is read back and compared before it counts. Files you already have are skipped."
      onClose={onClose}
      foot={
        <>
          <button type="button" className="button plain" onClick={onClose}>Cancel</button>
          <button type="button" className="button main" disabled={files.length === 0} onClick={() => void go()}>
            Import {count(files.length, 'file')}, {size(bytes)}
          </button>
        </>
      }
    >
      <div className="lines">
        <span className="name">Photos</span>
        <Pick
          label="Photos"
          value={which}
          options={(given ? (['given'] as const) : (['picked', 'keep', 'new', 'shown'] as const))
            .filter((w) => w !== 'picked' || sets.picked.length > 0)
            .map((w) => [w, `${names[w]} ${sets[w].length}`] as const)}
          onPick={setWhich}
        />
        <span className="name">Files</span>
        <span className="checks">
          {given && 'All of them, so that nothing is lost'}
          {!given && kindNames.filter(([k]) => has(k)).map(([kind, name]) => (
            <label key={kind} className="check">
              <input
                type="checkbox"
                checked={settings.kinds.includes(kind)}
                onChange={(e) =>
                  void saveSettings({
                    kinds: e.target.checked ? [...settings.kinds, kind] : settings.kinds.filter((k) => k !== kind),
                  })
                }
              />
              {name}
            </label>
          ))}
        </span>
        <span className="name">To</span>
        <span className="path">
          <span className={settings.importTo ? '' : 'faint'} title={settings.importTo ?? undefined}>
            <bdi>{settings.importTo ?? 'No folder chosen yet'}</bdi>
          </span>
          <button type="button" className="button" onClick={() => void choose()}>Choose…</button>
        </span>
        <span className="name">Folders by</span>
        <Pick label="Folders by" value={settings.layout} options={layouts} onPick={(layout) => void saveSettings({ layout })} />
      </div>
    </Sheet>
  );
}
