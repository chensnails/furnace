// 分享图:canvas 画一张 PNG,四个大项各列几项关键实测值 + 配置摘要,不含设备标识。
// 按 1200×675 的坐标画,画布放大 2 倍(2400×1350),高分屏和聊天软件里看着不糊

import type { BenchRecord, CategoryResult } from "./api";
import { CATEGORY_NAMES } from "./api";
import { UNKNOWN, fmtDate, fmtNumber } from "./format";
import { BENCH_ORDER, KEY_METRICS, machineRows, shortName } from "./metrics";

const W = 1200;
const H = 675;
const SCALE = 2;
const SANS = `"Segoe UI", "Microsoft YaHei", sans-serif`;
const NUM = `Bahnschrift, "Segoe UI", "Microsoft YaHei", sans-serif`;

const C_BG = "#0f0d0c";
const C_PANEL = "#1c1715";
const C_LINE = "#3a302b";
const C_INK = "#f5efe9";
const C_DIM = "#c9bfb8";
const C_FAINT = "#a39890";
const C_EMBER = "#ff6a1a";

/** 超宽就截断加省略号 */
function fit(ctx: CanvasRenderingContext2D, text: string, maxW: number): string {
  if (ctx.measureText(text).width <= maxW) return text;
  let t = text;
  while (t.length > 1 && ctx.measureText(t + "…").width > maxW) t = t.slice(0, -1);
  return t + "…";
}

/** 品牌火苗,和界面左上角的图标同一个形状 */
function drawFlame(ctx: CanvasRenderingContext2D, x: number, y: number, s: number) {
  ctx.save();
  ctx.translate(x, y);
  ctx.scale(s / 24, s / 24);
  const g = ctx.createLinearGradient(0, 2, 0, 22);
  g.addColorStop(0, "#ffe7be");
  g.addColorStop(0.5, C_EMBER);
  g.addColorStop(1, "#96240c");
  ctx.fillStyle = g;
  ctx.fill(new Path2D("M12 2c1.2 3.6 5.5 6 5.5 11a5.5 5.5 0 0 1-11 0c0-2.4 1.2-3.9 2.3-5 .2 1.6 1 2.6 2 3 .1-3.6 .6-6.2 1.2-9z"));
  ctx.fillStyle = C_BG;
  ctx.fill(new Path2D("M12 12.5c.9 1.5 2.3 2.4 2.3 4.2a2.3 2.3 0 0 1-4.6 0c0-1.4.9-2.4 2.3-4.2z"));
  ctx.fillStyle = C_EMBER;
  ctx.fillRect(4, 21, 16, 1.5);
  ctx.restore();
}

function roundRect(ctx: CanvasRenderingContext2D, x: number, y: number, w: number, h: number, r: number) {
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.arcTo(x + w, y, x + w, y + h, r);
  ctx.arcTo(x + w, y + h, x, y + h, r);
  ctx.arcTo(x, y + h, x, y, r);
  ctx.arcTo(x, y, x + w, y, r);
  ctx.closePath();
}

/** 一个大项的面板:名字 + 最多三列实测值;中途跳过的在标题行右边写跳过原因 */
function drawPanel(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  name: string,
  result: CategoryResult | undefined,
  ids: string[],
) {
  roundRect(ctx, x, y, w, h, 10);
  ctx.fillStyle = C_PANEL;
  ctx.fill();
  ctx.strokeStyle = C_LINE;
  ctx.lineWidth = 1;
  ctx.stroke();

  ctx.fillStyle = C_EMBER;
  ctx.fillRect(x + 24, y + 24, 4, 22);
  ctx.fillStyle = C_INK;
  ctx.font = `700 22px ${SANS}`;
  ctx.fillText(name, x + 38, y + 43);

  const inner = x + 24;
  const innerW = w - 48;

  const note = (text: string) => {
    ctx.fillStyle = C_DIM;
    ctx.font = `400 17px ${SANS}`;
    ctx.fillText(fit(ctx, text, innerW), inner, y + 104);
  };
  if (!result) return note("这次没有测");
  if (result.subtests.length === 0) return note(result.skipped != null ? `已跳过:${result.skipped}` : "没有数据");

  // 中途跳过:标题后面写明,数值照常列已测完的
  if (result.skipped != null) {
    ctx.font = `700 22px ${SANS}`;
    const titleEnd = x + 38 + ctx.measureText(name).width + 14;
    ctx.fillStyle = C_FAINT;
    ctx.font = `400 14px ${SANS}`;
    ctx.fillText(fit(ctx, `部分完成 · 已跳过:${result.skipped}`, x + w - 24 - titleEnd), titleEnd, y + 42);
  }

  // 关键子项一个都没测到(中途跳过时常见)就拿已测的前几项顶上
  const keyed = ids
    .map((id) => result.subtests.find((s) => s.id === id))
    .filter((s): s is NonNullable<typeof s> => s != null);
  const subs = keyed.length > 0 ? keyed : result.subtests.slice(0, 3);
  const colW = innerW / 3;
  subs.forEach((s, i) => {
    const mx = inner + i * colW;
    ctx.fillStyle = C_DIM;
    ctx.font = `400 15px ${SANS}`;
    ctx.fillText(fit(ctx, shortName(s), colW - 12), mx, y + 84);

    // 数值放不下就缩字号
    const text = fmtNumber(s.value);
    let size = 38;
    ctx.font = `600 ${size}px ${NUM}`;
    while (size > 20 && ctx.measureText(text).width > colW - 14) {
      size -= 2;
      ctx.font = `600 ${size}px ${NUM}`;
    }
    ctx.fillStyle = C_INK;
    ctx.fillText(text, mx, y + 126);

    ctx.fillStyle = C_FAINT;
    ctx.font = `400 14px ${NUM}`;
    ctx.fillText(`${s.unit}${s.lower_is_better ? " · 越低越好" : ""}`, mx, y + 150);
  });
}

export function renderShareImage(record: BenchRecord): string {
  const canvas = document.createElement("canvas");
  canvas.width = W * SCALE;
  canvas.height = H * SCALE;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建画布");
  ctx.scale(SCALE, SCALE);

  // 底色 + 炉膛底光
  ctx.fillStyle = C_BG;
  ctx.fillRect(0, 0, W, H);
  const glow = ctx.createRadialGradient(W * 0.5, H * 1.25, 40, W * 0.5, H * 1.25, W * 0.8);
  glow.addColorStop(0, "rgba(255,106,26,0.22)");
  glow.addColorStop(1, "rgba(255,106,26,0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, W, H);

  // 顶部炉火细线
  const line = ctx.createLinearGradient(0, 0, W, 0);
  line.addColorStop(0, "rgba(255,106,26,0)");
  line.addColorStop(0.5, C_EMBER);
  line.addColorStop(1, "rgba(255,106,26,0)");
  ctx.fillStyle = line;
  ctx.fillRect(0, 0, W, 3);

  const PAD = 56;
  ctx.textBaseline = "alphabetic";

  // 标题
  drawFlame(ctx, PAD, 34, 38);
  ctx.fillStyle = C_INK;
  ctx.font = `700 32px ${SANS}`;
  ctx.fillText("炉大师", PAD + 48, 66);
  ctx.fillStyle = C_DIM;
  ctx.font = `400 16px ${SANS}`;
  ctx.fillText("电脑跑分 · 实测数据", PAD + 156, 64);
  ctx.textAlign = "right";
  ctx.font = `400 18px ${NUM}`;
  ctx.fillText(fmtDate(record.started_at), W - PAD, 64);
  ctx.textAlign = "left";

  // 四个大项 2×2
  const gap = 20;
  const pw = (W - PAD * 2 - gap) / 2;
  const ph = 172;
  const top = 100;
  BENCH_ORDER.forEach((c, i) => {
    const px = PAD + (i % 2) * (pw + gap);
    const py = top + Math.floor(i / 2) * (ph + gap);
    const result = record.categories.find((r) => r.category === c);
    drawPanel(ctx, px, py, pw, ph, CATEGORY_NAMES[c], result, KEY_METRICS[c]);
  });

  // 配置摘要
  const sy = top + ph * 2 + gap + 34;
  ctx.fillStyle = C_LINE;
  ctx.fillRect(PAD, sy - 20, W - PAD * 2, 1);
  const items = machineRows(record.machine);
  const colW = (W - PAD * 2) / 2;
  items.forEach(([label, value], i) => {
    const cx = PAD + (i % 2) * colW;
    const cy = sy + 12 + Math.floor(i / 2) * 32;
    ctx.fillStyle = C_DIM;
    ctx.font = `400 15px ${SANS}`;
    ctx.fillText(label, cx, cy);
    ctx.fillStyle = C_INK;
    ctx.font = `400 17px ${SANS}`;
    ctx.fillText(fit(ctx, value || UNKNOWN, colW - 90), cx + 64, cy);
  });

  // 底部小字
  ctx.fillStyle = C_FAINT;
  ctx.font = `400 13px ${SANS}`;
  ctx.fillText(`每项为 3 轮中位数 · 测试方法版本 ${record.bench_version}`, PAD, H - 24);
  ctx.textAlign = "right";
  ctx.font = `400 14px ${SANS}`;
  ctx.fillText("开源 · 无广告 · 数据自托管", W - PAD, H - 24);
  ctx.textAlign = "left";

  return canvas.toDataURL("image/png");
}
