// 代表性实测值:首页、历史列表、分享图挑哪几项来显示。id 对应 crates/bench 里各子项的 id。

import type { BenchRecord, Category, SubResult } from "./api";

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

export function betterText(lowerIsBetter: boolean): string {
  return lowerIsBetter ? "越低越好" : "越高越好";
}
