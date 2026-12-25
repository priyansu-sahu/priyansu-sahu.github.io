import { signed } from '../format';
import { Pick } from '../parts';
import type { Look, ParamInfo, Schema } from '../types';
import { baseOf, inUse } from './look';

/** A slider that reads like the camera's own scale: nine marks, zero in the
 *  middle, and a point under the value the camera ships with. */
function Gauge({ info, value, factory, onChange }: {
  info: ParamInfo;
  value: number;
  factory: number;
  onChange: (value: number) => void;
}) {
  const percent = info.kind === 'percent';
  return (
    <label className={`gauge${percent ? ' fine' : ''}${value === factory ? '' : ' moved'}`}>
      <span className="gauge-name">{info.label}</span>
      <span className="gauge-value">{percent ? `${signed(value)}%` : signed(value)}</span>
      <span className="scale">
        <input
          type="range"
          aria-label={info.label}
          min={info.min}
          max={info.max}
          step={percent ? 5 : 1}
          value={value}
          aria-valuetext={signed(value)}
          onChange={(e) => onChange(Number(e.target.value))}
          onDoubleClick={() => onChange(factory)}
        />
        {!percent && <i style={{ left: `calc(7px + (100% - 14px) * ${(factory - info.min) / (info.max - info.min)})` }} />}
      </span>
    </label>
  );
}

const presets = [[10, 70, 20], [40, 50, 10], [90, 20, -10], [120, -10, -10]] as const;

/** Every setting of a look, in the camera's order. */
export function Controls({ schema, look, onChange }: { schema: Schema; look: Look; onChange: (look: Look) => void }) {
  const base = baseOf(schema, look);
  const put = (values: Record<string, number>): void => onChange({ ...look, values: { ...look.values, ...values } });
  const v = (p: string): number => look.values[p] ?? 0;

  return (
    <div className="controls">
      {base.params.filter((p) => inUse(schema, look, p)).map((p) => {
        const info = schema.params[p]!;
        if (p === 'filter') {
          const preset = presets.findIndex(([r, g, b]) => v('filterRed') === r && v('filterGreen') === g && v('filterBlue') === b);
          const now = v('filter') === 0 ? 'off' : preset >= 0 ? String(preset) : null;
          return (
            <div key={p} className="choice">
              <span>{info.label}</span>
              <Pick
                label={info.label}
                value={now}
                options={[['off', 'Off'], ...presets.map((_, i) => [String(i), String(i + 1)] as const)]}
                onPick={(id) => {
                  if (id === 'off') return put({ filter: 0 });
                  const [filterRed, filterGreen, filterBlue] = presets[Number(id)]!;
                  put({ filter: 1, filterRed, filterGreen, filterBlue });
                }}
              />
            </div>
          );
        }
        if (info.kind === 'choice') {
          // Two Offs would be one too many: these start at the first that does
          // something.
          const from = p === 'toningBleach' || p === 'hdrLevel' ? 1 : 0;
          return (
            <div key={p} className="choice">
              <span>{info.label}</span>
              <Pick
                label={info.label}
                value={String(v(p))}
                options={info.choices!.map((c, i) => [String(i + info.min), c === 'Black & White' ? 'B&W' : c] as const).slice(from)}
                onPick={(id) => put({ [p]: Number(id) })}
              />
            </div>
          );
        }
        return <Gauge key={p} info={info} value={v(p)} factory={base.factory[p] ?? 0} onChange={(n) => put({ [p]: n })} />;
      })}
    </div>
  );
}

