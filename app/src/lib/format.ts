// 格式化:口径和后端纯文本配置单(crates/hwinfo/src/text.rs)保持一致

import type { Cache } from "./api";

export const UNKNOWN = "未知";

export function orUnknown(v: string | null | undefined): string {
  return v == null || v === "" ? UNKNOWN : v;
}

/** 值为 null 时返回 null,否则套格式函数 */
export function mapOr<T>(v: T | null | undefined, f: (x: T) => string): string | null {
  return v == null ? null : f(v);
}

function trimNumber(v: number, unit: string): string {
  // 三位数就不带小数(512.1 GB 显示成 512 GB)
  if (v >= 100 || Math.abs(v - Math.round(v)) < 0.05) return `${Math.round(v)} ${unit}`;
  return `${v.toFixed(1)} ${unit}`;
}

const UNITS = ["B", "KB", "MB", "GB", "TB"];

/** 按 1024 进位:内存容量 */
export function fmtBinary(bytes: number): string {
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  return trimNumber(v, UNITS[i]);
}

/** 按 1000 进位:硬盘容量,和厂商标称一致 */
export function fmtDecimal(bytes: number): string {
  let v = bytes;
  let i = 0;
  while (v >= 1000 && i < UNITS.length - 1) {
    v /= 1000;
    i++;
  }
  return trimNumber(v, UNITS[i]);
}

/** 显存:1 GB 以上四舍五入到整 GB(DXGI 报的值会扣掉保留区) */
export function fmtVram(bytes: number): string {
  const gib = bytes / 1024 ** 3;
  if (gib < 1) return fmtBinary(bytes);
  return `${Math.round(gib)} GB`;
}

export function fmtMhz(mhz: number): string {
  return `${(mhz / 1000).toFixed(2)} GHz`;
}

function fmtKb(kb: number): string {
  return kb >= 1024 && kb % 1024 === 0 ? `${kb / 1024} MB` : `${kb} KB`;
}

/** `L1 数据 16 × 48 KB` */
export function fmtCache(c: Cache): string {
  return `L${c.level} ${c.kind} ${c.count} × ${fmtKb(c.size_kb)}`;
}

export function fmtCoresThreads(cores: number | null, threads: number | null): string | null {
  if (cores == null && threads == null) return null;
  return `${cores ?? UNKNOWN} 核 / ${threads ?? UNKNOWN} 线程`;
}

export function fmtResolution(w: number | null, h: number | null): string | null {
  return w != null && h != null ? `${w}×${h}` : null;
}

export function fmtInch(v: number): string {
  return `${v.toFixed(1)} 英寸`;
}

/** 网卡速率:1000 Mbps 及以上换成 Gbps(2500 → 2.5 Gbps) */
export function fmtMbps(v: number): string {
  if (v < 1000) return `${v} Mbps`;
  return `${Number((v / 1000).toFixed(2))} Gbps`;
}

/** 网卡连接状态 + 速率 */
export function fmtLink(connected: boolean, speed: number | null): string {
  if (!connected) return "未连接";
  return speed != null ? `已连接 ${fmtMbps(speed)}` : "已连接";
}

export function fmtMts(v: number): string {
  return `${v} MT/s`;
}

// ---------------------------------------------------------------- 跑分数字

/** 原始数据:大数带千分位,小数按量级保留位数 */
export function fmtNumber(v: number): string {
  const a = Math.abs(v);
  if (a >= 1000) return Math.round(v).toLocaleString("en-US");
  if (a >= 100) return v.toFixed(0);
  if (a >= 10) return v.toFixed(1);
  return v.toFixed(2);
}

// ---------------------------------------------------------------- 时间

/** 后端时间是本地时间 `2026-11-30 10:56:56`,界面只显示到分钟 */
export function fmtDate(s: string): string {
  return s.length >= 16 ? s.slice(0, 16) : s || UNKNOWN;
}

function parseLocal(s: string): number {
  return new Date(s.replace(" ", "T")).getTime();
}

/** 两个时间之间的时长,如 `4 分 12 秒`;解析不了返回 null */
export function fmtDuration(start: string, end: string): string | null {
  const ms = parseLocal(end) - parseLocal(start);
  if (!Number.isFinite(ms) || ms < 0) return null;
  const sec = Math.round(ms / 1000);
  const m = Math.floor(sec / 60);
  return m > 0 ? `${m} 分 ${sec % 60} 秒` : `${sec} 秒`;
}

/** 已用时间 `03:12` */
export function fmtClock(sec: number): string {
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

// ---------------------------------------------------------------- 对比

/** 变化百分比;旧值为 0 或缺失时返回 null */
export function changePct(oldV: number | null, newV: number | null): number | null {
  if (oldV == null || newV == null || oldV === 0) return null;
  return ((newV - oldV) / oldV) * 100;
}
