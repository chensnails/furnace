import type { BenchRecord, Category, SubResult } from "../lib/api";
import { CATEGORY_NAMES } from "../lib/api";
import { UNKNOWN, changePct, fmtDate, fmtRaw, fmtScore } from "../lib/format";
import { scoreHeat } from "../lib/heat";
import { BENCH_ORDER } from "./BenchOptionsPanel";

interface Props {
  /** 较早的一次 */
  a: BenchRecord;
  /** 较晚的一次 */
  b: BenchRecord;
}

/** 提升/下降:|变化| < 0.5% 算持平 */
function Delta({ pct }: { pct: number | null }) {
  if (pct == null) return <span className="text-ash-600">—</span>;
  if (Math.abs(pct) < 0.5) return <span className="text-ash-400">持平</span>;
  const up = pct > 0;
  return (
    <span className={`num ${up ? "text-rise" : "text-cool"}`}>
      {up ? "▲ 提升" : "▼ 下降"} {Math.abs(pct).toFixed(1)}%
    </span>
  );
}

/** 子项变化:优先比分数(已经处理过"越低越好");没有分数时按原始值算方向 */
function subDelta(x: SubResult | undefined, y: SubResult | undefined): number | null {
  if (!x || !y) return null;
  if (x.score != null && y.score != null) return changePct(x.score, y.score);
  const p = changePct(x.value, y.value);
  return p == null ? null : x.lower_is_better ? -p : p;
}

function ScoreCell({ score, note }: { score: number | null | undefined; note?: string }) {
  return (
    <td className="px-3 py-2 text-right">
      {score != null ? (
        <span className="num text-[15px] font-semibold" style={{ color: scoreHeat(score) }}>
          {fmtScore(score)}
        </span>
      ) : (
        <span className="text-xs text-ash-600">{note ?? UNKNOWN}</span>
      )}
    </td>
  );
}

function SubCell({ s }: { s: SubResult | undefined }) {
  if (!s) return <td className="px-3 py-1.5 text-right text-xs text-ash-600">没测</td>;
  return (
    <td className="px-3 py-1.5 text-right">
      <div className="num" style={{ color: scoreHeat(s.score) }}>
        {s.score != null ? fmtScore(s.score) : UNKNOWN}
      </div>
      <div className="num truncate text-[11px] text-ash-400">{fmtRaw(s.value, s.unit)}</div>
    </td>
  );
}

export default function CompareView({ a, b }: Props) {
  const cats: Category[] = BENCH_ORDER.filter(
    (c) => a.categories.some((x) => x.category === c) || b.categories.some((x) => x.category === c),
  );

  return (
    <div className="flex flex-col gap-3">
      {a.score_version !== b.score_version && (
        <div className="rounded border border-warn/40 bg-warn/5 px-3 py-2 text-warn">
          两次的评分版本不同({a.score_version} 和 {b.score_version}),分数不能直接比,看原始数据更准。
        </div>
      )}
      {(a.partial || b.partial) && a.total != null && b.total != null && (
        <div className="rounded border border-ash-700 px-3 py-2 text-ash-400">
          其中有一次跳过了大项,总分是按其余大项算的,比总分不如看各大项。
        </div>
      )}
      <div className="overflow-x-hidden rounded-md border border-ash-800">
        <table className="w-full table-fixed border-collapse">
          <colgroup>
            <col />
            <col className="w-[24%]" />
            <col className="w-[24%]" />
            <col className="w-[132px]" />
          </colgroup>
          <thead>
            <tr className="bg-ash-900 text-left align-bottom">
              <th className="px-3 py-2 text-[11px] font-normal text-ash-400">项目</th>
              <th className="px-3 py-2 text-right font-normal">
                <div className="text-[11px] text-ash-400">较早</div>
                <div className="num truncate text-xs">{fmtDate(a.started_at)}</div>
              </th>
              <th className="px-3 py-2 text-right font-normal">
                <div className="text-[11px] text-ash-400">较晚</div>
                <div className="num truncate text-xs">{fmtDate(b.started_at)}</div>
              </th>
              <th className="px-3 py-2 text-right text-[11px] font-normal text-ash-400">变化</th>
            </tr>
          </thead>
          <tbody>
            <tr className="border-t border-ash-800">
              <td className="px-3 py-2.5 font-semibold">总分</td>
              <ScoreCell score={a.total} note="不计总分" />
              <ScoreCell score={b.total} note="不计总分" />
              <td className="px-3 py-2 text-right text-xs">
                <Delta pct={changePct(a.total, b.total)} />
              </td>
            </tr>
            {cats.map((c) => {
              const ca = a.categories.find((x) => x.category === c);
              const cb = b.categories.find((x) => x.category === c);
              const ids = [...(ca?.subtests ?? []), ...(cb?.subtests ?? [])]
                .map((s) => s.id)
                .filter((id, i, arr) => arr.indexOf(id) === i);
              return [
                <tr key={c} className="border-t border-ash-700 bg-ash-900/60">
                  <td className="px-3 py-2.5 font-semibold">{CATEGORY_NAMES[c]}</td>
                  <ScoreCell score={ca?.score} note={ca ? (ca.skipped ? "已跳过" : UNKNOWN) : "没测"} />
                  <ScoreCell score={cb?.score} note={cb ? (cb.skipped ? "已跳过" : UNKNOWN) : "没测"} />
                  <td className="px-3 py-2 text-right text-xs">
                    <Delta pct={changePct(ca?.score ?? null, cb?.score ?? null)} />
                  </td>
                </tr>,
                ...ids.map((id) => {
                  const sa = ca?.subtests.find((s) => s.id === id);
                  const sb = cb?.subtests.find((s) => s.id === id);
                  return (
                    <tr key={`${c}-${id}`} className="border-t border-ash-800/60">
                      <td className="truncate py-1.5 pr-3 pl-7 text-ash-400">{(sa ?? sb)?.name}</td>
                      <SubCell s={sa} />
                      <SubCell s={sb} />
                      <td className="px-3 py-1.5 text-right text-xs">
                        <Delta pct={subDelta(sa, sb)} />
                      </td>
                    </tr>
                  );
                }),
              ];
            })}
          </tbody>
        </table>
      </div>
      <p className="text-xs text-ash-600">
        每格上面是分数,下面是原始数据。变化按分数算,"越低越好"的项目已经换算过方向。
      </p>
    </div>
  );
}
