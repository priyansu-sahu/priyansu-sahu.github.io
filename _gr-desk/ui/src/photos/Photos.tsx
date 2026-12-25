import { useMemo, useState } from 'react';
import { count, size } from '../format';
import { Battery, Icon, Pick, Select } from '../parts';
import { closeSource, eject, noFilter, set, setDesk, useStore, type Desk, type Filter } from '../store';
import { baseOf, lookKey as keyOf } from '../recipes/look';
import { call } from '../api';
import type { Shot } from '../types';
import { Connect } from './Connect';
import { Contact } from './Contact';
import { ImportSheet } from './ImportSheet';
import { Inspector } from './Inspector';
import { looksIn, shown } from './filter';
import { RemoveSheet } from './RemoveSheet';
import { Viewer } from './Viewer';

export function Photos() {
  const desk = useStore((s) => s.desk);
  return desk ? <Open desk={desk} /> : <Connect />;
}

function Open({ desk }: { desk: Desk }) {
  const [sheet, setSheet] = useState<'import' | 'remove' | null>(null);
  const [given, setGiven] = useState<Shot[]>();
  const shots = useMemo(() => shown(desk), [desk.shots, desk.metas, desk.read, desk.filter]);
  const live = useMemo(() => desk.shots.filter((s) => !s.gone), [desk.shots]);
  const keep = live.filter((s) => s.mark === 'keep').length;
  const remove = live.filter((s) => s.mark === 'remove').length;

  if (desk.viewing) return <Viewer desk={desk} shots={shots} />;
  return (
    <div className="view photos">
      <Strip desk={desk} total={live.length} />
      <div className="table">
        <Contact desk={desk} shots={shots} />
        <Inspector desk={desk} />
      </div>
      <div className="foot">
        <p className="tally">
          <span className={keep ? 'lock' : 'faint'}>{keep} to keep</span>
          <span className={remove ? 'warn' : 'faint'}>{remove} to remove</span>
          <span className="faint">{live.length - keep - remove} undecided</span>
          {desk.skipped.length > 0 && (
            <span className="warn">{desk.skipped.join(' and ')} could not be read, so photos are missing here</span>
          )}
        </p>
        <span className="spacer" />
        <Importing />
        <button type="button" className="button" disabled={remove === 0} onClick={() => setSheet('remove')}>
          {remove ? `Remove ${remove}…` : 'Remove…'}
        </button>
        <button type="button" className="button main" disabled={live.length === 0} onClick={() => (setGiven(undefined), setSheet('import'))}>Import…</button>
      </div>
      {sheet === 'import' && (
        <ImportSheet desk={desk} shots={shots} {...(given ? { given } : {})} onClose={() => setSheet(null)} />
      )}
      {sheet === 'remove' && (
        <RemoveSheet
          desk={desk}
          onClose={() => setSheet(null)}
          onImport={(some) => {
            setGiven(some);
            setSheet('import');
          }}
        />
      )}
    </div>
  );
}

function Importing() {
  const now = useStore((s) => s.importing);
  if (!now) return null;
  const part = now.bytes > 0 ? now.moved / now.bytes : 0;
  return (
    <div className="importing" role="status">
      <span className="quiet">
        {now.done} of {count(now.files, 'file')}, {size(now.moved)} of {size(now.bytes)}
      </span>
      <progress value={part} max={1} aria-label="Import" />
      <button type="button" className="button plain" onClick={() => void call('import.stop')}>Stop</button>
    </div>
  );
}

function Strip({ desk, total }: { desk: Desk; total: number }) {
  const schema = useStore((s) => s.schema);
  const recipes = useStore((s) => s.recipes);
  const cell = useStore((s) => s.cell);
  const { source, filter } = desk;
  const change = (f: Partial<Filter>): void => setDesk({ filter: { ...filter, ...f }, picked: new Set() });
  const looks = useMemo(() => looksIn(desk), [desk.metas, desk.shots]);
  const crops = useMemo(
    () => [...new Set(desk.metas.map((m) => m?.crop).filter((c): c is number => !!c))].sort((a, b) => a - b),
    [desk.metas],
  );
  const nameOf = (l: (typeof looks)[number]): string => {
    const own = recipes.find((r) => r.look.base === l.look.base && r.name && l.key === keyOf(r.look));
    const base = baseOf(schema, l.look).label;
    const same = looks.filter((o) => o.look.base === l.look.base);
    return own?.name ?? (same.length > 1 ? `${base} ${same.indexOf(l) + 1}` : base);
  };
  const filtered = filter !== noFilter && JSON.stringify(filter) !== JSON.stringify(noFilter);

  return (
    <div className="strip" data-tauri-drag-region>
      <span className="lamp on" />
      <h1>{source.name}</h1>
      {source.battery !== null && <Battery level={source.battery} />}
      <span className="faint total">{count(total, 'shot')}</span>
      {source.kind === 'card' && !source.demo ? (
        <button type="button" className="button plain" onClick={() => void eject()}>Eject</button>
      ) : (
        <button type="button" className="button plain" onClick={() => void closeSource()}>Close</button>
      )}
      <span className="spacer" />
      <Pick
        label="Show"
        value={filter.mark}
        options={[['all', 'All'], ['open', 'Undecided'], ['keep', 'Keep'], ['remove', 'Remove']]}
        onPick={(mark) => change({ mark })}
      />
      {looks.length > 1 && (
        <Select
          label="Recipe"
          value={filter.look ?? ''}
          options={[['', 'Any recipe'], ...looks.map((l) => [l.key, `${nameOf(l)} (${l.shots.length})`] as const)]}
          onPick={(look) => change({ look: look || null })}
        />
      )}
      {crops.length > 1 && (
        <Select
          label="Crop"
          value={String(filter.crop ?? '')}
          options={[['', 'Any crop'], ...crops.map((c) => [String(c), `${c}mm`] as const)]}
          onPick={(crop) => change({ crop: crop ? Number(crop) : null })}
        />
      )}
      <Select
        label="Files"
        value={filter.only ?? ''}
        options={[['', 'Any file'], ['raw', 'With RAW'], ['new', 'Not imported']]}
        onPick={(only) => change({ only: (only || null) as Filter['only'] })}
      />
      {filtered && (
        <button type="button" className="button plain" aria-label="Clear filters" onClick={() => setDesk({ filter: noFilter, picked: new Set() })}>
          <Icon name="close" />
        </button>
      )}
      <input
        className="slider"
        type="range"
        aria-label="Size of the photos"
        min={130}
        max={420}
        value={cell}
        onChange={(e) => {
          set({ cell: Number(e.target.value) });
          localStorage.setItem('cell', e.target.value);
        }}
      />
    </div>
  );
}
