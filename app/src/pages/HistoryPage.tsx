import { useState } from "react";
import type { BenchRecord } from "../lib/api";
import { CATEGORY_NAMES } from "../lib/api";
import { UNKNOWN, errText, fmtDate, fmtNumber } from "../lib/format";
import { BENCH_ORDER, headline, headlineLabel } from "../lib/metrics";
import CompareView from "../components/CompareView";
import { IconArrowLeft, IconCheck, IconTrash } from "../components/Icons";
import { useToast } from "../components/Toast";

interface Props {
  records: BenchRecord[] | null;
  error: string | null;
  onReload: () => void;
  onOpen: (r: BenchRecord) => void;
  onDelete: (id: string) => Promise<void>;
  onGoHome: () => void;
}

// 四列代表值(metrics.HEADLINE):处理器多核整数 / 内存读取 / 硬盘顺序读 / 显卡 3D 渲染
const GRID = "grid grid-cols-[28px_minmax(0,1fr)_repeat(4,92px)_100px] items-center gap-3";

export default function HistoryPage({ records, error, onReload, onOpen, onDelete, onGoHome }: Props) {
  const toast = useToast();
  const [selected, setSelected] = useState<string[]>([]);
  const [comparing, setComparing] = useState(false);
  const [confirmId, setConfirmId] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);

  const list = records ?? [];
  const picked = list.filter((r) => selected.includes(r.id));

  function toggle(id: string) {
    setSelected((s) => {
      if (s.includes(id)) return s.filter((x) => x !== id);
      // 最多选两条,再选就顶掉最早选的
      return s.length >= 2 ? [s[1], id] : [...s, id];
    });
  }

  async function remove(id: string) {
    setDeleting(true);
    try {
      await onDelete(id);
      setSelected((s) => s.filter((x) => x !== id));
      toast({ text: "已删除这条记录" });
    } catch (e) {
      // 后端的错误信息已经以"删除失败"开头,别再叠一层
      const msg = errText(e);
      toast({ text: msg.startsWith("删除失败") ? msg : `删除失败:${msg}`, tone: "error" });
    } finally {
      setDeleting(false);
      setConfirmId(null);
    }
  }

  if (comparing && picked.length === 2) {
    // 列表新的在前,所以 picked[1] 是较早的
    const [newer, older] = picked[0].started_at >= picked[1].started_at ? picked : [picked[1], picked[0]];
    return (
      <div className="page-in mx-auto flex w-full max-w-[1120px] flex-col gap-4 px-6 pt-3 pb-4">
        <div className="flex items-center gap-3">
          <button
            className="flex items-center gap-1.5 text-xs text-ash-400 hover:text-ink"
            onClick={() => setComparing(false)}
          >
            <IconArrowLeft className="h-3.5 w-3.5" />
            返回列表
          </button>
          <h2 className="text-[18px] font-semibold">两次跑分对比</h2>
        </div>
        <CompareView a={older} b={newer} />
      </div>
    );
  }

  return (
    <div className="page-in mx-auto flex w-full max-w-[1120px] flex-col gap-4 px-6 pt-3 pb-4">
      <div className="flex flex-wrap items-center gap-3">
        <h2 className="text-[18px] font-semibold">历史记录</h2>
        <span className="text-xs text-ash-400">
          {records ? `共 ${list.length} 次,只存在这台电脑上` : ""}
        </span>
        <div className="ml-auto flex items-center gap-3">
          <span className="text-xs text-ash-400">
            {selected.length === 0 ? "勾选两条可以对比" : `已选 ${selected.length} / 2`}
          </span>
          <button
            className="rounded border border-ash-700 px-3 py-1.5 text-[13px] transition-colors hover:border-ember hover:text-ember disabled:cursor-not-allowed disabled:text-hint disabled:hover:border-ash-700 disabled:hover:text-hint"
            disabled={picked.length !== 2}
            onClick={() => setComparing(true)}
          >
            对比所选
          </button>
        </div>
      </div>

      {error && (
        <div className="flex items-center gap-3 rounded border border-fail/40 bg-fail/5 px-4 py-2.5">
          <span className="min-w-0 flex-1">读取历史记录失败:{error}</span>
          <button className="text-xs text-ember hover:text-heat-3" onClick={onReload}>
            重试
          </button>
        </div>
      )}

      {records == null && !error && <div className="py-10 text-center text-ash-400">正在读取…</div>}

      {records != null && list.length === 0 && (
        <div className="flex flex-col items-center gap-3 rounded-md border border-ash-800 bg-ash-900 py-12">
          <div className="text-ash-400">还没有跑分记录。跑完一次会自动保存在这里。</div>
          <button className="text-ember hover:text-heat-3" onClick={onGoHome}>
            去跑分 →
          </button>
        </div>
      )}

      {list.length > 0 && (
        <div className="overflow-hidden rounded-md border border-ash-800">
          <div className={`${GRID} bg-ash-900 px-3 py-2 text-[13px] text-ash-400`}>
            <span />
            <span>时间 / 配置</span>
            {BENCH_ORDER.map((c) => (
              <span key={c} className="text-right leading-tight">
                {CATEGORY_NAMES[c]}
                <br />
                <span className="text-hint">{headlineLabel(c)}</span>
              </span>
            ))}
            <span />
          </div>
          {list.map((r) => {
            const on = selected.includes(r.id);
            const confirming = confirmId === r.id;
            return (
              // 整行都能点进结果页;勾选框和删除那一格自己处理点击,不往上冒泡
              <div
                key={r.id}
                role="button"
                tabIndex={0}
                title="查看这次的结果"
                onClick={() => onOpen(r)}
                onKeyDown={(e) => {
                  if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                    e.preventDefault();
                    onOpen(r);
                  }
                }}
                className={`${GRID} cursor-pointer border-t border-ash-800 px-3 py-2.5 transition-colors ${
                  on ? "bg-ember/[0.06]" : "hover:bg-ash-900"
                }`}
              >
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    toggle(r.id);
                  }}
                  aria-pressed={on}
                  aria-label="选中用于对比"
                  className={`flex h-4 w-4 items-center justify-center rounded-[3px] border ${
                    on ? "border-ember bg-ember text-ash-950" : "border-ash-600 hover:border-ash-400"
                  }`}
                >
                  {on && <IconCheck className="h-3 w-3" />}
                </button>
                <div className="min-w-0 text-left">
                  <div className="num">{fmtDate(r.started_at)}</div>
                  <div className="truncate text-xs text-ash-400">
                    {[r.machine.cpu, r.machine.gpu].map((x) => x || UNKNOWN).join(" · ")}
                  </div>
                </div>
                {BENCH_ORDER.map((c) => {
                  const sub = headline(r, c);
                  const skipped = r.categories.find((x) => x.category === c)?.skipped;
                  // 中途跳过但代表项测到了:数值照常显示,悬停说明是部分完成
                  const tip = sub ? (skipped ? `${sub.name}(部分完成,已跳过:${skipped})` : sub.name) : (skipped ?? "没测");
                  return (
                    <span key={c} className="num min-w-0 truncate text-right leading-tight" title={tip}>
                      {sub ? (
                        <>
                          <span className="font-semibold text-ember">{fmtNumber(sub.value)}</span>
                          <br />
                          <span className="text-xs text-ash-400">{sub.unit}</span>
                        </>
                      ) : (
                        <span className="text-xs text-hint">{skipped ? "跳过" : "—"}</span>
                      )}
                    </span>
                  );
                })}
                <div className="flex justify-end" onClick={(e) => e.stopPropagation()}>
                  {confirming ? (
                    <div className="flex items-center gap-1">
                      <button
                        className="rounded bg-fail/90 px-2 py-0.5 text-xs font-semibold text-ash-950 hover:bg-fail disabled:cursor-wait disabled:opacity-60"
                        onClick={() => remove(r.id)}
                        disabled={deleting}
                      >
                        确认删除
                      </button>
                      <button
                        className="px-1 text-xs text-ash-400 hover:text-ink disabled:opacity-60"
                        onClick={() => setConfirmId(null)}
                        disabled={deleting}
                      >
                        取消
                      </button>
                    </div>
                  ) : (
                    <button
                      className="flex items-center gap-1 text-xs text-hint hover:text-fail"
                      onClick={() => setConfirmId(r.id)}
                      aria-label="删除这条记录"
                    >
                      <IconTrash className="h-3.5 w-3.5" />
                      删除
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
