import { useMemo, useState } from 'react';
import { count } from '../format';
import { Pick } from '../parts';
import { looksIn } from '../photos/filter';
import { baseOf } from '../recipes/look';
import { recipeWith, set, useStore, type Desk } from '../store';
import type { Meta } from '../types';
import { byAperture, byCrop, byHour, byIso, byShutter, most, type Bin } from './tally';

/** How someone shoots, read from the photos that are open. */
export function Log() {
  const desk = useStore((s) => s.desk);
  if (!desk) {
    return (
      <div className="alone">
        <h1>How you shoot</h1>
        <p className="quiet">Open a camera, a card or a folder first. The log is made from its photos.</p>
        <button type="button" className="button main" onClick={() => set({ tab: 'photos' })}>Go to Photos</button>
      </div>
    );
  }
  return <Of desk={desk} />;
}

function Of({ desk }: { desk: Desk }) {
  const schema = useStore((s) => s.schema);
  const recipes = useStore((s) => s.recipes);
  const [only, setOnly] = useState<'all' | 'keep'>('all');
  const [table, setTable] = useState(false);

  const numbers = desk.shots.filter((s) => !s.gone && (only === 'all' || s.mark === 'keep')).map((s) => s.n);
  const metas = numbers.map((n) => desk.metas[n]).filter((m): m is Meta => !!m?.shutter);
  const keepers = desk.shots.some((s) => !s.gone && s.mark === 'keep');

  const charts = useMemo(() => {
    const wanted = new Set(numbers);
    const names = new Map<string, number>();
    for (const l of looksIn(desk)) {
      const used = l.shots.filter((n) => wanted.has(n)).length;
      if (used === 0) continue;
      const name = recipeWith(recipes, l.look)?.name ?? baseOf(schema, l.look).label;
      names.set(name, (names.get(name) ?? 0) + used);
    }
    const looks = [...names].map(([label, n]): Bin => ({ label, count: n })).sort((a, b) => b.count - a.count);
    const rest = looks.slice(7).reduce((sum, b) => sum + b.count, 0);
    return [
      { title: 'Focal length', bins: byCrop(metas) },
      { title: 'Aperture', bins: byAperture(metas) },
      { title: 'Shutter speed', bins: byShutter(metas) },
      { title: 'Sensitivity', bins: byIso(metas) },
      { title: 'Time of day', bins: byHour(metas) },
      { title: 'Recipe', bins: rest > 0 ? [...looks.slice(0, 7), { label: 'All others', count: rest }] : looks, rows: true },
    ];
  }, [desk.metas, desk.shots, only, recipes]);

  return (
    <div className="view log">
      <div className="strip" data-tauri-drag-region>
        <h1>How you shoot</h1>
        <span className="faint">
          {count(metas.length, 'photo')} on {desk.source.name}
          {!desk.read && ', still reading'}
        </span>
        <span className="spacer" />
        <Pick
          label="Photos"
          value={only}
          options={[['all', 'All photos'], ['keep', 'Only those to keep']]}
          onPick={setOnly}
        />
        <button type="button" className="button plain" aria-pressed={table} onClick={() => setTable(!table)}>
          {table ? 'Show charts' : 'Show as a table'}
        </button>
      </div>
      <div className="charts">
        {metas.length === 0 ? (
          <div className="nothing">
            <p>{only === 'keep' && !keepers ? 'No photos are marked to keep yet' : desk.read ? 'These photos do not say how they were taken' : 'Reading the photos'}</p>
          </div>
        ) : (
          charts.map((c) => <Chart key={c.title} {...c} total={metas.length} table={table} />)
        )}
      </div>
    </div>
  );
}

function Chart({ title, bins, total, rows, table }: { title: string; bins: Bin[]; total: number; rows?: boolean; table: boolean }) {
  const top = most(bins);
  const highest = Math.max(1, ...bins.map((b) => b.count));
  const [at, setAt] = useState<number | null>(null);
  const share = (n: number): string => `${Math.round((n / total) * 100)}%`;

  return (
    <figure className="chart">
      <figcaption>
        <span className="quiet">{title}</span>
        <strong>{top?.label.replace(/ to .*/, '') ?? '–'}</strong>
        {top && <span className="faint">{top.count} of {total}</span>}
      </figcaption>
      {table ? (
        <table>
          <thead className="sr"><tr><th>{title}</th><th>Photos</th><th>Share</th></tr></thead>
          <tbody>
            {bins.filter((b) => b.count > 0).map((b) => (
              <tr key={b.label}><th scope="row">{b.label}</th><td>{b.count}</td><td className="faint">{share(b.count)}</td></tr>
            ))}
          </tbody>
        </table>
      ) : rows ? (
        <ol className="bars">
          {bins.map((b) => (
            <li key={b.label} className={b === top ? 'top' : undefined} title={`${b.label}: ${b.count} of ${total}, ${share(b.count)}`}>
              <span className="grow">{b.label}</span>
              <span className="track"><i style={{ width: `${(b.count / highest) * 100}%` }} /><b>{b.count}</b></span>
            </li>
          ))}
        </ol>
      ) : (
        <div className="columns" role="img" aria-label={`${title}: mostly ${top?.label ?? 'nothing'}`} onPointerLeave={() => setAt(null)}>
          {bins.map((b, i) => (
            <span key={b.label} className={`column${b === top ? ' top' : ''}${i === at ? ' at' : ''}`} onPointerEnter={() => setAt(i)}>
              <span className="space">
                <i style={{ height: b.count ? `max(3px, ${(b.count / highest) * 100}%)` : 0 }} />
                {b === top && at === null && <b style={{ bottom: `${(b.count / highest) * 100}%` }}>{b.count}</b>}
              </span>
              <small>{b.tick ?? ''}</small>
              {i === at && (
                <span className={`tip${i > bins.length / 2 ? ' left' : ''}`} role="status">
                  <strong>{count(b.count, 'photo')}</strong> {b.label}
                </span>
              )}
            </span>
          ))}
        </div>
      )}
    </figure>
  );
}
