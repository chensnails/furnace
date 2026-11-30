// 分享图:canvas 画一张 1200×675 的 PNG,只含分数和配置摘要,不含序列号

import type { BenchRecord, Category } from "./api";
import { CATEGORY_NAMES } from "./api";
import { UNKNOWN, fmtDate, fmtScore } from "./format";
import { HEAT_STOPS, barMax, scoreHeat, scoreT } from "./heat";

const W = 1200;
const H = 675;
const SANS = `"Segoe UI", "Microsoft YaHei", sans-serif`;
const NUM = `Bahnschrift, "Segoe UI", "Microsoft YaHei", sans-serif`;
const ORDER: Category[] = ["cpu", "gpu", "memory", "disk"];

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
  g.addColorStop(0.5, "#ff6a1a");
  g.addColorStop(1, "#96240c");
  ctx.fillStyle = g;
  ctx.fill(new Path2D("M12 2c1.2 3.6 5.5 6 5.5 11a5.5 5.5 0 0 1-11 0c0-2.4 1.2-3.9 2.3-5 .2 1.6 1 2.6 2 3 .1-3.6 .6-6.2 1.2-9z"));
  ctx.fillStyle = "#0f0d0c";
  ctx.fill(new Path2D("M12 12.5c.9 1.5 2.3 2.4 2.3 4.2a2.3 2.3 0 0 1-4.6 0c0-1.4.9-2.4 2.3-4.2z"));
  ctx.fillRect(4, 21, 16, 1.5);
  ctx.restore();
}

export function renderShareImage(record: BenchRecord): string {
  const canvas = document.createElement("canvas");
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("无法创建画布");

  // 底色 + 炉膛底光
  ctx.fillStyle = "#0f0d0c";
  ctx.fillRect(0, 0, W, H);
  const glow = ctx.createRadialGradient(W * 0.3, H * 1.15, 40, W * 0.3, H * 1.15, W * 0.75);
  glow.addColorStop(0, "rgba(255,106,26,0.28)");
  glow.addColorStop(1, "rgba(255,106,26,0)");
  ctx.fillStyle = glow;
  ctx.fillRect(0, 0, W, H);

  // 顶部火色细线
  const line = ctx.createLinearGradient(0, 0, W, 0);
  line.addColorStop(0, "#4a1208");
  line.addColorStop(0.5, "#ff6a1a");
  line.addColorStop(1, "#ffe7be");
  ctx.fillStyle = line;
  ctx.fillRect(0, 0, W, 4);

  const PAD = 64;
  ctx.textBaseline = "alphabetic";

  // 标题
  drawFlame(ctx, PAD, 44, 40);
  ctx.fillStyle = "#f5efe9";
  ctx.font = `700 34px ${SANS}`;
  ctx.fillText("炉大师", PAD + 52, 78);
  ctx.fillStyle = "#9a8f88";
  ctx.font = `400 16px ${SANS}`;
  ctx.fillText(`电脑跑分 · 评分版本 ${record.score_version}`, PAD + 166, 76);

  // 日期(右上)
  ctx.textAlign = "right";
  ctx.font = `400 18px ${NUM}`;
  ctx.fillStyle = "#9a8f88";
  ctx.fillText(fmtDate(record.started_at), W - PAD, 76);
  ctx.textAlign = "left";

  // 总分
  const leftW = 470;
  ctx.fillStyle = "#9a8f88";
  ctx.font = `400 18px ${SANS}`;
  ctx.fillText("总分", PAD, 160);
  if (record.total != null) {
    ctx.fillStyle = scoreHeat(record.total);
    ctx.font = `600 150px ${NUM}`;
    ctx.fillText(fmtScore(record.total), PAD - 6, 300);
    if (record.partial) {
      ctx.fillStyle = "#f0b35a";
      ctx.font = `400 16px ${SANS}`;
      ctx.fillText(fit(ctx, "有大项被跳过,按其余大项计算", leftW), PAD, 336);
    }
    // 火色温标,和界面上同一条
    const sy = record.partial ? 366 : 340;
    const sw = 380;
    const scale = ctx.createLinearGradient(PAD, 0, PAD + sw, 0);
    HEAT_STOPS.forEach(([t, c]) => scale.addColorStop(t, c));
    ctx.fillStyle = scale;
    ctx.fillRect(PAD, sy, sw, 6);
    ctx.fillStyle = "rgba(245,239,233,0.5)";
    ctx.fillRect(PAD + sw / 2, sy - 4, 1, 14);
    ctx.beginPath();
    ctx.arc(PAD + sw * scoreT(record.total), sy + 3, 7, 0, Math.PI * 2);
    ctx.fillStyle = "#f5efe9";
    ctx.fill();
    ctx.lineWidth = 3;
    ctx.strokeStyle = "#0f0d0c";
    ctx.stroke();
    ctx.fillStyle = "#6f645d";
    ctx.font = `400 12px ${NUM}`;
    ctx.fillText("250", PAD, sy + 26);
    ctx.textAlign = "center";
    ctx.fillText("1000 参考机", PAD + sw / 2, sy + 26);
    ctx.textAlign = "right";
    ctx.fillText("4000", PAD + sw, sy + 26);
    ctx.textAlign = "left";
  } else {
    ctx.fillStyle = "#f5efe9";
    ctx.font = `600 32px ${SANS}`;
    ctx.fillText("只跑了部分项目", PAD, 230);
    ctx.fillStyle = "#9a8f88";
    ctx.font = `400 18px ${SANS}`;
    ctx.fillText("不计总分", PAD, 266);
  }

  // 四大项
  const cats = ORDER.map((c) => record.categories.find((r) => r.category === c)).filter(
    (c): c is NonNullable<typeof c> => c != null,
  );
  const max = barMax(cats.map((c) => c.score));
  const bx = 600;
  const bw = W - PAD - bx;
  let y = 150;
  for (const c of cats) {
    ctx.fillStyle = "#f5efe9";
    ctx.font = `600 20px ${SANS}`;
    ctx.fillText(CATEGORY_NAMES[c.category], bx, y);
    ctx.textAlign = "right";
    if (c.score != null) {
      ctx.fillStyle = scoreHeat(c.score);
      ctx.font = `600 30px ${NUM}`;
      ctx.fillText(fmtScore(c.score), bx + bw, y + 2);
    } else {
      ctx.fillStyle = "#9a8f88";
      ctx.font = `400 16px ${SANS}`;
      ctx.fillText(fit(ctx, c.skipped ? `跳过:${c.skipped}` : UNKNOWN, bw - 90), bx + bw, y);
    }
    ctx.textAlign = "left";
    // 条
    const by = y + 16;
    ctx.fillStyle = "#241e1b";
    ctx.fillRect(bx, by, bw, 10);
    if (c.score != null) {
      ctx.fillStyle = scoreHeat(c.score);
      ctx.fillRect(bx, by, Math.max(3, (bw * Math.min(c.score, max)) / max), 10);
    }
    // 参考线
    const rx = bx + (bw * 1000) / max;
    ctx.fillStyle = "rgba(245,239,233,0.55)";
    ctx.fillRect(rx - 1, by - 4, 2, 18);
    y += 72;
  }
  ctx.fillStyle = "#6f645d";
  ctx.font = `400 13px ${SANS}`;
  ctx.fillText("竖线 = 参考机 1000 分,分数越高越好", bx, y - 22);

  // 配置摘要
  const top = 476;
  ctx.fillStyle = "#3a302b";
  ctx.fillRect(PAD, top - 26, W - PAD * 2, 1);
  const m = record.machine;
  const items: [string, string | null][] = [
    ["处理器", m.cpu],
    ["显卡", m.gpu],
    ["内存", m.memory],
    ["硬盘", m.disk],
    ["系统", m.os],
  ];
  const colW = (W - PAD * 2) / 2;
  items.forEach(([label, value], i) => {
    const cx = PAD + (i % 2) * colW;
    const cy = top + Math.floor(i / 2) * 44;
    ctx.fillStyle = "#9a8f88";
    ctx.font = `400 15px ${SANS}`;
    ctx.fillText(label, cx, cy + 10);
    ctx.fillStyle = "#f5efe9";
    ctx.font = `400 18px ${SANS}`;
    ctx.fillText(fit(ctx, value || UNKNOWN, colW - 90), cx + 64, cy + 10);
  });

  // 角落小字
  ctx.fillStyle = "#6f645d";
  ctx.font = `400 14px ${SANS}`;
  ctx.textAlign = "right";
  ctx.fillText("开源 · 无广告 · 不联网", W - PAD, H - 32);
  ctx.textAlign = "left";

  return canvas.toDataURL("image/png");
}
