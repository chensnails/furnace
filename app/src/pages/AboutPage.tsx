import { useEffect, useState } from "react";
import type { AppInfo, UploadStatus } from "../lib/api";
import { api } from "../lib/api";
import { errText } from "../lib/format";
import { FlameMark, IconCheck, IconFolder, IconLink } from "../components/Icons";
import UploadStatusCard from "../components/UploadStatusCard";
import { useToast } from "../components/Toast";

const PRINCIPLES: [string, string][] = [
  ["本机优先", "不连接官方云服务；数据只发往你配置的收集端"],
  ["绿色即用", "单文件运行，不安装服务、不写驱动、不需要管理员权限"],
  ["随开随传", "打开程序即按配置上传，关闭或从托盘退出后即停止"],
  ["默认采集序列码", "配置收集端后随全量详细配置一起上传"],
  ["本机系统清单", "IP、MAC、程序与补丁仅发送到你配置的服务器"],
];

interface Props {
  uploadStatus: UploadStatus | null;
  onUpload: () => void;
}

export default function AboutPage({ uploadStatus, onUpload }: Props) {
  const toast = useToast();
  const [info, setInfo] = useState<AppInfo | null>(null);

  useEffect(() => {
    let alive = true;
    api
      .appInfo()
      .then((i) => alive && setInfo(i))
      .catch((e) => alive && toast({ text: `读取版本信息失败:${errText(e)}`, tone: "error" }));
    return () => {
      alive = false;
    };
  }, [toast]);

  // 显示时去掉协议头;后端还没返回时先用固定地址
  const repoText = (info?.repository ?? "https://github.com/chensnails/furnace").replace(/^https?:\/\//, "");

  return (
    <div className="page-in mx-auto flex w-full max-w-[600px] flex-col items-center px-6 pt-12 pb-10 text-center">
      <div className="flex h-[76px] w-[76px] items-center justify-center rounded-2xl border border-ash-800 bg-ash-900 shadow-[inset_0_-16px_28px_-14px_rgba(255,106,26,0.5)]">
        <FlameMark className="h-11 w-11" />
      </div>
      <h1 className="mt-4 text-[26px] font-bold tracking-[0.12em]">炉大师</h1>
      <div className="num mt-1 text-[13px] text-hint">版本 {info?.version ?? "…"}</div>
      <p className="mt-4 text-[15px] text-ash-400">开源、无广告的电脑配置查看、跑分与内网资产上报工具</p>
      <p className="mt-2 text-[13px] text-hint">
        基于 <span className="num text-ash-400">eternity4719/furnace</span> 二次开发
      </p>

      <button
        onClick={() =>
          api.openRepository().catch((e) => toast({ text: `打开浏览器失败:${errText(e)}`, tone: "error" }))
        }
        className="group mt-5 flex items-center gap-2 rounded-md border border-ash-800 bg-ash-900 px-4 py-2 transition-colors hover:border-ember"
      >
        <IconLink className="h-4 w-4 text-ember" />
        <span className="num text-ink underline decoration-ash-600 underline-offset-4 group-hover:text-ember group-hover:decoration-ember">
          {repoText}
        </span>
        <span className="text-xs text-hint">在浏览器中打开</span>
      </button>

      <div className="mt-6 w-full text-left">
        <UploadStatusCard status={uploadStatus} onUpload={onUpload} detailed />
      </div>

      <ul className="mt-8 grid w-full grid-cols-2 gap-x-6 gap-y-4 text-left">
        {PRINCIPLES.map(([title, desc]) => (
          <li key={title} className="flex gap-2.5">
            <span className="mt-[3px] flex h-4 w-4 shrink-0 items-center justify-center rounded-full bg-ember/15 text-ember">
              <IconCheck className="h-3 w-3" />
            </span>
            <div className="min-w-0">
              <div className="font-semibold">{title}</div>
              <div className="text-[13px] text-ash-400">{desc}</div>
            </div>
          </li>
        ))}
      </ul>

      <dl className="mt-8 w-full divide-y divide-ash-800 rounded-md border border-ash-800 bg-ash-900 text-left">
        <div className="flex items-center gap-4 px-4 py-3">
          <dt className="w-16 shrink-0 text-[13px] text-ash-400">数据位置</dt>
          <dd className="num selectable min-w-0 flex-1 text-[13px] break-all">
            {info ? (info.data_dir ?? "未知") : "…"}
          </dd>
          <button
            disabled={!info?.data_dir}
            onClick={() =>
              api.openDataDir().catch((e) => toast({ text: `打开文件夹失败:${errText(e)}`, tone: "error" }))
            }
            className="flex shrink-0 items-center gap-1.5 rounded border border-ash-700 px-2.5 py-1 text-[13px] text-ash-400 transition-colors hover:border-ember hover:text-ember disabled:cursor-not-allowed disabled:text-hint disabled:hover:border-ash-700"
          >
            <IconFolder className="h-4 w-4" />
            打开文件夹
          </button>
        </div>
        <div className="flex items-center gap-4 px-4 py-3">
          <dt className="w-16 shrink-0 text-[13px] text-ash-400">上传状态</dt>
          <dd className="text-[13px]">
            {info
              ? info.agent.running
                ? "已配置收集端，随程序运行"
                : "未配置（仅本机查看）"
              : "…"}
          </dd>
        </div>
        <div className="flex items-center gap-4 px-4 py-3">
          <dt className="w-16 shrink-0 text-[13px] text-ash-400">许可证</dt>
          <dd className="text-[13px]">MIT</dd>
        </div>
        <div className="flex items-center gap-4 px-4 py-3">
          <dt className="w-16 shrink-0 text-[13px] text-ash-400">测试方法</dt>
          <dd className="text-[13px]">
            测试方法说明见项目主页的 <span className="num text-ink">docs/benchmarks.md</span>
          </dd>
        </div>
      </dl>
    </div>
  );
}
