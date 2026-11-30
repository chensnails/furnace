// 炉温色带:只给跑分进度条用(进度越往后火越旺),不拿来暗示快慢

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

/** 跑分进度:从暗红升温到亮橙 */
export function progressHeat(fraction: number): string {
  return heatAt(0.1 + 0.5 * Math.min(1, Math.max(0, fraction)));
}
