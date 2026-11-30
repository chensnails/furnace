import { fmtScore } from "../lib/format";
import { HEAT_GRADIENT, scoreT } from "../lib/heat";

/**
 * 火色温标:分数落在哪个火候。正中是参考机,左边是它的四分之一,右边是四倍。
 * 分数的颜色都从这条带上取,所以它同时是全界面颜色的图例。
 */
export default function HeatScale({ score, labels = true }: { score: number | null; labels?: boolean }) {
  const t = score != null ? scoreT(score) : null;
  return (
    <div className="w-full">
      <div className="relative h-[6px] rounded-full" style={{ background: HEAT_GRADIENT }}>
        {/* 参考机 */}
        <div className="absolute -top-[3px] left-1/2 h-[12px] w-px bg-ink/50" />
        {t != null && (
          <div
            className="absolute top-1/2 h-[14px] w-[14px] -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-ash-950 bg-ink shadow-[0_0_0_1px_rgba(245,239,233,0.6)]"
            style={{ left: `${t * 100}%` }}
            title={score != null ? `${fmtScore(score)} 分` : undefined}
          />
        )}
      </div>
      {labels && (
        <div className="num mt-1.5 flex justify-between text-[10px] text-ash-600">
          <span>250</span>
          <span>1000 参考机</span>
          <span>4000</span>
        </div>
      )}
    </div>
  );
}
