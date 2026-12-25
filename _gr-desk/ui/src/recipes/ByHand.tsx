import { useEffect, useRef, useState } from 'react';
import { besideRows } from '../format';
import { Icon, useKeys } from '../parts';
import { useStore } from '../store';
import type { Beside, Look } from '../types';
import { baseOf, inUse, show } from './look';

interface Step {
  title: string;
  value?: string;
  /** Where the marker goes on a scale, 0 to 1. */
  at?: number;
  note?: string;
  /** The camera has this value already, if the slot was not changed before. */
  same?: boolean;
}

const menuOf: Record<string, string> = {
  'White Balance': 'White Balance is a setting of its own. For the shift, press Fn on it.',
};

/** A recipe one setting at a time, large enough to read with the camera in
 *  hand. The way in that needs no wireless. */
export function ByHand({ name, look, beside, onClose }: { name: string; look: Look; beside: Beside; onClose: () => void }) {
  const schema = useStore((s) => s.schema);
  const base = baseOf(schema, look);
  const [at, setAt] = useState(0);
  const list = useRef<HTMLUListElement>(null);

  const steps: Step[] = [
    {
      title: 'Open a Custom slot',
      note: 'On the camera press MENU, go to A5 and choose Image Control. Go down to Custom 1, 2 or 3 and press Fn.',
    },
    { title: 'Base image', value: base.label, note: 'Start from this Image Control.' },
    ...base.params.filter((p) => inUse(schema, look, p)).map((p): Step => {
      const info = schema.params[p]!;
      const value = look.values[p] ?? 0;
      return {
        title: info.label,
        value: show(info, value),
        same: value === base.factory[p],
        ...(info.kind === 'steps' ? { at: (value - info.min) / (info.max - info.min) } : {}),
      };
    }),
    ...besideRows(beside).map(([title, value]): Step => ({
      title,
      value,
      note: menuOf[title] ?? 'Not part of the slot. Set it in the camera’s menu.',
    })),
  ];
  const step = steps[Math.min(at, steps.length - 1)]!;
  const last = at === steps.length - 1;
  const go = (by: number): void => setAt(Math.min(steps.length - 1, Math.max(0, at + by)));

  useKeys((e) => {
    if (['ArrowDown', 'ArrowRight', 'Enter', ' '].includes(e.key)) last && e.key !== 'ArrowDown' && e.key !== 'ArrowRight' ? onClose() : go(1);
    else if (['ArrowUp', 'ArrowLeft'].includes(e.key)) go(-1);
    else if (e.key === 'Escape') onClose();
    else return;
    e.preventDefault();
  });
  useEffect(() => {
    list.current?.children[at]?.scrollIntoView({ block: 'nearest' });
  }, [at]);

  return (
    <div className="hand">
      <div className="hand-list">
        <button type="button" className="button plain" onClick={onClose}><Icon name="left" /> {name}</button>
        <ul className="menu" ref={list}>
          {steps.map((s, i) => (
            <li key={s.title}>
              <button type="button" aria-current={i === at} onClick={() => setAt(i)}>
                <span className={`grow${s.same ? ' faint' : ''}`}>{s.title}</span>
                <span className={s.same ? 'faint' : undefined}>{s.value}</span>
              </button>
            </li>
          ))}
        </ul>
      </div>
      <div className="hand-now" aria-live="polite">
        <h1>{step.title}</h1>
        {step.value && <p className={`hand-value${step.value.length > 6 ? ' words' : ''}`}>{step.value}</p>}
        {step.at !== undefined && (
          <div className="hand-scale" aria-hidden>
            {[-4, -3, -2, -1, 0, 1, 2, 3, 4].map((n) => <i key={n} className={n === 0 ? 'zero' : undefined} />)}
            <b style={{ left: `${step.at * 100}%` }} />
          </div>
        )}
        <p className="hand-note">
          {step.note ?? (step.same ? `The camera ships ${base.label} with this value, so it may be right already.` : '')}
        </p>
        <div className="hand-go">
          <button type="button" className="button" disabled={at === 0} onClick={() => go(-1)}>Back</button>
          <button type="button" className="button main" onClick={() => (last ? onClose() : go(1))}>{last ? 'Done' : 'Next'}</button>
        </div>
      </div>
    </div>
  );
}
