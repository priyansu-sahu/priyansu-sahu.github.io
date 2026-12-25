import { useEffect, useLayoutEffect, useRef, useState, type DragEvent } from 'react';
import { inApp } from './api';
import { Log } from './log/Log';
import { Icon, useKeys } from './parts';
import { Photos } from './photos/Photos';
import { readFile } from './recipes/files';
import { Recipes } from './recipes/Recipes';
import { Setup } from './setup/Setup';
import { set, useStore, type Tab } from './store';

// The GR IV's menu has lettered chapters. So does this.
const chapters: readonly (readonly [string, Tab, string])[] = [
  ['A', 'photos', 'Photos'],
  ['B', 'recipes', 'Recipes'],
  ['C', 'log', 'Log'],
  ['D', 'setup', 'Setup'],
];

export function App() {
  const ready = useStore((s) => s.ready);
  const failed = useStore((s) => s.failed);
  const tab = useStore((s) => s.tab);
  const viewing = useStore((s) => s.tab === 'photos' && !!s.desk?.viewing);
  const [over, setOver] = useState(false);

  useKeys((e) => {
    if ((e.metaKey || e.ctrlKey) && e.key >= '1' && e.key <= '4') {
      e.preventDefault();
      set({ tab: chapters[Number(e.key) - 1]![1] });
    }
  });
  // This is an app and not a page: no menu to reload it from, no key either.
  useEffect(() => {
    if (!inApp) return;
    const menu = (e: Event): void => e.preventDefault();
    const reload = (e: KeyboardEvent): void => {
      if (e.key === 'F5' || ((e.metaKey || e.ctrlKey) && e.key === 'r')) e.preventDefault();
    };
    window.addEventListener('contextmenu', menu);
    window.addEventListener('keydown', reload);
    return () => {
      window.removeEventListener('contextmenu', menu);
      window.removeEventListener('keydown', reload);
    };
  }, []);

  if (failed) {
    return (
      <div className="alone">
        <h1>GR Desk could not start</h1>
        <p className="quiet">{failed}</p>
      </div>
    );
  }
  if (!ready) return null;

  const drop = {
    onDragOver: (e: DragEvent) => {
      if (![...e.dataTransfer.types].includes('Files')) return;
      e.preventDefault();
      setOver(true);
    },
    onDragLeave: (e: DragEvent) => {
      if (e.relatedTarget === null) setOver(false);
    },
    onDrop: (e: DragEvent) => {
      e.preventDefault();
      setOver(false);
      const file = e.dataTransfer.files[0];
      if (file) void readFile(file);
    },
  };

  return (
    <div className="app" {...drop}>
      <nav className="rail" aria-label="Chapters" hidden={viewing}>
        <div className="grip" data-tauri-drag-region />
        {chapters.map(([letter, id, name]) => (
          <button key={id} type="button" aria-current={tab === id ? 'page' : undefined} onClick={() => set({ tab: id })}>
            <b aria-hidden>{letter}</b>
            {name}
          </button>
        ))}
      </nav>
      <main className={viewing ? 'whole' : undefined}>
        {tab === 'photos' && <Photos />}
        {tab === 'recipes' && <Recipes />}
        {tab === 'log' && <Log />}
        {tab === 'setup' && <Setup />}
      </main>
      {over && (
        <div className="dropping">
          <p>Drop a GR photo to read its recipe, or a recipe file to add it</p>
          <span className="corners" />
        </div>
      )}
      <Notices />
    </div>
  );
}

function Notices() {
  const notice = useStore((s) => s.notice);
  const box = useRef<HTMLDivElement>(null);
  // As a popover it lies over an open dialog too, where an error may come from.
  useLayoutEffect(() => {
    box.current?.showPopover?.();
  }, [notice]);
  if (!notice) return null;
  return (
    <div ref={box} popover="manual" className={`notice${notice.bad ? ' bad' : ''}`} role={notice.bad ? 'alert' : 'status'} key={notice.text}>
      <span>{notice.text}</span>
      {notice.act && (
        <button
          type="button"
          onClick={() => {
            set({ notice: null });
            notice.act!.run();
          }}
        >
          {notice.act.name}
        </button>
      )}
      <button type="button" aria-label="Dismiss" onClick={() => set({ notice: null })}><Icon name="close" /></button>
    </div>
  );
}
