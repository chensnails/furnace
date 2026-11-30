// 跑分中:界面只在收到进度事件时更新,没有任何循环动画(会占 CPU/GPU,影响跑分结果)。
// 唯一的定时器是每秒刷一次"已用时间"的数字。

import { useEffect, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import type { BenchOptions, BenchRecord, Category, Progress, SubResult } from "../lib/api";
import { CATEGORY_NAMES, api, onBenchDone, onBenchProgress } from "../lib/api";
import { fmtClock, fmtRaw, fmtScore } from "../lib/format";
import { heatAt, progressHeat, scoreHeat } from "../lib/heat";
import { IconAlert } from "../components/Icons";

interface Props {
  options: BenchOptions;
  /** 每次开始跑分递增,保证同一次只调一次 start_benchmark */
  token: number;
  onFinished: (r: BenchRecord) => void;
  onCancelled: () => void;
  onFailed: () => void;
  onExit: () => void;
}

// StrictMode 开发模式下 effect 会跑两遍,用它挡住第二次 start
const started = new Set<number>();

interface Done {
  category: Category;
  sub: SubResult;
}

function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

export default function BenchPage({ options, token, onFinished, onCancelled, onFailed, onExit }: Props) {
  const [progress, setProgress] = useState<Progress | null>(null);
  const [done, setDone] = useState<Done[]>([]);
  const [failed, setFailed] = useState<string | null>(null);
  const [cancelling, setCancelling] = useState(false);
  const [elapsed, setElapsed] = useState(0);
  const t0 = useRef(Date.now());
  const listEnd = useRef<HTMLDivElement>(null);

  // 回调放 ref 里,监听只注册一次
  const cbs = useRef({ onFinished, onCancelled, onFailed });
  useEffect(() => {
    cbs.current = { onFinished, onCancelled, onFailed };
  });

  useEffect(() => {
    let dead = false;
    let fns: UnlistenFn[] = [];
    const fail = (msg: string) => {
      setFailed(msg);
      cbs.current.onFailed();
    };
    Promise.all([
      onBenchProgress((p) => {
        setProgress(p);
        const sub = p.finished;
        if (sub) setDone((d) => [...d, { category: p.category, sub }]);
      }),
      onBenchDone((d) => {
        if (d.status === "finished") cbs.current.onFinished(d.record);
        else if (d.status === "cancelled") cbs.current.onCancelled();
        else fail(d.message);
      }),
    ])
      .then((list) => {
        if (dead) {
          list.forEach((f) => f());
          return;
        }
        fns = list;
        // 监听挂好之后再开始,免得漏掉第一条进度
        if (started.has(token)) return;
        started.add(token);
        api.startBenchmark(options).catch((e) => fail(errText(e)));
      })
      .catch((e) => fail(`无法接收跑分进度:${errText(e)}`));
    return () => {
      dead = true;
      fns.forEach((f) => f());
    };
    // options 和 token 一起变,只按 token 重跑
  }, [token]);

  useEffect(() => {
    if (failed) return;
    const id = window.setInterval(() => setElapsed(Math.floor((Date.now() - t0.current) / 1000)), 1000);
    return () => window.clearInterval(id);
  }, [failed]);

  // 新完成一项就把列表滚到底(瞬间跳,不做平滑滚动)
  useEffect(() => {
    listEnd.current?.scrollIntoView({ block: "nearest" });
  }, [done.length]);

  async function cancel() {
    setCancelling(true);
    try {
      await api.cancelBenchmark();
    } catch (e) {
      setCancelling(false);
      setFailed(`取消失败:${errText(e)}`);
    }
  }

  const fraction = progress?.fraction ?? 0;
  const pct = Math.round(fraction * 100);
  const current = progress?.category ?? options.categories[0];
  const curIdx = options.categories.indexOf(current);

  return (
    <div className="mx-auto flex h-full w-full max-w-[1000px] min-h-0 flex-col px-6 pt-6 pb-4">
      {/* 当前阶段 + 已用时间 */}
      <div className="flex items-end gap-6">
        <div className="min-w-0 flex-1">
          <div className="text-[11px] tracking-[0.25em] text-ash-400">
            {failed ? "跑分中断" : `正在测试 · ${CATEGORY_NAMES[current]}`}
          </div>
          <div className="mt-1 truncate text-[24px] font-semibold">
            {failed ? "没有跑完" : cancelling ? "正在取消,清理测试文件…" : (progress?.stage ?? "准备中…")}
          </div>
        </div>
        <div className="shrink-0 text-right">
          <div className="text-[11px] tracking-[0.25em] text-ash-400">已用时间</div>
          <div className="num text-[28px] leading-none">{fmtClock(elapsed)}</div>
        </div>
      </div>

      {/* 炉温条:颜色和宽度只在进度事件到达时变 */}
      <div className="mt-5 flex items-center gap-5">
        <div className="relative h-[18px] min-w-0 flex-1 overflow-hidden rounded-[3px] bg-ash-800">
          <div className="ticks absolute inset-0" />
          <div
            className="absolute inset-y-0 left-0 transition-[width] duration-300 ease-out"
            style={{
              width: `${pct}%`,
              background: `linear-gradient(90deg, ${heatAt(0.04)}, ${progressHeat(fraction)})`,
              boxShadow: `0 0 18px ${progressHeat(fraction)}`,
            }}
          >
            <div
              className="absolute inset-x-0 top-0 h-1/2"
              style={{ background: "linear-gradient(180deg, rgba(255,231,190,0.28), transparent)" }}
            />
          </div>
        </div>
        <div
          className="num w-[88px] shrink-0 text-right text-[40px] leading-none font-semibold"
          style={{ color: progressHeat(fraction) }}
        >
          {pct}
          <span className="text-[18px] text-ash-400">%</span>
        </div>
      </div>

      {/* 大项顺序 */}
      <ol className="mt-4 flex flex-wrap gap-2">
        {options.categories.map((c, i) => {
          const state = failed ? (i < curIdx ? "done" : "wait") : i < curIdx ? "done" : i === curIdx ? "now" : "wait";
          return (
            <li
              key={c}
              className={`flex items-center gap-2 rounded border px-3 py-1 text-xs ${
                state === "now"
                  ? "border-ember/60 text-ink"
                  : state === "done"
                    ? "border-ash-700 text-ash-400"
                    : "border-ash-800 text-ash-600"
              }`}
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  state === "now" ? "bg-ember" : state === "done" ? "bg-ash-400" : "bg-ash-700"
                }`}
              />
              {CATEGORY_NAMES[c]}
              {state === "done" && <span className="text-ash-600">完成</span>}
            </li>
          );
        })}
      </ol>

      {failed && (
        <div className="mt-4 flex items-start gap-3 rounded border border-fail/40 bg-fail/5 px-4 py-3">
          <IconAlert className="mt-0.5 h-4 w-4 shrink-0 text-fail" />
          <div className="min-w-0 flex-1">
            <div className="selectable break-words">{failed}</div>
          </div>
          <button
            className="shrink-0 rounded border border-ash-600 px-3 py-1 text-xs hover:border-ember hover:text-ember"
            onClick={onExit}
          >
            返回首页
          </button>
        </div>
      )}

      {/* 已完成子项 */}
      <div className="mt-5 mb-2 flex items-baseline gap-3">
        <h2 className="font-semibold">已完成</h2>
        <span className="text-xs text-ash-400">原始数据实时显示,分数按参考机每个子项 1000 分换算</span>
      </div>
      <div className="min-h-0 flex-1 overflow-x-hidden overflow-y-auto rounded border border-ash-800">
        {done.length === 0 ? (
          <div className="px-4 py-6 text-center text-ash-600">第一项跑完会出现在这里</div>
        ) : (
          <table className="w-full table-fixed border-collapse">
            <colgroup>
              <col className="w-[80px]" />
              <col />
              <col className="w-[200px]" />
              <col className="w-[100px]" />
            </colgroup>
            <tbody>
              {done.map((d, i) => (
                <tr key={d.sub.id + i} className={i % 2 ? "bg-ash-900" : ""}>
                  <td className="px-3 py-2 text-xs text-ash-400">{CATEGORY_NAMES[d.category]}</td>
                  <td className="truncate px-3 py-2">{d.sub.name}</td>
                  <td className="num truncate px-3 py-2 text-right">
                    {fmtRaw(d.sub.value, d.sub.unit)}
                  </td>
                  {/* 子项跑完后端当场出分;为 null 只可能是参考值里没有这一项 */}
                  {d.sub.score != null ? (
                    <td
                      className="num px-3 py-2 text-right text-[15px] font-semibold"
                      style={{ color: scoreHeat(d.sub.score) }}
                    >
                      {fmtScore(d.sub.score)}
                    </td>
                  ) : (
                    <td className="px-3 py-2 text-right text-xs text-ash-600" title="参考值里没有这一项">
                      无参考值
                    </td>
                  )}
                </tr>
              ))}
            </tbody>
          </table>
        )}
        <div ref={listEnd} />
      </div>

      <div className="mt-3 flex items-center gap-4">
        <p className="min-w-0 flex-1 text-xs text-ash-600">
          跑分期间别操作电脑、别开别的程序。界面保持静止,不占用显卡。
        </p>
        {!failed && (
          <button
            className="shrink-0 rounded border border-ash-600 px-5 py-2 text-ash-400 transition-colors hover:border-fail hover:text-fail disabled:opacity-50"
            onClick={cancel}
            disabled={cancelling}
          >
            {cancelling ? "正在取消…" : "取消跑分"}
          </button>
        )}
      </div>
    </div>
  );
}
