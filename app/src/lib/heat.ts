// 火色温标:像看炉里的铁,越烫越亮。分数和进度条都从这条色带上取颜色。

type Rgb = [number, number, number];

const STOPS: [number, Rgb][] = [
  [0, [74, 18, 8]], // 暗炉 #4a1208
  [0.25, [150, 36, 12]], // 暗红 #96240c
  [0.5, [255, 106, 26]], // 炉火 #ff6a1a
  [0.75, [255, 170, 64]], // 橙黄 #ffaa40
  [1, [255, 231, 190]], // 白热 #ffe7be
];

/** t ∈ [0,1] 在色带上的颜色 */
export function heatAt(t: number): string {
  const x = Math.min(1, Math.max(0, t));
  for (let i = 1; i < STOPS.length; i++) {
    const [t1, c1] = STOPS[i];
    if (x <= t1) {
      const [t0, c0] = STOPS[i - 1];
      const k = (x - t0) / (t1 - t0);
      const c = c0.map((v, j) => Math.round(v + (c1[j] - v) * k));
      return `rgb(${c[0]}, ${c[1]}, ${c[2]})`;
    }
  }
  const last = STOPS[STOPS.length - 1][1];
  return `rgb(${last[0]}, ${last[1]}, ${last[2]})`;
}

/**
 * 分数的颜色:参考机 1000 分正好是炉火橙,翻倍偏白热,减半偏暗红(按对数,四倍以外封顶)。
 * 颜色本身就带信息:比参考机快还是慢,一眼能看出来。
 */
export function scoreHeat(score: number | null): string {
  if (score == null || score <= 0) return "var(--color-ash-400)";
  return heatAt(Math.max(0.12, scoreT(score)));
}

/** 分数在温标上的位置:1000 分在正中,0.25 倍和 4 倍到两头 */
export function scoreT(score: number): number {
  return Math.min(1, Math.max(0, 0.5 + Math.log2(Math.max(score, 1) / 1000) / 4));
}

/** 温标色带的停靠点(画布用) */
export const HEAT_STOPS: [number, string][] = STOPS.map(([t, c]) => [t, `rgb(${c[0]}, ${c[1]}, ${c[2]})`]);

/** 整条温标的 CSS 渐变 */
export const HEAT_GRADIENT = `linear-gradient(90deg, ${HEAT_STOPS.map(([t, c]) => `${c} ${t * 100}%`).join(", ")})`;

/** 跑分进度:从暗红升温到亮橙 */
export function progressHeat(fraction: number): string {
  return heatAt(0.1 + 0.5 * Math.min(1, Math.max(0, fraction)));
}

/** 分数条的满格:至少 2000(参考线落在中间),分数更高时往上取整到 500 */
export function barMax(scores: (number | null)[]): number {
  const top = Math.max(0, ...scores.map((s) => s ?? 0));
  return Math.max(2000, Math.ceil((top * 1.1) / 500) * 500);
}
