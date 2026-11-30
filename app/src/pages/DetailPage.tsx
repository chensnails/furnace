import { useMemo, useState } from "react";
import type { HardwareInfo } from "../lib/api";
import { api } from "../lib/api";
import { copyText } from "../lib/clipboard";
import { buildSections, rowCopyText, type Row, type SectionKey } from "../lib/hardwareRows";
import { IconAlert, IconCheck, IconCopy } from "../components/Icons";
import { useToast } from "../components/Toast";

interface Props {
  info: HardwareInfo | null;
  infoError: string | null;
  onRetryInfo: () => void;
}

export default function DetailPage({ info, infoError, onRetryInfo }: Props) {
  const toast = useToast();
  const sections = useMemo(() => (info ? buildSections(info) : []), [info]);
  const [active, setActive] = useState<SectionKey>("cpu");
  const [copiedAll, setCopiedAll] = useState(false);
  const sec = sections.find((s) => s.key === active);

  async function copyAll() {
    if (!info) return;
    try {
      const text = await api.hardwareText(info);
      if (await copyText(text)) {
        setCopiedAll(true);
        window.setTimeout(() => setCopiedAll(false), 1500);
        toast({ text: "已复制全部配置,可以直接粘贴" });
      } else {
        toast({ text: "复制失败,剪贴板不可用", tone: "error" });
      }
    } catch (e) {
      toast({ text: `生成配置单失败:${String(e)}`, tone: "error" });
    }
  }

  if (!info) {
    return (
      <div className="page-in flex h-full items-center justify-center text-ash-400">
        {infoError ? (
          <div className="flex items-center gap-3">
            <span>读取配置失败:{infoError}</span>
            <button className="text-ember hover:text-heat-3" onClick={onRetryInfo}>
              重新读取
            </button>
          </div>
        ) : (
          "正在读取配置…"
        )}
      </div>
    );
  }

  return (
    <div className="page-in mx-auto flex h-full w-full max-w-[1120px] min-h-0 gap-6 px-6 pt-5 pb-3">
      {/* 分类 */}
      <nav className="flex w-[148px] shrink-0 flex-col gap-0.5" aria-label="配置分类">
        {sections.map((s) => {
          const on = s.key === active;
          return (
            <button
              key={s.key}
              onClick={() => setActive(s.key)}
              aria-current={on ? "true" : undefined}
              className={`relative flex items-center rounded px-3 py-2 text-left transition-colors ${
                on ? "bg-ash-850 text-ink" : "text-ash-400 hover:bg-ash-900 hover:text-ink"
              }`}
            >
              <span
                className={`absolute top-2 bottom-2 left-0 w-[2px] rounded ${on ? "bg-ember" : "bg-transparent"}`}
              />
              {s.title}
              {s.errors.length > 0 && <span className="ml-auto h-1.5 w-1.5 rounded-full bg-fail" title="读取失败" />}
              {s.groups.length > 1 && s.errors.length === 0 && (
                <span className="num ml-auto text-xs text-ash-600">{countOf(s.key, s.groups.length)}</span>
              )}
            </button>
          );
        })}
        <div className="mt-auto pt-4 text-[11px] leading-relaxed text-ash-600">
          采集于 <span className="num">{info.collected_at}</span>
          <br />
          用时 <span className="num">{info.elapsed_ms}</span> ms
        </div>
      </nav>

      {/* 表格 */}
      <div className="flex min-w-0 flex-1 flex-col">
        <div className="mb-3 flex items-center gap-3">
          <h2 className="text-[18px] font-semibold">{sec?.title}</h2>
          <button
            onClick={copyAll}
            className="ml-auto flex items-center gap-1.5 rounded border border-ash-700 px-3 py-1.5 text-xs transition-colors hover:border-ember hover:text-ember"
          >
            {copiedAll ? <IconCheck className="h-3.5 w-3.5" /> : <IconCopy className="h-3.5 w-3.5" />}
            {copiedAll ? "已复制" : "一键复制全部配置"}
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto pr-1">
          {sec && sec.errors.length > 0 && (
            <div className="mb-3 flex items-start gap-2 rounded border border-fail/40 bg-fail/5 px-3 py-2 text-[13px]">
              <IconAlert className="mt-0.5 h-4 w-4 shrink-0 text-fail" />
              <div className="min-w-0">
                {sec.errors.map((e) => (
                  <div key={e}>读取失败:{e}</div>
                ))}
              </div>
            </div>
          )}
          {sec?.empty && (
            <div className="rounded border border-ash-800 bg-ash-900 px-4 py-6 text-center text-ash-400">
              {sec.empty}
            </div>
          )}
          {sec?.groups.map((g, gi) => (
            <div key={gi} className="mb-4">
              {g.title && (
                <div className="mb-1 flex items-center gap-2 px-1">
                  <span className="min-w-0 truncate font-semibold text-heat-3">{g.title}</span>
                  {g.badge && (
                    <span className="num shrink-0 rounded border border-ember/40 px-1.5 text-[11px] text-ember">
                      {g.badge}
                    </span>
                  )}
                </div>
              )}
              <div className="overflow-hidden rounded border border-ash-800">
                {g.rows.map((r, ri) => (
                  <InfoRow key={r.label + ri} row={r} odd={ri % 2 === 1} />
                ))}
              </div>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}

/** 内存分组里第一组是总览,不算条数 */
function countOf(key: SectionKey, groups: number): number {
  return key === "memory" ? groups - 1 : groups;
}

function InfoRow({ row, odd }: { row: Row; odd: boolean }) {
  const [copied, setCopied] = useState(false);
  const lines = row.value.split("\n");
  async function copy() {
    if (await copyText(rowCopyText(row))) {
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1200);
    }
  }
  return (
    <div
      className={`group grid grid-cols-[112px_minmax(0,1fr)_auto] items-start gap-3 px-3 py-2 ${
        odd ? "bg-ash-900" : "bg-ash-950/60"
      }`}
    >
      <div className="pt-px text-ash-400">{row.label}</div>
      <div className={`selectable min-w-0 break-words ${row.value === "未知" ? "text-ash-600" : ""}`}>
        {lines.map((l, i) => (
          <div key={i}>{l}</div>
        ))}
      </div>
      <button
        onClick={copy}
        aria-label={`复制${row.label}`}
        className={`flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] transition-colors ${
          copied ? "text-rise" : "text-ash-600 group-hover:text-ash-400 hover:text-ember!"
        }`}
      >
        {copied ? <IconCheck className="h-3.5 w-3.5" /> : <IconCopy className="h-3.5 w-3.5" />}
        {copied ? "已复制" : "复制"}
      </button>
    </div>
  );
}
