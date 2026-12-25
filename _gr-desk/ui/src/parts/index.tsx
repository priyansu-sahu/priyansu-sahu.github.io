import { useEffect, useRef, type ReactNode } from 'react';

const paths = {
  down: 'M2 3.5 5 6.5 8 3.5',
  right: 'M3.5 2 6.5 5 3.5 8',
  left: 'M6.5 2 3.5 5 6.5 8',
  close: 'M2 2 8 8M8 2 2 8',
  tick: 'M1.5 5.2 4 7.7 8.5 2.5',
  copied: 'M5 1v5M2.8 4 5 6.2 7.2 4M1.5 8.8h7',
} as const;

export const Icon = ({ name, size = 10 }: { name: keyof typeof paths; size?: number }) => (
  <svg width={size} height={size} viewBox="0 0 10 10" fill="none" stroke="currentColor" strokeWidth="1.4" aria-hidden>
    <path d={paths[name]} />
  </svg>
);

export const Battery = ({ level }: { level: number }) => (
  <span className="quiet" style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }} title={`Battery ${level}%`}>
    <svg width="22" height="11" viewBox="0 0 22 11" aria-hidden>
      <rect x="0.5" y="0.5" width="18" height="10" rx="1.5" fill="none" stroke="currentColor" />
      <rect x="20" y="3.5" width="2" height="4" fill="currentColor" />
      <rect x="2" y="2" width={(15 * level) / 100} height="7" fill={level > 15 ? 'currentColor' : 'var(--warn)'} />
    </svg>
    {level}%
  </span>
);

/** One of a few choices, side by side. */
export function Pick<T extends string>({ label, value, options, onPick }: {
  label: string;
  value: T | null;
  options: readonly (readonly [T, ReactNode])[];
  onPick: (value: T) => void;
}) {
  return (
    <div className="pick" role="group" aria-label={label}>
      {options.map(([id, text]) => (
        <button key={id} type="button" aria-pressed={id === value} onClick={() => onPick(id)}>{text}</button>
      ))}
    </div>
  );
}

/** One of many. The first option is what stands for no choice. */
export function Select({ label, value, options, onPick }: {
  label: string;
  value: string;
  options: readonly (readonly [string, string])[];
  onPick: (value: string) => void;
}) {
  return (
    <span className={`select${value !== options[0]?.[0] ? ' set' : ''}`}>
      <select aria-label={label} value={value} onChange={(e) => onPick(e.target.value)}>
        {options.map(([id, text]) => <option key={id} value={id}>{text}</option>)}
      </select>
      <Icon name="down" />
    </span>
  );
}

/** A dialog. Escape and a click beside it close it, unless it is busy. */
export function Sheet({ title, intro, wide, busy, onClose, children, foot }: {
  title: string;
  intro?: ReactNode;
  wide?: boolean;
  busy?: boolean;
  onClose: () => void;
  children?: ReactNode;
  foot: ReactNode;
}) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const dialog = ref.current;
    dialog?.showModal();
    return () => dialog?.close();
  }, []);
  return (
    <dialog
      ref={ref}
      className={`sheet${wide ? ' wide' : ''}`}
      aria-label={title}
      onCancel={(e) => {
        e.preventDefault();
        if (!busy) onClose();
      }}
      // Chromium closes a dialog at the second Escape, whatever it was told.
      onClose={() => (busy ? ref.current?.showModal() : onClose())}
      onMouseDown={(e) => e.target === e.currentTarget && !busy && onClose()}
    >
      <header>
        <h2>{title}</h2>
        {intro && <p>{intro}</p>}
      </header>
      {children && <div className="inside">{children}</div>}
      <footer>{foot}</footer>
    </dialog>
  );
}

/** Whether a key press belongs to something being typed in, or to a dialog. */
export function isTaken(e: KeyboardEvent): boolean {
  const t = e.target as HTMLElement | null;
  if (document.querySelector('dialog[open]')) return true;
  return !!t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName)) && (t as HTMLInputElement).type !== 'range';
}

/** Listens for keys while the component is on screen. */
export function useKeys(hear: (e: KeyboardEvent) => void): void {
  const latest = useRef(hear);
  latest.current = hear;
  useEffect(() => {
    const on = (e: KeyboardEvent): void => {
      if (!isTaken(e)) latest.current(e);
    };
    window.addEventListener('keydown', on);
    return () => window.removeEventListener('keydown', on);
  }, []);
}
