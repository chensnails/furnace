import { useEffect, useState } from "react";
import type { AppInfo, AutostartStatus, UpdateInfo, UploadStatus } from "../lib/api";
import { api } from "../lib/api";
import { errText } from "../lib/format";
import { FlameMark, IconCheck, IconFolder, IconLink } from "../components/Icons";
import UploadStatusCard from "../components/UploadStatusCard";
import { useToast } from "../components/Toast";

const PRINCIPLES: [string, string][] = [
  ["本机优先", "不连接官方云服务；数据只发往你配置的收集端"],
  ["绿色即用", "单文件运行，不安装服务、不写驱动；管理员权限仅开机自启可选"],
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
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [updating, setUpdating] = useState(false);
  const [autostart, setAutostart] = useState<AutostartStatus | null>(null);
  const [autostartBusy, setAutostartBusy] = useState(false);

  useEffect(() => {
    let alive = true;
    api
      .appInfo()
      .then((i) => alive && setInfo(i))
      .catch((e) => alive && toast({ text: `读取版本信息失败:${errText(e)}`, tone: "error" }));
    api
      .autostartStatus()
      .then((s) => alive && setAutostart(s))
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [toast]);

  async function toggleAutostart() {
    setAutostartBusy(true);
    try {
      const next = await api.setAutostart(!autostart?.enabled);
      setAutostart(next);
      toast({
        text: next.enabled
          ? "已开启开机自启：登录后自动以管理员权限运行，不再弹窗"
          : "已关闭开机自启",
      });
    } catch (e) {
      toast({ text: `设置开机自启失败:${errText(e)}`, tone: "error" });
    } finally {
      setAutostartBusy(false);
    }
  }

  async function checkForUpdate() {
    setUpdating(true);
    try {
      const result = await api.checkUpdate();
      setUpdate(result);
      if (result.test_build) {
        toast({ text: "当前是固化配置测试包（-gl），仅测试使用，不支持自动更新", tone: "info" });
      }
    } catch (e) {
      toast({ text: `检查更新失败:${errText(e)}`, tone: "error" });
    } finally {
      setUpdating(false);
    }
  }

  async function installUpdate() {
    if (!update?.update_available) return;
    setUpdating(true);
    try {
      const downloaded = await api.downloadUpdate();
      await api.installUpdate(downloaded.path);
      toast({ text: "安装包已就绪，程序正在退出并完成替换" });
    } catch (e) {
      toast({ text: `更新失败:${errText(e)}`, tone: "error" });
    } finally {
      setUpdating(false);
    }
  }

  // 显示时去掉协议头;后端还没返回时先用固定地址
  const repoText = (info?.repository ?? "https://github.com/chensnails/furnace").replace(/^https?:\/\//, "");

  return (
    <div className="page-in mx-auto flex w-full max-w-[600px] flex-col items-center px-6 pt-12 pb-10 text-center">
      <div className="flex h-[76px] w-[76px] items-center justify-center rounded-2xl border border-ash-800 bg-ash-900 shadow-[inset_0_-16px_28px_-14px_rgba(255,106,26,0.5)]">
        <FlameMark className="h-11 w-11" />
      </div>
      <h1 className="mt-4 text-[26px] font-bold tracking-[0.12em]">炉大师</h1>
      <div className="num mt-1 text-[13px] text-hint">版本 {info?.version ?? "…"}</div>
      {info?.test_build && (
        <span className="mt-2 rounded border border-warn/50 px-2 py-0.5 text-xs text-warn">
          固化配置测试包（-gl）· 仅测试使用 · 不支持自动更新
        </span>
      )}

      <div className="mt-5 w-full rounded-md border border-ash-800 bg-ash-900 px-4 py-3 text-left">
        <div className="flex items-center gap-3">
          <div className="min-w-0 flex-1">
            <div className="font-semibold">版本更新</div>
            <div className="mt-0.5 text-[13px] text-ash-400">
              {update
                ? `当前 ${update.current_version} · 最新 ${update.latest_version}`
                : "更新源：GitHub Releases"}
            </div>
          </div>
          {update?.update_available ? (
            <button
              disabled={updating}
              onClick={installUpdate}
              className="shrink-0 rounded border border-ember/60 px-3 py-1.5 text-[13px] text-ember transition-colors hover:bg-ember/10 disabled:cursor-not-allowed disabled:text-hint"
            >
              {updating ? "更新中…" : "一键更新"}
            </button>
          ) : (
            <button
              disabled={updating}
              onClick={checkForUpdate}
              className="shrink-0 rounded border border-ash-700 px-3 py-1.5 text-[13px] text-ash-400 transition-colors hover:border-ember hover:text-ember disabled:cursor-not-allowed disabled:text-hint"
            >
              {updating ? "检查中…" : "检查更新"}
            </button>
          )}
        </div>
        {update && (
          <p className="mt-2 line-clamp-2 text-xs text-hint">
            {update.test_build
              ? "测试固化包请前往 GitHub Releases 下载正式版后手动替换。"
              : update.update_available
                ? `发现新版本 ${update.asset_name ?? ""}，下载后将自动替换并重启。`
                : "已是最新版本。"}
          </p>
        )}
      </div>

      <div className="mt-3 w-full rounded-md border border-ash-800 bg-ash-900 px-4 py-3 text-left">
        <div className="flex items-center gap-3">
          <div className="min-w-0 flex-1">
            <div className="font-semibold">开机自启动</div>
            <div className="mt-0.5 text-[13px] text-ash-400">
              登录后自动以管理员权限运行，便于读取 SATA 硬盘健康数据
            </div>
          </div>
          <button
            disabled={autostartBusy}
            onClick={toggleAutostart}
            className={`shrink-0 rounded border px-3 py-1.5 text-[13px] transition-colors disabled:cursor-not-allowed disabled:text-hint ${
              autostart?.enabled
                ? "border-ash-700 text-ash-400 hover:border-ember hover:text-ember"
                : "border-ember/60 text-ember hover:bg-ember/10"
            }`}
          >
            {autostartBusy ? "处理中…" : autostart?.enabled ? "关闭自启" : "开启自启"}
          </button>
        </div>
        <p className="mt-2 text-xs leading-relaxed text-hint">
          {autostart?.enabled
            ? `已启用${autostart.admin ? "（最高权限）" : ""}；首次开启需在 Windows 弹窗中确认一次，之后自动启动不再弹窗。`
            : "开启时会请求一次 Windows 管理员授权（用于创建计划任务），不是每次启动都弹窗。"}
          {autostart?.error && ` 查询异常：${autostart.error}`}
          {autostart?.enabled && !autostart.path_matches && " 当前程序路径已变化，建议关闭后重新开启。"}
        </p>
      </div>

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
