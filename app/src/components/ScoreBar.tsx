import { fmtScore } from "../lib/format";
import { scoreHeat } from "../lib/heat";

interface Props {
  score: number | null;
  max: number;
  /** 条高 px */
  height?: number;
}

/** 横向分数条:底下有温标刻度,竖线是参考机 1000 分 */
export default function ScoreBar({ score, max, height = 8 }: Props) {
  const w = score != null ? Math.max(0.6, (Math.min(score, max) / max) * 100) : 0;
  const ref = (1000 / max) * 100;
  return (
    <div className="relative w-full" style={{ height }}>
      <div className="ticks absolute inset-0 rounded-[2px] bg-ash-800" />
      {score != null && (
        <div
          className="absolute inset-y-0 left-0 rounded-[2px] transition-[width] duration-300"
          style={{
            width: `${w}%`,
            background: `linear-gradient(90deg, #4a1208, ${scoreHeat(score)})`,
          }}
        />
      )}
      <div
        className="absolute -top-1 -bottom-1 w-px bg-ink/60"
        style={{ left: `${ref}%` }}
        title={`参考机 ${fmtScore(1000)} 分`}
      />
    </div>
  );
}
