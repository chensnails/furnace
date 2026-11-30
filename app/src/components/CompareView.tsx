import type { BenchRecord, Category, SubResult } from "../lib/api";
import { CATEGORY_NAMES } from "../lib/api";
import { changePct, fmtDate, fmtNumber } from "../lib/format";
import { BENCH_ORDER, betterText } from "../lib/metrics";

interface Props {
  /** 较早的一次 */
  a: BenchRecord;
  /** 较晚的一次 */
  b: BenchRecord;
}

/** 两项为什么不能比;能比返回 null */
function whyIncomparable(a: BenchRecord, b: BenchRecord, x: SubResult, y: SubResult): string | null {
  if (a.bench_version !== b.bench_version) return "测试方法版本不同,不能直接比";
  if (x.unit !== y.unit) return `单位不同(${x.unit} / ${y.unit}),不能直接比`;
  if (x.lower_is_better !== y.lower_is_better) return "两次的评判方向不同,不能直接比";
  return null;
}

/** 数值变化百分比 + 变好/变差;"越低越好"的项目数值降了算变好。|变化| < 0.5% 算持平 */
function Delta({ x, y, blocked }: { x: SubResult | undefined; y: SubResult | undefined; blocked: string | null }) {
  if (blocked) {
    return (
      <span className="text-hint" title={blocked}>
        —
      </span>
    );
  }
  const pct = x && y ? changePct(x.value, y.value) : null;
  if (pct == null || !x) return <span className="text-hint">—</span>;
  if (Math.abs(pct) < 0.5) return <span className="text-ash-400">持平</span>;
  const better = x.lower_is_better ? pct < 0 : pct > 0;
  return (
    <span className={`num ${better ? "text-rise" : "text-cool"}`}>
      {pct > 0 ? "+" : "−"}
      {Math.abs(pct).toFixed(1)}% · {better ? "变好" : "变差"}
    </span>
  );
}

function ValueCell({ s, missing }: { s: SubResult | undefined; missing: string }) {
  if (!s) return <td className="px-3 py-1.5 text-right text-xs text-hint">{missing}</td>;
  return (
    <td className="num selectable truncate px-3 py-1.5 text-right">
      <span className="font-semibold">{fmtNumber(s.value)}</span>{" "}
      <span className="text-xs text-ash-400">{s.unit}</span>
    </td>
  );
}

export default function CompareView({ a, b }: Props) {
  const cats: Category[] = BENCH_ORDER.filter(
    (c) => a.categories.some((x) => x.category === c) || b.categories.some((x) => x.category === c),
  );

  return (
    <div className="flex flex-col gap-3">
      {a.bench_version !== b.bench_version && (
        <div className="rounded border border-warn/40 bg-warn/5 px-3 py-2 text-warn">
          测试方法版本不同，数值不能直接比。较早一次是第 {a.bench_version} 版，较晚一次是第 {b.bench_version} 版。
        </div>
      )}
      <div className="overflow-x-hidden rounded-md border border-ash-800">
        <table className="w-full table-fixed border-collapse">
          <colgroup>
            <col />
            <col className="w-[24%]" />
            <col className="w-[24%]" />
            <col className="w-[140px]" />
          </colgroup>
          <thead>
            <tr className="bg-ash-900 text-left align-bottom">
              <th className="px-3 py-2 text-[13px] font-normal text-ash-400">项目</th>
              <th className="px-3 py-2 text-right font-normal">
                <div className="text-xs text-ash-400">较早</div>
                <div className="num truncate text-xs">{fmtDate(a.started_at)}</div>
              </th>
              <th className="px-3 py-2 text-right font-normal">
                <div className="text-xs text-ash-400">较晚</div>
                <div className="num truncate text-xs">{fmtDate(b.started_at)}</div>
              </th>
              <th className="px-3 py-2 text-right text-[13px] font-normal text-ash-400">变化</th>
            </tr>
          </thead>
          <tbody>
            {cats.map((c) => {
              const ca = a.categories.find((x) => x.category === c);
              const cb = b.categories.find((x) => x.category === c);
              const ids = [...(ca?.subtests ?? []), ...(cb?.subtests ?? [])]
                .map((s) => s.id)
                .filter((id, i, arr) => arr.indexOf(id) === i);
              const missA = ca ? (ca.skipped ? "已跳过" : "没数据") : "没测";
              const missB = cb ? (cb.skipped ? "已跳过" : "没数据") : "没测";
              // 跳过原因写在大项标题行;整项跳过、中途跳过都写
              const skips = [
                ca?.skipped != null ? `较早一次${ca.subtests.length > 0 ? "中途" : ""}跳过:${ca.skipped}` : null,
                cb?.skipped != null ? `较晚一次${cb.subtests.length > 0 ? "中途" : ""}跳过:${cb.skipped}` : null,
              ].filter((x): x is string => x != null);
              return [
                <tr key={c} className="border-t border-ash-700 bg-ash-900/60">
                  <td colSpan={4} className="px-3 py-2 font-semibold">
                    <div className="flex min-w-0 items-baseline gap-3">
                      <span className="shrink-0">
                        <span className="mr-2 inline-block h-3 w-[3px] rounded bg-ember align-[-1px]" />
                        {CATEGORY_NAMES[c]}
                      </span>
                      {ids.length === 0 && <span className="shrink-0 text-xs font-normal text-ash-400">两次都没有数据</span>}
                      {skips.map((s) => (
                        <span key={s} className="min-w-0 truncate text-xs font-normal text-ash-400" title={s}>
                          {s}
                        </span>
                      ))}
                    </div>
                  </td>
                </tr>,
                ...ids.map((id) => {
                  const sa = ca?.subtests.find((s) => s.id === id);
                  const sb = cb?.subtests.find((s) => s.id === id);
                  const any = (sa ?? sb)!;
                  const blocked = sa && sb ? whyIncomparable(a, b, sa, sb) : null;
                  return (
                    <tr key={`${c}-${id}`} className="border-t border-ash-800/60">
                      <td className="py-1.5 pr-3 pl-7">
                        <div className="truncate">{any.name}</div>
                        <div className="text-xs text-hint">{betterText(any.lower_is_better)}</div>
                      </td>
                      <ValueCell s={sa} missing={missA} />
                      <ValueCell s={sb} missing={missB} />
                      <td className="px-3 py-1.5 text-right text-xs">
                        <Delta x={sa} y={sb} blocked={blocked} />
                      </td>
                    </tr>
                  );
                }),
              ];
            })}
          </tbody>
        </table>
      </div>
      <p className="text-xs text-hint">变化按较早一次算;"越低越好"的项目(如内存延迟)数值降了算变好。</p>
    </div>
  );
}
