import { useState } from "react";
import type { CategoryResult } from "../lib/api";
import { CATEGORY_NAMES } from "../lib/api";
import { UNKNOWN, fmtNumber } from "../lib/format";
import { betterText, isPartial } from "../lib/metrics";
import { IconChevron } from "./Icons";

/** 结果页的一个大项:醒目地列出各子项实测值,展开看 3 轮数据和测试说明 */
export default function CategoryBlock({ result }: { result: CategoryResult }) {
  const [open, setOpen] = useState(false);
  const hasData = result.subtests.length > 0;
  // 中途跳过:列已测完的子项,底下写明跳过原因
  const partial = isPartial(result);

  return (
    <section className="flex min-w-0 flex-col rounded-md border border-ash-800 bg-ash-900">
      <header className="flex items-center gap-3 border-b border-ash-800 px-4 py-2.5">
        <span className="h-4 w-[3px] shrink-0 rounded bg-ember" />
        <h3 className="text-[15px] font-semibold">{CATEGORY_NAMES[result.category]}</h3>
        {partial && <span className="shrink-0 rounded border border-warn/50 px-1.5 text-xs text-warn">部分完成</span>}
        {hasData && (
          <button
            className="ml-auto flex items-center gap-1 text-xs text-ash-400 hover:text-ink"
            onClick={() => setOpen((v) => !v)}
            aria-expanded={open}
          >
            {open ? "收起" : "3 轮数据"}
            <IconChevron className={`h-3.5 w-3.5 transition-transform ${open ? "rotate-90" : ""}`} />
          </button>
        )}
      </header>

      {!hasData ? (
        <div className="px-4 py-5 text-ash-400">{result.skipped != null ? `已跳过:${result.skipped}` : "没有数据"}</div>
      ) : (
        <ul className="flex flex-col px-4 py-1.5">
          {result.subtests.map((s) => (
            <li key={s.id} className="border-b border-ash-800/60 py-2 last:border-b-0">
              <div className="flex items-baseline gap-3">
                <div className="min-w-0 flex-1">
                  <div className="truncate">{s.name}</div>
                  <div className="text-xs text-hint">{betterText(s.lower_is_better)}</div>
                </div>
                <div className="num selectable shrink-0 text-right">
                  <span className="text-[22px] leading-none font-semibold text-ember">{fmtNumber(s.value)}</span>
                  <span className="ml-1.5 text-xs text-ash-400">{s.unit}</span>
                </div>
              </div>
              {open && (
                <div className="num selectable mt-1 text-right text-xs text-ash-400">
                  3 轮:{s.rounds.length > 0 ? s.rounds.map(fmtNumber).join(" / ") : UNKNOWN}
                </div>
              )}
            </li>
          ))}
        </ul>
      )}

      {partial && (
        <p className="selectable mx-4 mb-2 rounded border border-warn/30 bg-warn/5 px-3 py-1.5 text-[13px] text-ash-400">
          其余项目已跳过:{result.skipped}
        </p>
      )}
      {open && result.detail && (
        <p className="mt-auto border-t border-ash-800 px-4 py-2 text-xs text-ash-400">{result.detail}</p>
      )}
      {!open && result.detail && hasData && (
        <p className="mt-auto truncate px-4 pb-2.5 text-xs text-hint" title={result.detail}>
          {result.detail}
        </p>
      )}
    </section>
  );
}
