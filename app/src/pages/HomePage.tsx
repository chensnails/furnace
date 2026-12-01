import { useEffect, useState, type Dispatch, type SetStateAction } from "react";
import type { BenchRecord, GpuAdapter, HardwareInfo, UploadStatus, Volume } from "../lib/api";
import { CATEGORY_NAMES, api } from "../lib/api";
import { errText, fmtDate, fmtNumber } from "../lib/format";
import { BENCH_ORDER, headline } from "../lib/metrics";
import BenchOptionsPanel, { needBytes, type UiBenchOptions } from "../components/BenchOptionsPanel";
import ConfigSheet, { ConfigSheetSkeleton } from "../components/ConfigSheet";
import UploadStatusCard from "../components/UploadStatusCard";
import { IconAlert, IconChevron, IconSerial } from "../components/Icons";

interface Props {
  info: HardwareInfo | null;
  infoError: string | null;
  onRetryInfo: () => void;
  latest: BenchRecord | null;
  opts: UiBenchOptions;
  setOpts: Dispatch<SetStateAction<UiBenchOptions>>;
  onStart: () => void;
  onOpenResult: (r: BenchRecord) => void;
  onOpenDetail: () => void;
  onOpenSerials: () => void;
  uploadStatus: UploadStatus | null;
  onUpload: () => void;
}

export default function HomePage(props: Props) {
  const { info, infoError, onRetryInfo, latest, opts, setOpts, onStart, onOpenResult, onOpenDetail, onOpenSerials, uploadStatus, onUpload } = props;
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
        // 函数式更新:读取期间用户改过的选项不能被冲掉,只补还没选的分区和显卡
        setOpts((o) => ({
          ...o,
          diskRoot: o.diskRoot ?? sys?.root ?? null,
          gpuIndex: o.gpuIndex ?? gpu?.index ?? null,
        }));
      })
      .catch((e) => alive && setOptError(`读取分区和显卡失败:${errText(e)}`));
    return () => {
      alive = false;
    };
  }, [showOpts, disks, setOpts]);

  const selDisk = disks?.find((d) => d.root === opts.diskRoot);
  const diskShort = opts.categories.includes("disk") && selDisk != null && selDisk.free_bytes < needBytes(opts.sizeMb);
  const ready = opts.categories.length > 0 && !diskShort;
  const canStart = ready && !checking;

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

  return (
    <div className="page-in mx-auto flex w-full max-w-[1120px] flex-col gap-3 px-6 pt-4 pb-4">
      {/* 跑分条:一行放下按钮、选项和上次跑分 */}
      <section className="relative overflow-hidden rounded-md border border-ash-800 bg-ash-900 px-4 py-3">
        <div
          className="pointer-events-none absolute inset-0"
          style={{ background: "radial-gradient(40% 160% at 0% 100%, rgba(255,106,26,0.12), transparent 70%)" }}
        />
        <div className="relative flex items-center gap-3">
          <button
            className="btn-forge flex h-10 shrink-0 items-center rounded-md px-6 text-[16px] font-bold tracking-[0.15em]"
            disabled={!canStart}
            onClick={begin}
            title="依次测试处理器、内存、硬盘、显卡,约 3~5 分钟"
          >
            {checking ? "检查中…" : "开始跑分"}
          </button>
          <button
            className="flex h-10 shrink-0 items-center gap-1 rounded-md border border-ash-700 px-3 text-[13px] text-ash-400 transition-colors hover:border-ember hover:text-ember"
            onClick={() => setShowOpts((v) => !v)}
            aria-expanded={showOpts}
          >
            跑分选项
            <IconChevron className={`h-4 w-4 transition-transform ${showOpts ? "rotate-90" : ""}`} />
          </button>

          <div className="mx-1 h-9 w-px shrink-0 bg-ash-800" />

          <div className="min-w-0 flex-1">
            {latest ? (
              <>
                <div className="flex items-baseline gap-2 text-[13px]">
                  <span className="text-ash-400">上次跑分</span>
                  <span className="num text-ink">{fmtDate(latest.started_at)}</span>
                  <button className="ml-auto shrink-0 text-ember hover:text-heat-3" onClick={() => onOpenResult(latest)}>
                    查看结果 →
                  </button>
                </div>
                <div className="mt-0.5 flex flex-wrap gap-x-4 text-[13px]">
                  {BENCH_ORDER.map((c) => {
                    const s = headline(latest, c);
                    return (
                      <span key={c} className="whitespace-nowrap" title={s?.name}>
                        <span className="text-hint">{CATEGORY_NAMES[c]} </span>
                        {s ? (
                          <>
                            <span className="num font-semibold text-ember">{fmtNumber(s.value)}</span>
                            <span className="num text-ash-400"> {s.unit}</span>
                          </>
                        ) : (
                          <span className="text-hint">没测</span>
                        )}
                      </span>
                    );
                  })}
                </div>
              </>
            ) : (
              <div className="text-[13px] text-ash-400">
                还没有跑分记录。依次测试处理器、内存、硬盘、显卡,约 3~5 分钟,跑的时候别操作电脑。
              </div>
            )}
          </div>
        </div>

        {diskShort && <p className="relative mt-2 text-[13px] text-fail">所选分区剩余空间不够放测试文件</p>}

        {notices && (
          <div className="relative mt-3 rounded border border-warn/40 bg-warn/5 px-4 py-3">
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
                className="rounded bg-ember px-3 py-1 text-[13px] font-semibold text-ash-950 hover:brightness-110 disabled:cursor-not-allowed disabled:opacity-50"
                disabled={!ready}
                onClick={() => {
                  setNotices(null);
                  onStart();
                }}
              >
                仍然开始
              </button>
              <button
                className="rounded border border-ash-700 px-3 py-1 text-[13px] text-ash-400 hover:border-ash-400 hover:text-ink"
                onClick={() => setNotices(null)}
              >
                先不跑
              </button>
            </div>
          </div>
        )}

        {/* 跑分前检查那半秒里锁住选项:检查完开始的就是点"开始跑分"时看到的选项 */}
        {showOpts && (
          <div
            className={`relative mt-3 transition-opacity ${checking ? "pointer-events-none opacity-60" : ""}`}
            inert={checking}
          >
            <BenchOptionsPanel value={opts} onChange={setOpts} disks={disks} gpus={gpus} loadError={optError} />
          </div>
        )}
      </section>

      <button
        onClick={onOpenSerials}
        className="flex items-center gap-2.5 rounded-md border border-ash-800 bg-ash-900 px-4 py-2.5 text-left transition-colors hover:border-ember"
      >
        <IconSerial className="h-4 w-4 shrink-0 text-ember" />
        <span className="min-w-0 flex-1 text-[13px] text-ash-400">
          序列码采集已默认开启；配置收集端后会随普通配置一起上传，不进入跑分记录和分享图。
        </span>
        <span className="shrink-0 text-[13px] text-ember">查看序列码 →</span>
      </button>
      <UploadStatusCard status={uploadStatus} onUpload={onUpload} />

      {/* 配置单 */}
      {infoError && !info && (
        <div className="flex items-center gap-3 rounded-md border border-fail/40 bg-fail/5 px-4 py-3">
          <IconAlert className="h-4 w-4 shrink-0 text-fail" />
          <span className="min-w-0 flex-1">读取配置失败:{infoError}</span>
          <button className="text-[13px] text-ember hover:text-heat-3" onClick={onRetryInfo}>
            重新读取
          </button>
        </div>
      )}
      {info ? <ConfigSheet info={info} onOpenDetail={onOpenDetail} /> : !infoError && <ConfigSheetSkeleton />}
    </div>
  );
}
