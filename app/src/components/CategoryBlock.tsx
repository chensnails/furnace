import { useState } from "react";
import type { CategoryResult } from "../lib/api";
import { CATEGORY_NAMES } from "../lib/api";
import { UNKNOWN, fmtNumber, fmtRaw, fmtScore } from "../lib/format";
import { scoreHeat } from "../lib/heat";
import ScoreBar from "./ScoreBar";
import { IconChevron } from "./Icons";

interface Props {
  result: CategoryResult;
  max: number;
  defaultOpen?: boolean;
}

/** 结果页的一个大项:一行分数条,点开看子项原始数据 */
export default function CategoryBlock({ result, max, defaultOpen = false }: Props) {
  const [open, setOpen] = useState(defaultOpen);
  const skipped = result.skipped != null;
  const canOpen = result.subtests.length > 0 || result.detail != null;

  return (
    <div className="rounded-md border border-ash-800 bg-ash-900">
      <button
        className="grid w-full grid-cols-[64px_minmax(0,1fr)_96px_20px] items-center gap-4 px-4 py-3 text-left disabled:cursor-default"
        onClick={() => setOpen((v) => !v)}
        disabled={!canOpen}
        aria-expanded={open}
      >
        <span className="text-[15px] font-semibold">{CATEGORY_NAMES[result.category]}</span>
        {skipped ? (
          <span className="truncate text-ash-400" title={result.skipped ?? ""}>
            已跳过:{result.skipped}
          </span>
        ) : (
          <ScoreBar score={result.score} max={max} height={10} />
        )}
        <span
          className="num text-right text-[24px] leading-none font-semibold"
          style={{ color: skipped ? undefined : scoreHeat(result.score) }}
        >
          {skipped ? <span className="text-[13px] font-normal text-ash-600">不计分</span> : result.score != null ? fmtScore(result.score) : <span className="text-[13px] font-normal text-ash-400">{UNKNOWN}</span>}
        </span>
        {canOpen ? (
          <IconChevron className={`h-4 w-4 text-ash-400 transition-transform ${open ? "rotate-90" : ""}`} />
        ) : (
          <span />
        )}
      </button>

      {open && canOpen && (
        <div className="border-t border-ash-800 px-4 pt-2 pb-3">
          {result.detail && <p className="mb-2 text-xs text-ash-400">{result.detail}</p>}
          {result.subtests.length > 0 && (
            <table className="w-full table-fixed border-collapse">
              <colgroup>
                <col />
                <col className="w-[160px]" />
                <col className="w-[34%]" />
                <col className="w-[80px]" />
              </colgroup>
              <thead>
                <tr className="text-left text-[11px] text-ash-400">
                  <th className="py-1.5 font-normal">子项</th>
                  <th className="py-1.5 text-right font-normal">结果(中位数)</th>
                  <th className="py-1.5 pl-4 font-normal">3 轮数据</th>
                  <th className="py-1.5 text-right font-normal">分数</th>
                </tr>
              </thead>
              <tbody>
                {result.subtests.map((s) => (
                  <tr key={s.id} className="border-t border-ash-800/70">
                    <td className="truncate py-2 pr-2">
                      {s.name}
                      {s.lower_is_better && <span className="ml-2 text-[11px] text-ash-600">越低越好</span>}
                    </td>
                    <td className="num selectable truncate py-2 text-right">{fmtRaw(s.value, s.unit)}</td>
                    <td className="num selectable truncate py-2 pl-4 text-xs text-ash-400">
                      {s.rounds.length > 0 ? s.rounds.map(fmtNumber).join(" / ") : UNKNOWN}
                    </td>
                    <td
                      className="num py-2 text-right text-[15px] font-semibold"
                      style={{ color: scoreHeat(s.score) }}
                    >
                      {s.score != null ? fmtScore(s.score) : UNKNOWN}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      )}
    </div>
  );
}
