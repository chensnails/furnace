import type { Category, GpuAdapter, Volume } from "../lib/api";
import { CATEGORY_NAMES } from "../lib/api";
import { fmtDecimal } from "../lib/format";
import { IconCheck } from "./Icons";

export interface UiBenchOptions {
  categories: Category[];
  diskRoot: string | null;
  sizeMb: number;
  gpuIndex: number | null;
}

/** 跑分顺序固定:处理器 → 内存 → 硬盘 → 显卡 */
export const BENCH_ORDER: Category[] = ["cpu", "memory", "disk", "gpu"];

export const SIZES = [
  { mb: 256, label: "256 MB" },
  { mb: 1024, label: "1 GB" },
  { mb: 4096, label: "4 GB" },
];

/** 测试文件要的空间,多留一成余量 */
export function needBytes(sizeMb: number): number {
  return sizeMb * 1024 * 1024 * 1.1;
}

interface Props {
  value: UiBenchOptions;
  onChange: (v: UiBenchOptions) => void;
  disks: Volume[] | null;
  gpus: GpuAdapter[] | null;
  loadError: string | null;
}

function Label({ children }: { children: string }) {
  return <div className="mb-2 text-[11px] tracking-[0.2em] text-ash-400">{children}</div>;
}

export default function BenchOptionsPanel({ value, onChange, disks, gpus, loadError }: Props) {
  const has = (c: Category) => value.categories.includes(c);
  const toggle = (c: Category) => {
    const next = has(c) ? value.categories.filter((x) => x !== c) : [...value.categories, c];
    onChange({ ...value, categories: BENCH_ORDER.filter((x) => next.includes(x)) });
  };
  const showGpu = has("gpu") && gpus != null && gpus.length > 1;

  return (
    <div className="grid grid-cols-[minmax(0,0.8fr)_minmax(0,1.3fr)] gap-x-8 gap-y-5 border-t border-ash-800 pt-5 min-[1040px]:grid-cols-[minmax(0,0.7fr)_minmax(0,1.3fr)_minmax(0,1fr)]">
      <div>
        <Label>测试项目</Label>
        <div className="grid grid-cols-2 gap-2">
          {BENCH_ORDER.map((c) => {
            const on = has(c);
            return (
              <button
                key={c}
                onClick={() => toggle(c)}
                aria-pressed={on}
                className={`flex items-center gap-2 rounded border px-2.5 py-1.5 text-left transition-colors ${
                  on ? "border-ember/60 bg-ember/10 text-ink" : "border-ash-700 text-ash-400 hover:border-ash-600"
                }`}
              >
                <span
                  className={`flex h-3.5 w-3.5 shrink-0 items-center justify-center rounded-[3px] border ${
                    on ? "border-ember bg-ember text-ash-950" : "border-ash-600"
                  }`}
                >
                  {on && <IconCheck className="h-3 w-3" />}
                </span>
                {CATEGORY_NAMES[c]}
              </button>
            );
          })}
        </div>
        {value.categories.length === 0 && <p className="mt-2 text-xs text-warn">至少选一项</p>}
      </div>

      <div className={has("disk") ? "" : "pointer-events-none opacity-40"}>
        <Label>硬盘测试</Label>
        {loadError && <p className="text-xs text-fail">{loadError}</p>}
        {disks == null && !loadError && <p className="text-xs text-ash-400">正在读取分区…</p>}
        {disks != null && (
          <div className="flex max-h-[132px] flex-col gap-1 overflow-y-auto pr-1">
            {disks.map((d) => {
              const on = value.diskRoot === d.root;
              const short = d.free_bytes < needBytes(value.sizeMb);
              return (
                <button
                  key={d.root}
                  onClick={() => onChange({ ...value, diskRoot: d.root })}
                  aria-pressed={on}
                  className={`flex min-w-0 items-center gap-2 rounded border px-2.5 py-1.5 text-left transition-colors ${
                    on ? "border-ember/60 bg-ember/10" : "border-ash-700 hover:border-ash-600"
                  }`}
                >
                  <span
                    className={`h-3 w-3 shrink-0 rounded-full border ${on ? "border-ember bg-ember" : "border-ash-600"}`}
                  />
                  <span className="num shrink-0 font-semibold">{d.root.replace(/\\$/, "")}</span>
                  <span className="min-w-0 truncate text-ash-400">
                    {d.label ?? ""}
                    {d.is_system ? " · 系统盘" : ""}
                  </span>
                  <span className={`num ml-auto shrink-0 text-xs ${short ? "text-fail" : "text-ash-400"}`}>
                    剩余 {fmtDecimal(d.free_bytes)} / {fmtDecimal(d.total_bytes)}
                  </span>
                </button>
              );
            })}
          </div>
        )}
        <div className="mt-3 flex items-center gap-3">
          <span className="shrink-0 text-xs text-ash-400">测试文件</span>
          <div className="flex overflow-hidden rounded border border-ash-700">
            {SIZES.map((s) => (
              <button
                key={s.mb}
                onClick={() => onChange({ ...value, sizeMb: s.mb })}
                aria-pressed={value.sizeMb === s.mb}
                className={`num px-3 py-1 text-xs transition-colors ${
                  value.sizeMb === s.mb ? "bg-ember text-ash-950" : "text-ash-400 hover:text-ink"
                }`}
              >
                {s.label}
              </button>
            ))}
          </div>
        </div>
      </div>

      {showGpu && (
        <div>
          <Label>显卡</Label>
          <div className="flex flex-col gap-1">
            {gpus.map((g) => {
              const on = value.gpuIndex === g.index;
              return (
                <button
                  key={g.index}
                  onClick={() => onChange({ ...value, gpuIndex: g.index })}
                  aria-pressed={on}
                  className={`flex min-w-0 items-center gap-2 rounded border px-2.5 py-1.5 text-left transition-colors ${
                    on ? "border-ember/60 bg-ember/10" : "border-ash-700 hover:border-ash-600"
                  }`}
                >
                  <span
                    className={`h-3 w-3 shrink-0 rounded-full border ${on ? "border-ember bg-ember" : "border-ash-600"}`}
                  />
                  <span className="min-w-0 truncate" title={g.name}>
                    {g.name}
                  </span>
                  <span className="ml-auto shrink-0 text-xs text-ash-400">{g.kind}</span>
                </button>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
}
