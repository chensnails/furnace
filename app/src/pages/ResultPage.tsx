import { useState } from "react";
import type { BenchRecord } from "../lib/api";
import { api } from "../lib/api";
import { UNKNOWN, fmtDate, fmtDuration, fmtScore } from "../lib/format";
import { barMax, scoreHeat } from "../lib/heat";
import { renderShareImage } from "../lib/shareImage";
import HeatScale from "../components/HeatScale";
import CategoryBlock from "../components/CategoryBlock";
import { IconAlert, IconArrowLeft, IconFile, IconImage } from "../components/Icons";
import { useToast } from "../components/Toast";

interface Props {
  record: BenchRecord;
  back?: { label: string; onClick: () => void };
}

export default function ResultPage({ record, back }: Props) {
  const toast = useToast();
  const [busy, setBusy] = useState<"png" | "json" | null>(null);
  const max = barMax(record.categories.map((c) => c.score));
  const duration = fmtDuration(record.started_at, record.finished_at);

  async function exportFile(kind: "png" | "json") {
    setBusy(kind);
    try {
      const path =
        kind === "png" ? await api.exportPng(record.id, renderShareImage(record)) : await api.exportJson(record.id);
      toast({
        text: kind === "png" ? "分享图已保存到下载文件夹" : "JSON 已导出到下载文件夹",
        sub: path,
        action: {
          label: "在文件夹中显示",
          onClick: () => {
            api.revealPath(path).catch((e) => toast({ text: `打开文件夹失败:${String(e)}`, tone: "error" }));
          },
        },
      });
    } catch (e) {
      toast({ text: `${kind === "png" ? "保存分享图" : "导出 JSON"}失败:${String(e)}`, tone: "error" });
    } finally {
      setBusy(null);
    }
  }

  const m = record.machine;
  const machine: [string, string | null][] = [
    ["处理器", m.cpu],
    ["显卡", m.gpu],
    ["内存", m.memory],
    ["硬盘", m.disk],
    ["系统", m.os],
  ];

  return (
    <div className="page-in mx-auto flex w-full max-w-[1120px] flex-col gap-5 px-6 pt-5 pb-4">
      {back && (
        <button
          className="flex items-center gap-1.5 self-start text-xs text-ash-400 hover:text-ink"
          onClick={back.onClick}
        >
          <IconArrowLeft className="h-3.5 w-3.5" />
          {back.label}
        </button>
      )}

      {/* 总分 */}
      <section className="relative flex items-end gap-6 overflow-hidden rounded-md border border-ash-800 bg-ash-900 px-6 py-5">
        <div
          className="pointer-events-none absolute inset-0"
          style={{
            background: `radial-gradient(50% 140% at 12% 120%, color-mix(in srgb, ${
              record.total != null ? scoreHeat(record.total) : "#3a302b"
            } 22%, transparent), transparent 70%)`,
          }}
        />
        <div className="relative min-w-0 flex-1">
          <div className="text-[11px] tracking-[0.25em] text-ash-400">总分</div>
          {record.total != null ? (
            <>
              <div className="flex flex-wrap items-baseline gap-x-4">
                <div
                  className="num text-[84px] leading-[0.95] font-semibold tracking-tight"
                  style={{ color: scoreHeat(record.total) }}
                >
                  {fmtScore(record.total)}
                </div>
                {record.partial && <div className="text-warn">有大项被跳过,按其余大项计算</div>}
              </div>
              <div className="mt-2 max-w-[340px]">
                <HeatScale score={record.total} />
              </div>
            </>
          ) : (
            <div className="py-3">
              <div className="text-[26px] font-semibold">只跑了部分项目,不计总分</div>
              <div className="mt-1 text-ash-400">四个大项都跑完才算总分,下面是各项单独的分数</div>
            </div>
          )}
          <div className="num mt-2 flex flex-wrap gap-x-4 gap-y-1 text-xs text-ash-400">
            <span>{fmtDate(record.started_at)}</span>
            {duration && <span>用时 {duration}</span>}
            <span>评分版本 {record.score_version}</span>
            <span>炉大师 {record.app_version}</span>
          </div>
        </div>
        <div className="relative flex shrink-0 flex-col gap-2">
          <button
            className="btn-forge flex items-center justify-center gap-2 rounded-md px-5 py-2.5 font-semibold"
            onClick={() => exportFile("png")}
            disabled={busy != null}
          >
            <IconImage className="h-4 w-4" />
            {busy === "png" ? "正在保存…" : "保存分享图"}
          </button>
          <button
            className="flex items-center justify-center gap-2 rounded-md border border-ash-700 px-5 py-2 text-ash-400 transition-colors hover:border-ash-600 hover:text-ink disabled:opacity-50"
            onClick={() => exportFile("json")}
            disabled={busy != null}
          >
            <IconFile className="h-4 w-4" />
            {busy === "json" ? "正在导出…" : "导出 JSON"}
          </button>
        </div>
      </section>

      {record.warnings.length > 0 && (
        <div className="flex items-start gap-2 rounded border border-warn/40 bg-warn/5 px-4 py-2.5">
          <IconAlert className="mt-0.5 h-4 w-4 shrink-0 text-warn" />
          <div className="min-w-0">
            <div className="text-xs text-ash-400">跑分时的提示</div>
            <ul>
              {record.warnings.map((w) => (
                <li key={w}>{w}</li>
              ))}
            </ul>
          </div>
        </div>
      )}

      {/* 大项 */}
      <section>
        <div className="mb-2 flex flex-wrap items-baseline gap-x-3">
          <h2 className="font-semibold">各项分数</h2>
          <span className="text-xs text-ash-400">
            参考机每个子项 = 1000 分(条上的竖线),分数越高越好。点开看原始数据。
          </span>
        </div>
        <div className="flex flex-col gap-2">
          {record.categories.map((c) => (
            <CategoryBlock key={c.category} result={c} max={max} />
          ))}
        </div>
      </section>

      {/* 配置摘要 */}
      <section className="rounded-md border border-ash-800 px-4 py-3">
        <div className="mb-2 text-[11px] tracking-[0.25em] text-ash-400">测试时的配置</div>
        <dl className="grid grid-cols-2 gap-x-6 gap-y-1.5">
          {machine.map(([k, v]) => (
            <div key={k} className="flex min-w-0 gap-3">
              <dt className="w-12 shrink-0 text-ash-400">{k}</dt>
              <dd className="selectable min-w-0 truncate" title={v ?? ""}>
                {v || UNKNOWN}
              </dd>
            </div>
          ))}
        </dl>
      </section>
    </div>
  );
}
