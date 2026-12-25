import { useState } from 'react';
import { call, pickFolder } from '../api';
import { Battery } from '../parts';
import { attempt, openSource, useStore } from '../store';
import type { Source } from '../types';

const where = (s: Source): string => {
  if (s.kind === 'camera') return s.demo ? 'Demo camera on USB' : 'USB';
  if (s.kind === 'card') return s.demo ? 'Demo card in a reader' : 'Card in a reader';
  return s.place;
};

/** The first screen: a GR from behind, with what is connected on its LCD. */
export function Connect() {
  const sources = useStore((s) => s.sources);
  const opening = useStore((s) => s.opening);
  const [building, setBuilding] = useState(false);
  const demo = sources.some((s) => s.demo);
  const connected = sources.length > 0;

  const openFolder = async (): Promise<void> => {
    const path = await pickFolder('Open a folder of photos');
    if (path) await openSource(`folder:${path}`);
  };
  const startDemo = async (): Promise<void> => {
    setBuilding(true);
    await attempt(() => call('demo.start'));
    setBuilding(false);
  };

  return (
    <div className="connect">
      <div className="back">
        <CameraBack on={connected} />
        <div className="lcd">
          {opening ? (
            <p className="lcd-say">
              Reading {sources.find((s) => s.id === opening.id)?.name ?? 'the folder'}
              {opening.percent > 0 && ` ${opening.percent}%`}
            </p>
          ) : (
            <>
              <p className="lcd-say">
                {connected
                  ? 'Choose where to look'
                  : 'Connect your GR IV with its USB-C cable, or put its microSD card in a reader'}
              </p>
              <ul className="menu">
                {sources.map((s) => (
                  <li key={s.id}>
                    <button type="button" autoFocus={s === sources[0]} onClick={() => void openSource(s.id)}>
                      <span className="grow">
                        {s.name}
                        <span className="faint"> {where(s)}</span>
                      </span>
                      {s.pending > 0 && <span className="warn">{s.pending} to remove</span>}
                      {s.battery !== null && <Battery level={s.battery} />}
                    </button>
                  </li>
                ))}
                <li><button type="button" onClick={() => void openFolder()}>Open a folder…</button></li>
                {!demo && (
                  <li>
                    <button type="button" disabled={building} onClick={() => void startDemo()}>
                      <span className="grow">{building ? 'Getting the demo ready' : 'Try it without a camera'}</span>
                    </button>
                  </li>
                )}
              </ul>
            </>
          )}
        </div>
      </div>
      {demo && !opening && (
        <p className="faint connect-note">
          The demo camera and the demo card hold the same photos. Mark some on the camera, then open the card.
        </p>
      )}
    </div>
  );
}

/** Drawn from the GR IV's proportions, 109 by 61 mm at ten units to one. */
const CameraBack = ({ on }: { on: boolean }) => (
  <svg viewBox="-6 -46 1106 664" aria-hidden>
    <g fill="#1b1b1b" stroke="#333" strokeWidth="2">
      <path d="M842 4v-22q0-7 7-7h66q7 0 7 7V4z" />
      <path d="M690 4v-26q0-9 9-9h84q9 0 9 9V4z" />
      <path d="M46 4h1002q42 0 42 44v520q0 42-42 42H46Q4 610 4 568V48Q4 4 46 4z" />
    </g>
    <g stroke="#3c3c3c" strokeWidth="1.5">
      {[708, 721, 734, 747, 760, 773].map((x) => <path key={x} d={`M${x}-28V0`} />)}
    </g>
    <rect x="34" y="62" width="652" height="440" rx="10" fill="#101010" stroke="#2a2a2a" strokeWidth="2" />
    <g fill="#141414" stroke="#3a3a3a" strokeWidth="2">
      <rect x="930" y="26" width="104" height="34" rx="17" />
      <rect x="1034" y="84" width="34" height="118" rx="17" />
      <circle cx="768" cy="196" r="27" />
      <circle cx="884" cy="334" r="86" />
      <circle cx="884" cy="334" r="36" />
      <circle cx="768" cy="474" r="27" />
      <circle cx="1000" cy="474" r="27" />
    </g>
    <g stroke="#4a4a4a" strokeWidth="2.5" fill="none" strokeLinecap="round">
      <path d="M762 186v20l15-10z" strokeLinejoin="round" />
      <path d="M1051 100v14m-7-7h14M1044 180h14" />
      <path d="M876 268l8-8 8 8M876 400l8 8 8-8M818 326l-8 8 8 8M950 326l8 8-8 8" strokeLinejoin="round" />
    </g>
    <g fill="#6a6a6a" fontSize="17" fontWeight="500" textAnchor="middle" style={{ fontStretch: '85%' }}>
      <text x="982" y="49">ADJ.</text>
      <text x="884" y="340">OK</text>
      <text x="768" y="480">Fn</text>
      <text x="1000" y="522" fontSize="15">MENU</text>
    </g>
    <g stroke="#4a4a4a" strokeWidth="2.5"><path d="M991 468h18M991 474h18M991 480h18" /></g>
    <circle cx="884" cy="196" r="7" fill={on ? 'var(--lock)' : '#333'} className={on ? 'glow' : undefined} />
  </svg>
);
