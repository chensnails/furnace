// 代表性实测值:首页、历史列表、分享图挑哪几项来显示。id 对应 crates/bench 里各子项的 id。

import type { BenchRecord, Category, CategoryResult, MachineSummary, SubResult } from "./api";

/** 跑分顺序固定:处理器 → 内存 → 硬盘 → 显卡;结果页、历史、对比、分享图都按它排 */
export const BENCH_ORDER: Category[] = ["cpu", "memory", "disk", "gpu"];

/** 每个大项一个代表值:首页卡片、历史列表用 */
export const HEADLINE: Record<Category, string> = {
  cpu: "cpu.int.multi",
  memory: "mem.read",
  disk: "disk.seq.read",
  gpu: "gpu.render",
};

/** 分享图每个大项列的几项 */
export const KEY_METRICS: Record<Category, string[]> = {
  cpu: ["cpu.int.multi", "cpu.float.multi", "cpu.int.single"],
  memory: ["mem.read", "mem.write", "mem.latency"],
  disk: ["disk.seq.read", "disk.seq.write", "disk.rnd4k.read"],
  gpu: ["gpu.render", "gpu.compute"],
};

/** 空间紧的地方用的短名 */
const SHORT: Record<string, string> = {
  "cpu.int.single": "单核整数",
  "cpu.int.multi": "多核整数",
  "cpu.float.single": "单核浮点",
  "cpu.float.multi": "多核浮点",
  "mem.read": "读取",
  "mem.write": "写入",
  "mem.copy": "拷贝",
  "mem.latency": "延迟",
  "disk.seq.read": "顺序读",
  "disk.seq.write": "顺序写",
  "disk.rnd4k.read": "4K 随机读",
  "disk.rnd4k.write": "4K 随机写",
  "disk.rnd4k.read.t8": "4K 随机读(8 线程)",
  "disk.rnd4k.write.t8": "4K 随机写(8 线程)",
  "gpu.compute": "通用计算",
  "gpu.render": "3D 渲染",
};

export function shortName(s: SubResult): string {
  return SHORT[s.id] ?? s.name;
}

export function findSub(record: BenchRecord, category: Category, id: string): SubResult | undefined {
  return record.categories.find((c) => c.category === category)?.subtests.find((s) => s.id === id);
}

export function headline(record: BenchRecord, category: Category): SubResult | undefined {
  return findSub(record, category, HEADLINE[category]);
}

/** 代表值的短名(历史列表表头):多核整数 / 读取 / 顺序读 / 3D 渲染 */
export function headlineLabel(category: Category): string {
  return SHORT[HEADLINE[category]];
}

/** 中途跳过:带着跳过原因,又有跳过前测完的子项 */
export function isPartial(c: CategoryResult): boolean {
  return c.skipped != null && c.subtests.length > 0;
}

/** 结果页、分享图底部的配置摘要,五项固定顺序 */
export function machineRows(m: MachineSummary): [string, string | null][] {
  return [
    ["处理器", m.cpu],
    ["显卡", m.gpu],
    ["内存", m.memory],
    ["硬盘", m.disk],
    ["系统", m.os],
  ];
}

export function betterText(lowerIsBetter: boolean): string {
  return lowerIsBetter ? "越低越好" : "越高越好";
}
