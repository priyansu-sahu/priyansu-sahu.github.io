import { useEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent } from 'react';
import { call, copyText, picture, saveFile } from '../api';
import { besideRows, number } from '../format';
import { Sheet, Select } from '../parts';
import { looksIn } from '../photos/filter';
import { recipeWith, removeRecipe, saveRecipe, set, tell, useStore, attempt, type Desk } from '../store';
import type { Beside, Look, Parsed, Recipe, Schema } from '../types';
import { ByHand } from './ByHand';
import { readFile } from './files';
import { Controls } from './Gauge';
import { isMonochrome } from '../render';
import { baseOf, differences, onBase, sameLook } from './look';
import { paint, render, usePreview, type Subject } from './preview';
import { SendSheet } from './SendSheet';

/** Something in the list: a kept recipe, a look found in photos, or one of the
 *  camera's own. */
interface Item {
  key: string;
  id?: string;
  name: string;
  look: Look;
  beside: Beside;
  notes: string;
  from?: string;
  uses?: number;
}

type Draft = Pick<Item, 'name' | 'look' | 'beside' | 'notes'>;

// Changes not saved yet, kept through a visit to another chapter and a restart.
const drafts: Record<string, Draft> = JSON.parse(localStorage.getItem('drafts') ?? '{}');
const keepDrafts = (): void => localStorage.setItem('drafts', JSON.stringify(drafts));
// Looks brought in from a photo or a text and not saved yet.
let brought: Item[] = [];
let lastOpen: string | null = null;
let lastSubject: Subject | null = null;

const same = (a: Draft, b: Draft): boolean =>
  a.name === b.name && a.notes === b.notes && sameLook(a.look, b.look) &&
  JSON.stringify(besideRows(a.beside)) === JSON.stringify(besideRows(b.beside));

const samples: Subject[] = [0, 1, 2, 3].map((n) => ({ key: `sample ${n}`, url: picture(`sample/${n}`), look: null }));

const subjectOf = (desk: Desk, n: number): Subject => ({
  key: `shot ${desk.session} ${n}`,
  url: picture(`full/${desk.session}/${n}`),
  look: desk.metas[n]?.recipe?.look ?? null,
});

export function Recipes() {
  const schema = useStore((s) => s.schema);
  const recipes = useStore((s) => s.recipes);
  const desk = useStore((s) => s.desk);
  const settings = useStore((s) => s.settings);
  const start = useStore((s) => s.start);
  const [open, setOpen] = useState<string | null>(lastOpen);
  const [, redraw] = useState(0);
  const [sheet, setSheet] = useState<'paste' | 'hand' | 'send' | null>(null);
  const chooser = useRef<HTMLInputElement>(null);

  const subjects = useMemo(() => {
    const list: Subject[] = [];
    if (desk && desk.cursor !== null && !desk.shots[desk.cursor]?.movie && !desk.shots[desk.cursor]?.gone) list.push(subjectOf(desk, desk.cursor));
    if (settings.hasReference) list.push({ key: `reference ${JSON.stringify(settings.reference)}`, url: picture('reference'), look: settings.reference });
    if (lastSubject && !list.some((s) => s.key === lastSubject!.key) && lastSubject.key.startsWith('file ')) list.unshift(lastSubject);
    return [...list, ...samples];
  }, [desk?.cursor, desk?.metas, settings.hasReference, settings.reference, start]);
  const [subject, setSubject] = useState<Subject>(
    () =>
      subjects.find((s) => s.key === lastSubject?.key) ??
      subjects.find((s) => s.key.startsWith('reference')) ??
      // A photo without colour shows little of most recipes.
      subjects.find((s) => !s.look || !isMonochrome(s.look))!,
  );
  useEffect(() => {
    lastSubject = subject;
  }, [subject]);
  useEffect(() => {
    lastOpen = open;
  }, [open]);

  // Sent here from somewhere else, with a recipe in hand.
  useEffect(() => {
    if (!start) return;
    set({ start: null });
    if ('id' in start) {
      setOpen(start.id);
      return;
    }
    const known = recipeWith(recipes, start.look);
    if (known && !start.name) {
      setOpen(known.id);
      tell({ text: `You already have this one: ${known.name}.` });
    } else {
      const item: Item = {
        key: `new ${Date.now()}`,
        name: start.name,
        look: start.look,
        beside: start.beside ?? {},
        notes: '',
        ...(start.from ? { from: start.from } : {}),
      };
      brought = [item, ...brought.filter((b) => !sameLook(b.look, item.look) || b.name !== item.name)].slice(0, 12);
      setOpen(item.key);
    }
    if (start.photo) setSubject({ key: `file ${start.photo.key}`, url: start.photo.url, look: start.look });
    else if (start.shot !== undefined && desk) setSubject(subjectOf(desk, start.shot));
  }, [start]);

  const groups = useMemo(() => {
    const kept: Item[] = recipes.map((r) => ({ key: r.id, ...r })).sort((a, b) => a.name.localeCompare(b.name));
    const free = brought.filter((b) => !recipes.some((r) => sameLook(r.look, b.look) && r.name === b.name));
    const looks = desk ? looksIn(desk) : [];
    const found: Item[] = looks
      .filter((l) => !recipeWith(recipes, l.look) && !free.some((b) => sameLook(b.look, l.look)))
      .map((l) => ({
        key: `found ${l.key}`,
        name: '',
        look: l.look,
        beside: l.recipe.beside,
        notes: '',
        from: number(desk!.shots[l.shots[0]!]!),
        uses: l.shots.length,
      }));
    const factory: Item[] = schema.bases.map((b) => ({
      key: `base ${b.id}`, name: '', look: { base: b.id, values: b.factory }, beside: {}, notes: '',
    }));
    return [
      { title: 'Not saved yet', items: free },
      { title: 'My recipes', items: kept },
      { title: desk ? `In ${desk.source.name}` : '', items: found },
      { title: 'The camera’s own', items: factory },
    ].filter((g) => g.items.length > 0);
  }, [recipes, desk?.metas, desk?.shots, schema, start, open]);

  const items = groups.flatMap((g) => g.items);
  const item = items.find((i) => i.key === open) ?? items[0]!;
  const draft: Draft = drafts[item.key] ?? item;
  const changed = !same(draft, item);
  const base = baseOf(schema, draft.look);
  const title = draft.name || base.label;

  const edit = (change: Partial<Draft>): void => {
    const { name, look, beside, notes } = draft;
    drafts[item.key] = { name, look, beside, notes, ...change };
    if (same(drafts[item.key]!, item)) delete drafts[item.key];
    keepDrafts();
    redraw((n) => n + 1);
  };

  const save = async (): Promise<Recipe | undefined> => {
    const name = draft.name.trim() || freeName(base.label, recipes);
    const saved = await saveRecipe({
      ...(item.id ? { id: item.id } : {}),
      name,
      look: draft.look,
      beside: draft.beside,
      notes: draft.notes,
      ...(item.from ? { from: item.from } : {}),
    });
    if (!saved) return undefined;
    delete drafts[item.key];
    keepDrafts();
    brought = brought.filter((b) => b.key !== item.key);
    setOpen(saved.id);
    tell({ text: `${saved.name} is saved.` });
    return saved;
  };

  const share = async (how: 'copy' | 'file'): Promise<void> => {
    await attempt(async () => {
      if (how === 'copy') {
        await copyText(await call<string>('recipe.text', { name: title, look: draft.look, beside: draft.beside }));
        tell({ text: 'Copied. It can be pasted back here, or anywhere people share recipes.' });
      } else {
        const recipe = { name: title, look: draft.look, beside: draft.beside, notes: draft.notes };
        const text = await call<string>('recipe.file', { recipes: [recipe] });
        const done = await saveFile(`${title.replace(/[\\/:*?"<>|]/g, '')}.json`, new TextEncoder().encode(text));
        if (done) tell({ text: `${title} is written to a file.` });
      }
    });
  };

  if (sheet === 'hand') return <ByHand name={title} look={draft.look} beside={draft.beside} onClose={() => setSheet(null)} />;
  return (
    <div className="view recipes">
      <div className="strip" data-tauri-drag-region>
        <h1>Recipes</h1>
        <span className="spacer" />
        <button type="button" className="button" onClick={() => setSheet('paste')}>Paste a recipe…</button>
        <button type="button" className="button" onClick={() => chooser.current!.click()}>Open a photo or file…</button>
        <input
          ref={chooser}
          type="file"
          hidden
          accept=".jpg,.jpeg,.dng,.json,.txt"
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = '';
            if (file) void readFile(file);
          }}
        />
      </div>
      <div className="bench">
        <List groups={groups} open={item.key} subject={subject} schema={schema} onOpen={setOpen} />
        <Proof subject={subject} subjects={subjects} look={draft.look} name={title} onSubject={setSubject} />
        <div className="desk-right" key={item.key}>
          <div className="naming">
            <input
              className="title"
              aria-label="Name"
              placeholder={item.key.startsWith('base ') ? base.label : 'Name this recipe'}
              value={draft.name}
              maxLength={60}
              onChange={(e) => edit({ name: e.target.value })}
            />
            <Select
              label="Image Control"
              value={draft.look.base}
              options={schema.bases.map((b) => [b.id, b.label] as const)}
              onPick={(id) => edit({ look: onBase(schema, draft.look, id) })}
            />
            {item.from && <p className="faint">From {item.from}</p>}
          </div>
          <Controls schema={schema} look={draft.look} onChange={(look) => edit({ look })} />
          <BesideFields beside={draft.beside} onChange={(beside) => edit({ beside })} />
          <textarea
            className="field"
            rows={3}
            aria-label="Notes"
            placeholder="Notes"
            value={draft.notes}
            onChange={(e) => edit({ notes: e.target.value })}
          />
        </div>
      </div>
      <div className="foot">
        {item.id && (
          <button type="button" className="button plain" onClick={() => void removeRecipe(recipes.find((r) => r.id === item.id)!)}>Delete</button>
        )}
        <button type="button" className="button plain" onClick={() => void share('copy')}>Copy as text</button>
        <button type="button" className="button plain" onClick={() => void share('file')}>Save as file</button>
        <span className="spacer" />
        {changed && (
          <button
            type="button"
            className="button plain"
            onClick={() => {
              delete drafts[item.key];
              keepDrafts();
              redraw((n) => n + 1);
            }}
          >
            Undo changes
          </button>
        )}
        <button type="button" className="button" disabled={!!item.id && !changed} onClick={() => void save()}>
          {item.id ? 'Save' : 'Save to my recipes'}
        </button>
        <button type="button" className="button" onClick={() => setSheet('send')}>Send by Bluetooth…</button>
        <button type="button" className="button main" onClick={() => setSheet('hand')}>Set on the camera</button>
      </div>
      {sheet === 'paste' && <PasteSheet schema={schema} onClose={() => setSheet(null)} />}
      {sheet === 'send' && <SendSheet name={title} look={draft.look} onClose={() => setSheet(null)} />}
    </div>
  );
}

/** `Positive Film 2`, when there is a `Positive Film` already. */
function freeName(base: string, recipes: Recipe[]): string {
  const taken = new Set(recipes.map((r) => r.name));
  let name = base;
  for (let n = 2; taken.has(name); n++) name = `${base} ${n}`;
  return name;
}

function List({ groups, open, subject, schema, onOpen }: {
  groups: { title: string; items: Item[] }[];
  open: string;
  subject: Subject;
  schema: Schema;
  onOpen: (key: string) => void;
}) {
  return (
    <div className="shelf">
      {groups.map((g) => (
        <section key={g.title}>
          <h2>{g.title}</h2>
          <ul className="menu">
            {g.items.map((i) => {
              const base = baseOf(schema, i.look);
              const name = drafts[i.key]?.name || i.name || base.label;
              const own = i.key.startsWith('base ');
              // Two looks on one base are told apart by what was changed.
              const changes = differences(schema, i.look).map((d) => `${d.label} ${d.value}`);
              const note = i.uses
                ? [`${i.uses} ${i.uses === 1 ? 'shot' : 'shots'}`, ...changes].join(', ')
                : i.name ? base.label : i.from ?? '';
              return (
                <li key={i.key}>
                  <button type="button" aria-current={i.key === open} onClick={() => onOpen(i.key)}>
                    <Swatch subject={subject} look={drafts[i.key]?.look ?? i.look} />
                    <span className="grow">
                      {name}
                      {!own && note && <span className="faint second">{note}</span>}
                    </span>
                    {drafts[i.key] && <span className="unsaved" title="Changes not saved" />}
                  </button>
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}

/** The chosen photo, small, under one recipe. */
function Swatch({ subject, look }: { subject: Subject; look: Look }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const key = JSON.stringify(look);
  useEffect(() => {
    let current = true;
    const timer = setTimeout(() => {
      void render(subject, look, 168, 33)
        .then((a) => {
          if (current && canvas.current) paint(canvas.current, a.pixels);
        })
        .catch(() => undefined);
    }, 60);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  }, [subject.key, key]);
  return <canvas ref={canvas} className="swatch" width={84} height={56} aria-hidden />;
}

/** The recipe on a photo, with a line to draw across it and see the photo as
 *  it was. */
function Proof({ subject, subjects, look, name, onSubject }: {
  subject: Subject;
  subjects: Subject[];
  look: Look;
  name: string;
  onSubject: (s: Subject) => void;
}) {
  const { canvas, shape, fit, failed } = usePreview(subject, look);
  const [split, setSplit] = useState(0.28);
  const frame = useRef<HTMLDivElement>(null);
  const drag = (e: PointerEvent): void => {
    if (e.buttons === 0) return;
    const r = frame.current!.getBoundingClientRect();
    setSplit(Math.min(1, Math.max(0, (e.clientX - r.left) / r.width)));
  };
  const taken = subject.key.startsWith('sample') ? 'Original' : 'As taken';
  return (
    <div className="proof">
      <div className="proof-room">
        <div
          ref={frame}
          className="proof-frame"
          style={{ '--ratio': shape ? shape.width / shape.height : 1.5 } as CSSProperties}
          onPointerDown={(e) => {
            e.currentTarget.setPointerCapture(e.pointerId);
            drag(e);
          }}
          onPointerMove={drag}
        >
          <canvas ref={canvas} role="img" aria-label={`The photo under ${name}`} />
          <img src={subject.url} alt="" draggable={false} style={{ clipPath: `inset(0 ${(1 - split) * 100}% 0 0)` }} />
          <div
            className="cut"
            role="slider"
            tabIndex={0}
            aria-label="Compare with the original"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={Math.round(split * 100)}
            style={{ left: `${split * 100}%` }}
            onKeyDown={(e) => {
              if (e.key === 'ArrowLeft') setSplit(Math.max(0, split - 0.05));
              else if (e.key === 'ArrowRight') setSplit(Math.min(1, split + 0.05));
              else return;
              e.preventDefault();
            }}
          />
        </div>
      </div>
      <div className="proof-foot">
        <span className="faint">{split > 0.02 ? taken : ''}</span>
        <p className={fit === 'good' && !failed ? 'faint' : 'quiet'}>
          {failed
            ? 'This photo could not be read.'
            : fit === 'unusable'
              ? 'This photo has no colour to work with. Choose another to see this recipe.'
              : fit === 'rough'
                ? 'A rough preview: this photo’s own recipe cannot be taken out completely.'
                : 'A close approximation. Sharpness does not show here.'}
        </p>
        <span className="faint">{name}</span>
      </div>
      <div className="subjects" role="group" aria-label="Photo to show recipes on">
        {subjects.map((s) => (
          <button key={s.key} type="button" aria-pressed={s.key === subject.key} aria-label={s.key.split(' ')[0]} onClick={() => onSubject(s)}>
            <img src={s.url.replace('full/', 'small/')} alt="" draggable={false} />
            {s.key === subject.key && <span className="corners" />}
          </button>
        ))}
      </div>
    </div>
  );
}

const balances = ['Auto', 'Multi Auto', 'Daylight', 'Shade', 'Cloudy', 'Fluorescent', 'Tungsten', 'CTE', 'Manual'];

function BesideFields({ beside, onChange }: { beside: Beside; onChange: (b: Beside) => void }) {
  const known = !beside.whiteBalance || balances.includes(beside.whiteBalance);
  const put = (change: Partial<Beside>): void => onChange({ ...beside, ...change });
  const text = (name: 'iso' | 'exposure' | 'shadowCorrection' | 'highlightCorrection', label: string, hint: string) => (
    <label className="line">
      <span>{label}</span>
      <input
        className="field"
        value={beside[name] ?? ''}
        placeholder={hint}
        onChange={(e) => put({ [name]: e.target.value || undefined })}
      />
    </label>
  );
  const nudge = (name: 'shiftAmber' | 'shiftGreen', minus: string, plus: string) => (
    <span className="nudge">
      <button type="button" aria-label={`One step toward ${minus}`} onClick={() => put({ [name]: Math.max(-14, (beside[name] ?? 0) - 1) })}>{minus[0]}</button>
      <output>{beside[name] ? `${beside[name]! > 0 ? plus[0] : minus[0]}${Math.abs(beside[name]!)}` : '0'}</output>
      <button type="button" aria-label={`One step toward ${plus}`} onClick={() => put({ [name]: Math.min(14, (beside[name] ?? 0) + 1) })}>{plus[0]}</button>
    </span>
  );
  return (
    <section className="beside">
      <h3>Set in the camera’s own menus</h3>
      <p className="faint">A Custom slot cannot hold these.</p>
      <div className="line">
        <span>White Balance</span>
        <Select
          label="White Balance"
          value={beside.whiteBalance ?? ''}
          options={[['', 'Not set'], ...(known ? [] : [[beside.whiteBalance!, beside.whiteBalance!] as const]), ...balances.map((b) => [b, b] as const)]}
          onPick={(wb) => put({ whiteBalance: wb || undefined })}
        />
      </div>
      <div className="line">
        <span>Shift</span>
        <span className="nudges">
          {nudge('shiftAmber', 'Blue', 'Amber')}
          {nudge('shiftGreen', 'Magenta', 'Green')}
        </span>
      </div>
      {text('highlightCorrection', 'Highlight Correction', 'Auto')}
      {text('shadowCorrection', 'Shadow Correction', 'Off')}
      {text('iso', 'ISO', 'Up to 3200')}
      {text('exposure', 'Exposure', '−0.3')}
    </section>
  );
}

/** A recipe as someone wrote it, and what was understood of it. */
function PasteSheet({ schema, onClose }: { schema: Schema; onClose: () => void }) {
  const [text, setText] = useState('');
  const [read, setRead] = useState<Parsed | null>(null);
  useEffect(() => {
    if (!text.trim()) {
      setRead(null);
      return;
    }
    let current = true;
    void call<Parsed>('recipe.read', { text }).then((r) => current && setRead(r)).catch(() => undefined);
    return () => {
      current = false;
    };
  }, [text]);
  const look = read?.look;
  const rows = look ? [...differences(schema, look).map((d) => [d.label, d.value] as const), ...besideRows(read.beside)] : [];
  return (
    <Sheet
      wide
      title="Paste a recipe"
      intro="From a website, a caption or a message. Any way of writing it down will usually do."
      onClose={onClose}
      foot={
        <>
          <button type="button" className="button plain" onClick={onClose}>Cancel</button>
          <button
            type="button"
            className="button main"
            disabled={!look}
            onClick={() => {
              set({ start: { look: look!, beside: read!.beside, name: read!.name ?? '' } });
              onClose();
            }}
          >
            Use this recipe
          </button>
        </>
      }
    >
      <div className="paste">
        <textarea
          className="field"
          rows={13}
          autoFocus
          aria-label="The recipe"
          placeholder={'Image Control: Positive Film\nSaturation: +1\nContrast (Highlight): -2\nWhite Balance: Daylight, A2'}
          value={text}
          onChange={(e) => setText(e.target.value)}
        />
        <div className="understood" aria-live="polite">
          {!read && <p className="faint">What is understood appears here as you paste.</p>}
          {read && !look && (
            <p className="quiet">
              {read.given.length > 0
                ? 'Settings are here, but not which Image Control they are for. Add a line such as “Positive Film”.'
                : 'No recipe settings found yet.'}
            </p>
          )}
          {look && (
            <>
              <h3>{read.name ?? baseOf(schema, look).label}</h3>
              {read.name && <p className="quiet">{baseOf(schema, look).label}</p>}
              <dl className="facts">
                {rows.map(([name, value]) => <div key={name + value}><dt>{name}</dt><dd>{value}</dd></div>)}
              </dl>
              {rows.length === 0 && <p className="faint">As the camera ships it</p>}
            </>
          )}
          {read && read.problems.length > 0 && (
            <div className="warn">
              <p>Left out, because the GR IV has no such setting or value:</p>
              <ul>{read.problems.map((p) => <li key={p}>{p}</li>)}</ul>
            </div>
          )}
        </div>
      </div>
    </Sheet>
  );
}

