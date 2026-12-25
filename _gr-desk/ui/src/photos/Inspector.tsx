import { Fragment, useState } from 'react';
import { call } from '../api';
import { aperture, besideRows, clock, dayShort, ev, focusOf, number, shutter, size } from '../format';
import { baseOf, differences } from '../recipes/look';
import { attempt, recipeWith, set, tell, useStore, type Desk } from '../store';
import type { Meta, Settings, Shot } from '../types';

const kindName = { jpeg: 'JPG', raw: 'DNG', movie: 'MOV' } as const;

/** What the shot under the frame was taken with. */
export function Inspector({ desk }: { desk: Desk }) {
  const shot = desk.cursor === null ? undefined : desk.shots[desk.cursor];
  const meta = desk.cursor === null ? undefined : desk.metas[desk.cursor];
  if (!shot || shot.gone) return <aside className="about" />;
  const taken = meta?.taken ?? shot.taken;
  return (
    <aside className="about" aria-label="About this photo">
      <h2>{number(shot)}</h2>
      {taken && <p className="quiet">{dayShort(taken)}, {clock(taken)}</p>}
      {meta && meta.shutter !== null && <Exposure meta={meta} />}
      {meta && <RecipeOf key={shot.n} meta={meta} shot={shot} desk={desk} />}
      <dl className="facts">
        {shot.files.map((f) => (
          <Fragment key={f.kind}><dt>{kindName[f.kind]}</dt><dd>{size(f.size)}</dd></Fragment>
        ))}
        {shot.internal && <><dt>Stored</dt><dd>In the camera</dd></>}
        {shot.imported && (
          <>
            <dt>{shot.files.every((f) => f.imported) ? 'Imported' : `${kindName[shot.files.find((f) => f.imported)?.kind ?? 'jpeg']} imported`}</dt>
            <dd>{dayShort(shot.imported)}</dd>
          </>
        )}
        {meta?.shutterCount && <><dt>Shutter count</dt><dd>{meta.shutterCount.toLocaleString('en')}</dd></>}
      </dl>
    </aside>
  );
}

export const Exposure = ({ meta }: { meta: Meta }) => (
  <dl className="exposure">
    <div><dt className="sr">Shutter speed</dt><dd>{shutter(meta.shutter)}</dd></div>
    <div><dt className="sr">Aperture</dt><dd>{aperture(meta.aperture)}</dd></div>
    <div><dt>ISO</dt><dd>{meta.iso ?? '–'}</dd></div>
    <div><dt>EV</dt><dd>{ev(meta.ev)}</dd></div>
    {meta.crop && <div><dt className="sr">Crop</dt><dd>{meta.crop}<small>mm</small></dd></div>}
    {focusOf(meta) && <div className="long"><dt className="sr">Focus</dt><dd>{focusOf(meta)}</dd></div>}
  </dl>
);

function RecipeOf({ meta, shot, desk }: { meta: Meta; shot: Shot; desk: Desk }) {
  const schema = useStore((s) => s.schema);
  const recipes = useStore((s) => s.recipes);
  const [busy, setBusy] = useState(false);
  const found = meta.recipe;
  if (!found) return <p className="faint gap">No recipe is recorded in this photo.</p>;
  const base = baseOf(schema, found.look);
  const own = recipeWith(recipes, found.look);
  const changed = differences(schema, found.look);
  const unsure = [...new Set(found.unsure.map((p) => schema.params[p]?.label.toLowerCase()))];

  const showOn = async (): Promise<void> => {
    setBusy(true);
    const settings = await attempt(() => call<Settings>('reference', { session: desk.session, shot: shot.n }));
    setBusy(false);
    if (settings) {
      set({ settings });
      tell({ text: `Recipes are now shown on ${number(shot)}.` });
    }
  };

  return (
    <section className="look">
      <h3>{own?.name ?? base.label}</h3>
      {own && <p className="quiet">{base.label}</p>}
      {changed.length === 0 ? (
        <p className="faint">As the camera ships it</p>
      ) : (
        <dl className="facts">
          {changed.map((c) => <div key={c.label + c.value}><dt>{c.label}</dt><dd>{c.value}</dd></div>)}
        </dl>
      )}
      <dl className="facts">
        {besideRows(found.beside).map(([name, value]) => <div key={name}><dt>{name}</dt><dd>{value}</dd></div>)}
      </dl>
      {unsure.length > 0 && (
        <p className="faint">
          Check {unsure.join(' and ')} on the camera. How the GR IV writes {unsure.length > 1 ? 'them' : 'it'} into photos is not fully known.
        </p>
      )}
      <div className="does">
        {own ? (
          <button type="button" className="button" onClick={() => set({ tab: 'recipes', start: { id: own.id } })}>Open recipe</button>
        ) : (
          <button
            type="button"
            className="button"
            onClick={() => set({
              tab: 'recipes',
              start: { look: found.look, beside: found.beside, name: '', from: number(shot), shot: shot.n },
            })}
          >
            Use this recipe
          </button>
        )}
        {!shot.movie && (
          <button type="button" className="button plain" disabled={busy} onClick={() => void showOn()}>Preview recipes on this</button>
        )}
      </div>
    </section>
  );
}
