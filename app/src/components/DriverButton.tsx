import { api } from "../lib/api";
import { errText } from "../lib/format";
import { IconLink } from "./Icons";
import { useToast } from "./Toast";

/** 显卡旁的小按钮:用浏览器打开厂商官网的驱动下载页(地址写死在后端,程序本身不联网) */
export default function DriverButton({ vendor }: { vendor: string }) {
  const toast = useToast();
  return (
    <button
      onClick={() =>
        api.openDriverPage(vendor).catch((e) => toast({ text: `打开驱动下载页失败:${errText(e)}`, tone: "error" }))
      }
      title={`在浏览器中打开 ${vendor} 官网`}
      className="inline-flex shrink-0 items-center gap-1 rounded border border-ash-700 px-1.5 py-px text-xs text-ash-400 transition-colors hover:border-ember hover:text-ember"
    >
      <IconLink className="h-3.5 w-3.5" />
      下载最新驱动
    </button>
  );
}
