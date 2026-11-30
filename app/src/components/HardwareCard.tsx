import type { ReactNode } from "react";
import type { SubResult } from "../lib/api";
import { fmtNumber } from "../lib/format";
import { shortName } from "../lib/metrics";

interface Props {
  icon: ReactNode;
  title: string;
  model: string;
  params: [string, string][];
  /** 次要说明,如"另有 1 块" */
  note?: string;
  /** 上次跑分里这一项的代表值 */
  last?: SubResult;
  error?: string;
}

export default function HardwareCard({ icon, title, model, params, note, last, error }: Props) {
  return (
    <section className="group relative flex min-w-0 flex-col rounded-md border border-ash-800 bg-ash-900 p-4 transition-colors hover:border-ash-700">
      <header className="mb-2 flex items-center gap-2 text-ash-400">
        <span className="h-4 w-4 shrink-0 text-ember/80">{icon}</span>
        <span className="text-[11px] tracking-[0.25em]">{title}</span>
        {last && (
          <span className="ml-auto min-w-0 truncate text-xs" title={`上次跑分 · ${last.name}`}>
            上次 · {shortName(last)}{" "}
            <span className="num text-[15px] font-semibold text-ember">{fmtNumber(last.value)}</span>{" "}
            <span className="text-ash-400">{last.unit}</span>
          </span>
        )}
      </header>
      <h3 className="selectable line-clamp-2 min-h-[2.6em] text-[15px] leading-[1.3] font-semibold" title={model}>
        {model}
      </h3>
      {error && <p className="mt-1 text-xs text-fail">读取失败:{error}</p>}
      <dl className="mt-3 grid grid-cols-2 gap-x-4 gap-y-2">
        {params.map(([k, v]) => (
          <div key={k} className="min-w-0">
            <dt className="text-[11px] text-ash-400">{k}</dt>
            <dd className="selectable num truncate text-[13px]" title={v}>
              {v}
            </dd>
          </div>
        ))}
      </dl>
      {note && <p className="mt-2 truncate text-xs text-ash-400">{note}</p>}
    </section>
  );
}

export function HardwareCardSkeleton() {
  return (
    <div className="rounded-md border border-ash-800 bg-ash-900 p-4">
      <div className="mb-3 h-3 w-16 rounded bg-ash-800" />
      <div className="h-4 w-4/5 rounded bg-ash-800" />
      <div className="mt-2 h-4 w-1/2 rounded bg-ash-800" />
      <div className="mt-4 grid grid-cols-2 gap-3">
        {[0, 1, 2, 3].map((i) => (
          <div key={i}>
            <div className="h-2.5 w-10 rounded bg-ash-800/70" />
            <div className="mt-1.5 h-3.5 w-20 rounded bg-ash-800" />
          </div>
        ))}
      </div>
    </div>
  );
}
