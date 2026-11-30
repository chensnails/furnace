import { useState } from "react";
import type { HardwareInfo } from "../lib/api";
import { api } from "../lib/api";
import { copyText } from "../lib/clipboard";
import { errText } from "../lib/format";
import { IconCheck, IconCopy } from "./Icons";
import { useToast } from "./Toast";

/** 一键复制全部配置:用后端生成的纯文本,和命令行输出一致 */
export default function CopyAllButton({ info }: { info: HardwareInfo }) {
  const toast = useToast();
  const [copied, setCopied] = useState(false);

  async function copyAll() {
    try {
      const text = await api.hardwareText(info);
      if (await copyText(text)) {
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1500);
        toast({ text: "已复制全部配置,可以直接粘贴" });
      } else {
        toast({ text: "复制失败,剪贴板不可用", tone: "error" });
      }
    } catch (e) {
      toast({ text: `生成配置单失败:${errText(e)}`, tone: "error" });
    }
  }

  return (
    <button
      onClick={copyAll}
      className="flex shrink-0 items-center gap-1.5 rounded border border-ash-700 bg-ash-900 px-3 py-1.5 text-[13px] text-ink transition-colors hover:border-ember hover:text-ember"
    >
      {copied ? <IconCheck className="h-4 w-4" /> : <IconCopy className="h-4 w-4" />}
      {copied ? "已复制" : "一键复制全部配置"}
    </button>
  );
}
