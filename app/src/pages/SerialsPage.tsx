import { useState } from "react";
import type { DeviceSerial, SerialInfo } from "../lib/api";
import { api } from "../lib/api";
import { copyText } from "../lib/clipboard";
import { errText, orUnknown } from "../lib/format";
import { IconAlert, IconCheck, IconCopy, IconFile } from "../components/Icons";
import { useToast } from "../components/Toast";

interface Props {
  info: SerialInfo | null;
  error: string | null;
  loading: boolean;
  onReload: () => void;
}

const actionClass =
  "flex items-center gap-1.5 rounded-md border border-ash-700 bg-ash-900 px-3 py-1.5 text-[13px] text-ash-400 transition-colors hover:border-ember hover:text-ember disabled:cursor-not-allowed disabled:text-hint disabled:hover:border-ash-700";

export default function SerialsPage({ info, error, loading, onReload }: Props) {
  const toast = useToast();
  const [exporting, setExporting] = useState(false);

  async function copyAll() {
    if (!info) return;
    const ok = await copyText(JSON.stringify(info, null, 2));
    toast({ text: ok ? "序列码 JSON 已复制" : "复制失败,剪贴板不可用", tone: ok ? "info" : "error" });
  }

  async function exportJson() {
    if (!info || exporting) return;
    setExporting(true);
    try {
      const path = await api.exportSerialJson(info);
      toast({
        text: "序列码已导出到下载文件夹",
        sub: path,
        action: { label: "定位文件", onClick: () => api.revealPath(path).catch(() => {}) },
      });
    } catch (e) {
      toast({ text: `导出失败:${errText(e)}`, tone: "error" });
    } finally {
      setExporting(false);
    }
  }

  const groups: { title: string; devices: DeviceSerial[] }[] = info
    ? [
        { title: "整机", devices: info.computer ? [info.computer] : [] },
        { title: "主板", devices: info.motherboard ? [info.motherboard] : [] },
        { title: "BIOS", devices: info.bios ? [info.bios] : [] },
        { title: "硬盘", devices: info.disks },
        { title: "内存", devices: info.memory },
        { title: "显示器", devices: info.displays },
      ]
    : [];

  return (
    <div className="page-in mx-auto h-full w-full max-w-[1040px] overflow-y-auto px-6 pt-5 pb-8">
      <div className="flex flex-wrap items-center gap-3">
        <h1 className="text-[22px] font-semibold">硬件序列码</h1>
        <span className="rounded-full border border-ember/40 bg-ember/10 px-2.5 py-1 text-xs text-heat-3">
          默认开启 · 敏感信息
        </span>
        {loading && <span className="text-xs text-ash-400">正在采集…</span>}
        <div className="ml-auto flex flex-wrap gap-2">
          <button className={actionClass} onClick={onReload} disabled={loading}>
            重新采集
          </button>
          <button className={actionClass} onClick={copyAll} disabled={!info}>
            <IconCopy className="h-4 w-4" />
            复制全部
          </button>
          <button className={actionClass} onClick={exportJson} disabled={!info || exporting}>
            <IconFile className="h-4 w-4" />
            {exporting ? "正在导出…" : "导出 JSON"}
          </button>
        </div>
      </div>

      <div className="mt-4 flex items-start gap-2.5 rounded-md border border-warn/40 bg-warn/10 px-4 py-3 text-[13px] leading-relaxed text-ash-400">
        <IconAlert className="mt-0.5 h-4 w-4 shrink-0 text-warn" />
        <div>
          序列号属于设备敏感信息。本页在程序启动时自动采集；配置收集端后会随普通配置上传到你指定的内网服务器。
          未配置服务器时仅保留在当前程序内存中。序列号不会写入跑分历史、分享图或普通配置复制。
        </div>
      </div>

      {error && (
        <div className="mt-4 rounded-md border border-fail/50 bg-fail/10 px-4 py-3 text-sm text-fail">
          读取序列码失败：{error}
        </div>
      )}

      {!info && !error && (
        <div className="mt-8 text-center text-ash-400">{loading ? "正在读取本机序列码…" : "暂无序列码数据"}</div>
      )}

      {info && (
        <>
          <div className="mt-4 grid gap-4 md:grid-cols-2">
            {groups.map((group) => (
              <SerialSection key={group.title} title={group.title} devices={group.devices} />
            ))}
          </div>
          {info.errors.length > 0 && (
            <div className="mt-4 rounded-md border border-fail/40 bg-fail/10 px-4 py-3 text-[13px] text-ash-400">
              {info.errors.map((item, index) => (
                <div key={index}>
                  {item.section}读取失败：{item.message}
                </div>
              ))}
            </div>
          )}
          <div className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-hint">
            <span>
              采集于 <span className="num">{orUnknown(info.collected_at)}</span>
            </span>
            <span>
              用时 <span className="num">{info.elapsed_ms}</span> ms
            </span>
            <span>CPU 与显卡通常没有可可靠读取的序列号接口，因此不采集。</span>
          </div>
        </>
      )}
    </div>
  );
}

function SerialSection({ title, devices }: { title: string; devices: DeviceSerial[] }) {
  return (
    <section className="overflow-hidden rounded-md border border-ash-800 bg-ash-900">
      <h2 className="flex items-center gap-2 border-b border-ash-800 px-4 py-2.5 text-[15px] font-semibold">
        <span className="h-3.5 w-[3px] rounded bg-ember" />
        {title}
        <span className="num ml-auto text-xs font-normal text-hint">{devices.length}</span>
      </h2>
      {devices.length === 0 ? (
        <div className="px-4 py-4 text-[13px] text-hint">未检测到设备</div>
      ) : (
        devices.map((device, index) => <SerialRow key={index} device={device} label={title} />)
      )}
    </section>
  );
}

function SerialRow({ device, label }: { device: DeviceSerial; label: string }) {
  const toast = useToast();
  const [copied, setCopied] = useState(false);

  async function copy() {
    if (!device.serial) return;
    const ok = await copyText(device.serial);
    if (!ok) {
      toast({ text: "复制失败,剪贴板不可用", tone: "error" });
      return;
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1200);
  }

  return (
    <div className={`border-b border-ash-800/70 px-4 py-3 last:border-b-0 ${device.serial ? "group" : ""}`}>
      <div className="mb-1 truncate text-xs text-ash-400" title={device.name ?? undefined}>
        {orUnknown(device.name)}
      </div>
      <div className="flex min-w-0 items-center gap-3">
        <span
          className={`num selectable min-w-0 flex-1 break-all text-[14px] ${device.serial ? "text-ink" : "text-hint"}`}
        >
          {device.serial ?? "未知（固件未提供）"}
        </span>
        <button
          onClick={copy}
          disabled={!device.serial}
          aria-label={`复制${label}序列号`}
          className={`flex shrink-0 items-center gap-1 rounded border px-1.5 py-px text-xs transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${
            copied ? "border-rise/50 text-rise" : "border-ash-700 text-ash-400 hover:border-ember hover:text-ember"
          }`}
        >
          {copied ? <IconCheck className="h-3.5 w-3.5" /> : <IconCopy className="h-3.5 w-3.5" />}
          {copied ? "已复制" : "复制"}
        </button>
      </div>
    </div>
  );
}
