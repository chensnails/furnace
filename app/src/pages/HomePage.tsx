import { useEffect, useState } from "react";
import type { BenchRecord, Category, GpuAdapter, HardwareInfo, SubResult, Volume } from "../lib/api";
import { CATEGORY_NAMES, api } from "../lib/api";
import {
  UNKNOWN,
  fmtBinary,
  fmtCoresThreads,
  fmtDate,
  fmtDecimal,
  fmtMhz,
  fmtMts,
  fmtNumber,
  fmtVram,
  mapOr,
  orUnknown,
} from "../lib/format";
import { headline } from "../lib/metrics";
import BenchOptionsPanel, { BENCH_ORDER, needBytes, type UiBenchOptions } from "../components/BenchOptionsPanel";
import HardwareCard, { HardwareCardSkeleton } from "../components/HardwareCard";
import { IconAlert, IconChevron, IconCpu, IconDisk, IconGpu, IconMemory } from "../components/Icons";

interface Props {
  info: HardwareInfo | null;
  infoError: string | null;
  onRetryInfo: () => void;
  latest: BenchRecord | null;
  opts: UiBenchOptions;
  setOpts: (o: UiBenchOptions) => void;
  onStart: () => void;
  onOpenResult: (r: BenchRecord) => void;
}

function errMsg(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

export default function HomePage(props: Props) {
  const { info, infoError, onRetryInfo, latest, opts, setOpts, onStart, onOpenResult } = props;
  const [showOpts, setShowOpts] = useState(false);
  const [disks, setDisks] = useState<Volume[] | null>(null);
  const [gpus, setGpus] = useState<GpuAdapter[] | null>(null);
  const [optError, setOptError] = useState<string | null>(null);
  const [checking, setChecking] = useState(false);
  const [notices, setNotices] = useState<string[] | null>(null);

  // 选项面板第一次展开时才读分区和显卡;不展开就用后端默认(系统盘、独显)
  useEffect(() => {
    if (!showOpts || disks != null) return;
    let alive = true;
    Promise.all([api.listDisks(), api.listGpus()])
      .then(([d, g]) => {
        if (!alive) return;
        setDisks(d);
        setGpus(g);
        const sys = d.find((v) => v.is_system) ?? d[0];
        const gpu = g.find((x) => x.discrete) ?? g[0];
        setOpts({
          ...opts,
          diskRoot: opts.diskRoot ?? sys?.root ?? null,
          gpuIndex: opts.gpuIndex ?? gpu?.index ?? null,
        });
      })
      .catch((e) => alive && setOptError(`读取分区和显卡失败:${errMsg(e)}`));
    return () => {
      alive = false;
    };
    // opts 只在读完时取一次默认值,不跟着变
  }, [showOpts, disks]);

  const selDisk = disks?.find((d) => d.root === opts.diskRoot);
  const diskShort = opts.categories.includes("disk") && selDisk != null && selDisk.free_bytes < needBytes(opts.sizeMb);
  const canStart = opts.categories.length > 0 && !diskShort && !checking;

  async function begin() {
    setChecking(true);
    try {
      const list = await api.precheck();
      if (list.length > 0) {
        setNotices(list);
        return;
      }
      onStart();
    } catch {
      // 检查本身失败不拦着跑分
      onStart();
    } finally {
      setChecking(false);
    }
  }

  const lastOf = (c: Category) => (latest ? headline(latest, c) : undefined);

  return (
    <div className="page-in mx-auto flex w-full max-w-[1120px] flex-col gap-5 px-6 pt-6 pb-4">
      {/* 首屏:开始跑分 */}
      <section className="relative overflow-hidden rounded-md border border-ash-800 bg-ash-900 px-6 py-5">
        <div
          className="pointer-events-none absolute inset-x-0 bottom-0 h-px"
          style={{ background: "linear-gradient(90deg, transparent, #96240c 20%, #ff6a1a 55%, #ffaa40 80%, transparent)" }}
        />
        <div
          className="pointer-events-none absolute inset-0"
          style={{ background: "radial-gradient(60% 120% at 18% 130%, rgba(255,106,26,0.14), transparent 70%)" }}
        />
        <div className="relative flex items-stretch gap-6">
          <div className="min-w-0 flex-1">
            <h1 className="text-[22px] font-semibold tracking-wide">测一测这台电脑的性能</h1>
            <p className="mt-1 text-ash-400">
              依次测试{opts.categories.length > 0 ? opts.categories.map((c) => CATEGORY_NAMES[c]).join("、") : "所选项目"}
              ,全部跑完约 3~5 分钟。跑分时别操作电脑,结果更准。
            </p>
            <div className="mt-4 flex flex-wrap items-center gap-3">
              <button
                className="btn-forge flex h-12 items-center gap-3 rounded-md px-7 text-[17px] font-bold tracking-[0.2em]"
                disabled={!canStart}
                onClick={begin}
              >
                {checking ? "检查中…" : "开始跑分"}
              </button>
              <button
                className="flex h-12 items-center gap-1.5 rounded-md border border-ash-700 px-4 text-ash-400 transition-colors hover:border-ash-600 hover:text-ink"
                onClick={() => setShowOpts((v) => !v)}
                aria-expanded={showOpts}
              >
                跑分选项
                <IconChevron className={`h-4 w-4 transition-transform ${showOpts ? "rotate-90" : ""}`} />
              </button>
              {diskShort && <span className="text-xs text-fail">所选分区剩余空间不够放测试文件</span>}
            </div>
          </div>

          {/* 上次跑分:日期 + 各项代表值 */}
          <div className="flex w-[240px] shrink-0 flex-col justify-center border-l border-ash-800 pl-6">
            <div className="text-[11px] tracking-[0.25em] text-ash-400">上次跑分</div>
            {latest ? (
              <>
                <div className="num mt-0.5 text-[15px]">{fmtDate(latest.started_at)}</div>
                <dl className="mt-2 flex flex-col gap-1">
                  {BENCH_ORDER.map((c) => {
                    const s = headline(latest, c);
                    return (
                      <div key={c} className="flex items-baseline gap-2" title={s?.name}>
                        <dt className="w-12 shrink-0 text-xs text-ash-400">{CATEGORY_NAMES[c]}</dt>
                        <dd className="num min-w-0 truncate">
                          {s ? (
                            <>
                              <span className="font-semibold text-ember">{fmtNumber(s.value)}</span>{" "}
                              <span className="text-xs text-ash-400">{s.unit}</span>
                            </>
                          ) : (
                            <span className="text-xs text-ash-600">没测</span>
                          )}
                        </dd>
                      </div>
                    );
                  })}
                </dl>
                <button
                  className="mt-2 self-start text-xs text-ember hover:text-heat-3"
                  onClick={() => onOpenResult(latest)}
                >
                  查看结果 →
                </button>
              </>
            ) : (
              <div className="mt-1 text-ash-400">还没有跑分记录</div>
            )}
          </div>
        </div>

        {notices && (
          <div className="relative mt-4 rounded border border-warn/40 bg-warn/5 px-4 py-3">
            <div className="flex items-start gap-2">
              <IconAlert className="mt-0.5 h-4 w-4 shrink-0 text-warn" />
              <ul className="min-w-0 flex-1 space-y-1">
                {notices.map((n) => (
                  <li key={n}>{n}</li>
                ))}
              </ul>
            </div>
            <div className="mt-3 flex gap-2 pl-6">
              <button
                className="rounded bg-ember px-3 py-1 text-xs font-semibold text-ash-950 hover:brightness-110"
                onClick={() => {
                  setNotices(null);
                  onStart();
                }}
              >
                仍然开始
              </button>
              <button
                className="rounded border border-ash-600 px-3 py-1 text-xs text-ash-400 hover:text-ink"
                onClick={() => setNotices(null)}
              >
                先不跑
              </button>
            </div>
          </div>
        )}

        {showOpts && (
          <div className="relative mt-5">
            <BenchOptionsPanel value={opts} onChange={setOpts} disks={disks} gpus={gpus} loadError={optError} />
          </div>
        )}
      </section>

      {/* 四张配置卡 */}
      {infoError && !info && (
        <div className="flex items-center gap-3 rounded-md border border-fail/40 bg-fail/5 px-4 py-3">
          <IconAlert className="h-4 w-4 shrink-0 text-fail" />
          <span className="min-w-0 flex-1">读取配置失败:{infoError}</span>
          <button className="text-xs text-ember hover:text-heat-3" onClick={onRetryInfo}>
            重新读取
          </button>
        </div>
      )}
      <div className="grid grid-cols-2 gap-4">
        {info ? (
          <Cards info={info} lastOf={lastOf} />
        ) : (
          !infoError && [0, 1, 2, 3].map((i) => <HardwareCardSkeleton key={i} />)
        )}
      </div>
    </div>
  );
}

function Cards({ info, lastOf }: { info: HardwareInfo; lastOf: (c: Category) => SubResult | undefined }) {
  const err = (s: string) => info.errors.find((e) => e.section === s || e.section === "全部")?.message;
  const cpu = info.cpu;
  const mem = info.memory;
  const firstMod = mem?.modules[0];
  const [gpu, ...otherGpus] = info.gpus;
  // 系统盘排第一
  const disks = [...info.disks].sort((a, b) => Number(b.letters.includes("C:")) - Number(a.letters.includes("C:")));
  const [disk, ...otherDisks] = disks;

  const modSizes = mem?.modules.map((m) => m.capacity_bytes);
  const sameSize = modSizes && modSizes.length > 0 && modSizes.every((s) => s != null && s === modSizes[0]);
  const modText =
    mem && mem.modules.length > 0
      ? sameSize
        ? `${mem.modules.length} × ${fmtBinary(modSizes[0]!)}`
        : `${mem.modules.length} 条`
      : UNKNOWN;

  return (
    <>
      <HardwareCard
        icon={<IconCpu />}
        title="处理器"
        model={orUnknown(cpu?.name)}
        error={err("处理器")}
        last={lastOf("cpu")}
        params={[
          ["核心 / 线程", orUnknown(cpu ? fmtCoresThreads(cpu.cores, cpu.threads) : null)],
          ["最大频率", orUnknown(mapOr(cpu?.max_mhz, fmtMhz))],
          ["基础频率", orUnknown(mapOr(cpu?.base_mhz, fmtMhz))],
          ["插槽", orUnknown(cpu?.socket)],
        ]}
      />
      <HardwareCard
        icon={<IconGpu />}
        title="显卡"
        model={orUnknown(gpu?.name)}
        error={err("显卡")}
        last={lastOf("gpu")}
        params={[
          ["显存", orUnknown(mapOr(gpu?.vram_bytes, fmtVram))],
          ["厂商", orUnknown(gpu?.vendor)],
          ["驱动版本", orUnknown(gpu?.driver_version)],
          ["驱动日期", orUnknown(gpu?.driver_date)],
        ]}
        note={otherGpus.length > 0 ? `另有:${otherGpus.map((g) => orUnknown(g.name)).join("、")}` : undefined}
      />
      <HardwareCard
        icon={<IconMemory />}
        title="内存"
        model={
          mem?.total_bytes != null
            ? `${fmtBinary(mem.total_bytes)}${firstMod?.kind ? ` ${firstMod.kind}` : ""}`
            : UNKNOWN
        }
        error={err("内存")}
        last={lastOf("memory")}
        params={[
          ["通道", orUnknown(mapOr(mem?.channels, (c) => `${c}(推测)`))],
          ["条数", modText],
          ["运行速率", orUnknown(mapOr(firstMod?.configured_mts, fmtMts))],
          ["标称速率", orUnknown(mapOr(firstMod?.rated_mts, fmtMts))],
        ]}
      />
      <HardwareCard
        icon={<IconDisk />}
        title="硬盘"
        model={orUnknown(disk?.model)}
        error={err("硬盘")}
        last={lastOf("disk")}
        params={[
          ["容量", orUnknown(mapOr(disk?.size_bytes, fmtDecimal))],
          ["类型", orUnknown(disk?.media)],
          ["接口", orUnknown(disk?.bus)],
          ["分区", disk && disk.letters.length > 0 ? disk.letters.join(" ") : UNKNOWN],
        ]}
        note={
          otherDisks.length > 0
            ? `另有 ${otherDisks.length} 块:${otherDisks
                .map((d) => `${orUnknown(d.model)} ${d.size_bytes != null ? fmtDecimal(d.size_bytes) : ""}`.trim())
                .join("、")}`
            : undefined
        }
      />
    </>
  );
}
