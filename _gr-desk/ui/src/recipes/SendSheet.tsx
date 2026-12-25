import { useEffect, useRef, useState } from 'react';
import { call, listen } from '../api';
import { Sheet } from '../parts';
import { recipeWith, saveRecipe, tell, useStore } from '../store';
import type { Look } from '../types';
import { baseOf } from './look';

interface Slot {
  number: number;
  name: string;
  look: Look | null;
}

interface Camera {
  model: string;
  firmware: string;
  slots: Slot[];
}

type Stage = { stage: 'searching' } | { stage: 'found'; name: string } | { stage: 'pairing'; code: string | null } | { stage: 'reading' };

let hear: ((s: Stage) => void) | null = null;
listen((e) => {
  if (e.type === 'slots') hear?.(e as unknown as Stage);
});

const says = (s: Stage | null): string => {
  switch (s?.stage) {
    case 'found': return `Found ${s.name}. Connecting`;
    case 'pairing': return 'Accept the code on this computer and press OK on the camera';
    case 'reading': return 'Paired. Reading what the slots hold';
    default: return 'Looking for the camera';
  }
};

/** Puts a recipe into C1, C2 or C3 over Bluetooth. */
export function SendSheet({ name, look, onClose }: { name: string; look: Look; onClose: () => void }) {
  const schema = useStore((s) => s.schema);
  const recipes = useStore((s) => s.recipes);
  const mac = useStore((s) => s.platform === 'macos');
  const demo = useStore((s) => s.sources.some((o) => o.demo));
  const [stage, setStage] = useState<Stage | null>(null);
  const [camera, setCamera] = useState<Camera | null>(null);
  const [slot, setSlot] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const [trouble, setTrouble] = useState('');
  const open = useRef(true);

  useEffect(() => {
    hear = setStage;
    return () => {
      open.current = false;
      hear = null;
      void call('slots.close').catch(() => undefined);
    };
  }, []);

  const connect = async (): Promise<void> => {
    setBusy(true);
    setTrouble('');
    setStage({ stage: 'searching' });
    try {
      const c = await call<Camera>('slots.open');
      if (open.current) setCamera(c);
    } catch (e) {
      if (open.current) setTrouble((e as Error).message);
    }
    if (open.current) {
      setStage(null);
      setBusy(false);
    }
  };

  const send = async (): Promise<void> => {
    const old = camera!.slots.find((s) => s.number === slot)!;
    setBusy(true);
    setTrouble('');
    try {
      // What is about to be replaced is kept, unless it is kept already or is
      // one of the camera's own.
      const plain = old.look && schema.bases.some((b) => b.id === old.look!.base && b.params.every((p) => b.factory[p] === old.look!.values[p]));
      if (old.look && !plain && !recipeWith(recipes, old.look)) {
        const kept = await saveRecipe({ name: old.name || `From C${old.number}`, look: old.look, from: `C${old.number} on ${camera!.model}` });
        if (!kept) throw new Error('What is in the slot could not be saved first, so nothing was sent.');
      }
      const now = await call<Slot>('slots.write', { slot, name, look });
      setCamera({ ...camera!, slots: camera!.slots.map((s) => (s.number === now.number ? now : s)) });
      setSlot(null);
      tell({ text: `${now.name} is in C${now.number}. The camera read it back correctly.` });
    } catch (e) {
      setTrouble((e as Error).message);
    }
    setBusy(false);
  };

  const label = (s: Slot): string => (s.look ? baseOf(schema, s.look).label : 'Not readable here');
  const chosen = camera?.slots.find((s) => s.number === slot);

  return (
    <Sheet
      title={camera ? `${camera.model} is connected` : 'Send to the camera by Bluetooth'}
      intro={
        camera
          ? `Choose the slot for ${name}. What it held is added to your recipes first.`
          : 'The GR IV’s USB port has no way to receive a recipe, so this is the only way besides setting it by hand.'
      }
      onClose={onClose}
      foot={
        <>
          <button type="button" className="button plain" onClick={onClose}>{camera ? 'Close' : 'Cancel'}</button>
          {camera ? (
            <button type="button" className="button main" disabled={!slot || busy} onClick={() => void send()}>
              {busy ? 'Sending' : chosen ? `Replace ${chosen.name || label(chosen)}` : 'Send'}
            </button>
          ) : (
            <button type="button" className="button main" disabled={busy} onClick={() => void connect()}>
              {busy ? 'Connecting' : trouble ? 'Try again' : 'Connect'}
            </button>
          )}
        </>
      }
    >
      {!camera && !busy && (
        <>
          <ol className="steps">
            <li>On the camera press MENU, go to E6 and open the Bluetooth settings.</li>
            {mac && <li>If this Mac is in the list of paired devices, delete it there. Then remove the camera in System Settings, Bluetooth.</li>}
            <li>Choose Pairing, then Execute Pairing.</li>
            <li>Press Connect here, and accept the same code on both.</li>
          </ol>
          {mac && (
            <p className="faint">
              A Mac has to pair again every time: once it has paired, the camera no longer answers it. Send all the recipes you want in one go.
            </p>
          )}
          {demo && <p className="faint">With the demo running this connects to a made-up camera.</p>}
          {!demo && <p className="faint">This has been built from public research and not yet been tried with a real camera by its makers.</p>}
        </>
      )}
      {busy && !camera && (
        <div className="linking" role="status">
          <span className="corners searching" />
          <p>{says(stage)}</p>
          {stage?.stage === 'pairing' && stage.code && (
            <>
              <p className="code">{stage.code}</p>
              <p className="quiet">Is this the code on the camera?</p>
              <span className="pair">
                <button type="button" className="button" onClick={() => void call('slots.answer', { yes: false })}>No</button>
                <button type="button" className="button main" onClick={() => void call('slots.answer', { yes: true })}>Yes, the same</button>
              </span>
            </>
          )}
        </div>
      )}
      {camera && (
        <ul className="menu slots">
          {camera.slots.map((s) => (
            <li key={s.number}>
              <button type="button" aria-current={s.number === slot} disabled={busy} onClick={() => setSlot(s.number)}>
                <b>C{s.number}</b>
                <span className="grow">{s.name || 'No name'}</span>
                <span className="faint">{label(s)}</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      {trouble && <p className="warn" role="alert">{trouble}</p>}
    </Sheet>
  );
}
