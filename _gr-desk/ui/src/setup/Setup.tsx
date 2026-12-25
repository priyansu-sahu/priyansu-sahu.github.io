import { useState } from 'react';
import { call, picture, pickFolder } from '../api';
import { Pick } from '../parts';
import { attempt, closeSource, saveSettings, set, useStore } from '../store';
import type { FileKind, Layout, Settings, Source } from '../types';

const keys: readonly (readonly [string, string])[] = [
  ['P', 'Keep'],
  ['X or Delete', 'Remove'],
  ['U', 'Take the mark off'],
  ['Arrows', 'Move the frame'],
  ['Shift and arrows', 'Select several'],
  ['Space or Enter', 'Open and close a photo'],
  ['Z', 'Look closer'],
  ['C', 'Hold a photo beside the next ones'],
  ['I', 'Hide the exposure line'],
];

const allowed: readonly (readonly [string, string, string, string])[] = [
  ['See and import photos', 'Yes', 'Yes', '–'],
  ['Remove photos', 'No', 'Yes', '–'],
  ['Read a recipe from a photo', 'Yes', 'Yes', '–'],
  ['Put a recipe in C1 to C3', 'No', 'No', 'Yes'],
];

export function Setup() {
  const settings = useStore((s) => s.settings);
  const demo = useStore((s) => s.sources.some((o) => o.demo));
  const demoOpen = useStore((s) => !!s.desk?.source.demo);
  const version = useStore((s) => s.version);
  const mac = useStore((s) => s.platform === 'macos');
  const [busy, setBusy] = useState(false);

  const choose = async (): Promise<void> => {
    const to = await pickFolder('Import photos to', settings.importTo);
    if (to) await saveSettings({ importTo: to });
  };
  const toggleDemo = async (): Promise<void> => {
    setBusy(true);
    if (demo && demoOpen) await closeSource();
    const sources = await attempt(() => call<Source[]>(demo ? 'demo.stop' : 'demo.start'));
    if (sources) set({ sources });
    setBusy(false);
  };
  const forget = async (): Promise<void> => {
    const next = await attempt(() => call<Settings>('reference'));
    if (next) set({ settings: next });
  };
  const kinds: readonly (readonly [FileKind, string])[] = [['jpeg', 'JPEG'], ['raw', 'RAW'], ['movie', 'Movies']];
  const layouts: readonly (readonly [Layout, string])[] = [['year', 'Year and day'], ['day', 'Day'], ['flat', 'None']];

  return (
    <div className="view setup">
      <div className="strip" data-tauri-drag-region><h1>Setup</h1></div>
      <div className="pages">
        <section>
          <h2>Import</h2>
          <div className="lines">
            <span className="name">To</span>
            <span className="path">
              <span className={settings.importTo ? '' : 'faint'}><bdi>{settings.importTo ?? 'Asked the first time'}</bdi></span>
              <button type="button" className="button" onClick={() => void choose()}>Choose…</button>
            </span>
            <span className="name">Folders by</span>
            <Pick label="Folders by" value={settings.layout} options={layouts} onPick={(layout) => void saveSettings({ layout })} />
            <span className="name">Files</span>
            <span className="checks">
              {kinds.map(([kind, name]) => (
                <label key={kind} className="check">
                  <input
                    type="checkbox"
                    checked={settings.kinds.includes(kind)}
                    onChange={(e) => void saveSettings({ kinds: e.target.checked ? [...settings.kinds, kind] : settings.kinds.filter((k) => k !== kind) })}
                  />
                  {name}
                </label>
              ))}
            </span>
          </div>
        </section>

        <section>
          <h2>Photo recipes are shown on</h2>
          {settings.hasReference ? (
            <div className="reference">
              <img src={`${picture('reference')}?${JSON.stringify(settings.reference)?.length ?? 0}`} alt="Your chosen photo" />
              <button type="button" className="button" onClick={() => void forget()}>Use the samples again</button>
            </div>
          ) : (
            <p className="quiet">The samples, or whichever photo is open. To always use one of yours, open it in Photos and choose “Preview recipes on this”.</p>
          )}
        </section>

        <section>
          <h2>What the GR IV allows</h2>
          <table className="allowed">
            <thead><tr><td /><th>USB cable</th><th>Card in a reader</th><th>Bluetooth</th></tr></thead>
            <tbody>
              {allowed.map(([what, ...ways]) => (
                <tr key={what}>
                  <th scope="row">{what}</th>
                  {ways.map((w, i) => <td key={i} className={w === 'Yes' ? 'lock' : w === 'No' ? 'warn' : 'faint'}>{w}</td>)}
                </tr>
              ))}
            </tbody>
          </table>
          <p className="quiet">
            These are the camera’s limits. Ricoh says files on a GR IV cannot be deleted from a computer over USB, and
            its USB port has no command for Image Control. Photos in the camera’s own memory can only be removed on the camera.
          </p>
        </section>

        <section>
          <h2>Keys</h2>
          <dl className="keys">{keys.map(([k, what]) => <div key={k}><dt>{k}</dt><dd>{what}</dd></div>)}</dl>
          <p className="faint">{mac ? '⌘' : 'Ctrl'} 1 to 4 goes to a chapter.</p>
        </section>

        <section>
          <h2>Demo</h2>
          <p className="quiet">A made-up GR IV with a card, to try everything on. Nothing it does touches your files.</p>
          <button type="button" className="button" disabled={busy} onClick={() => void toggleDemo()}>
            {demo ? 'Put the demo away' : 'Start the demo'}
          </button>
        </section>

        <section>
          <h2>About</h2>
          <p className="quiet">
            GR Desk {version}. Not made by, or connected with, Ricoh. The recipe preview and the way to the camera’s Custom
            slots build on research by the GR Photo project, and reading recipes from photos on research by Rich Adams.
          </p>
        </section>
      </div>
    </div>
  );
}
