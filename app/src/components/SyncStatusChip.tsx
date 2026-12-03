import { useEffect, useRef, useState } from "react";
import type { UploadStatus } from "../lib/api";
import { IconAlert, IconCheck, IconRefresh } from "./Icons";

interface Props {
  status: UploadStatus | null;
  /** 手动同步一次本机信息 */
  onSync: () => void;
}

type Tone = "ok" | "busy" | "fail" | "off";

interface View {
  tone: Tone;
  label: string;
  detail: string;
}

const DOT: Record<Tone, string> = {
  ok: "bg-rise",
  busy: "bg-ember animate-pulse",
  fail: "bg-fail",
  off: "bg-ash-600",
};

const TEXT: Record<Tone, string> = {
  ok: "text-ink",
  busy: "text-ink",
  fail: "text-fail",
  off: "text-ash-400",
};

function describe(status: UploadStatus | null): View {
  if (!status) return { tone: "off", label: "同步状态", detail: "正在读取本机同步状态…" };
  // 没配置收集端时状态可能带着错误信息回来，这里统一按“未配置”展示
  if (!status.configured) {
    const missing = /os error 2|找不到/.test(status.message);
    return {
      tone: "off",
      label: "未配置",
      detail: missing
        ? "未找到收集端配置（furnace-upload.json），本机信息仅在本地查看。"
        : status.message,
    };
  }
  switch (status.state) {
    case "success":
      return { tone: "ok", label: "已同步", detail: status.message };
    case "uploading":
      return { tone: "busy", label: "同步中…", detail: status.message };
    case "error":
      return { tone: "fail", label: "同步失败", detail: status.message };
    case "disabled":
      return { tone: "off", label: "未连接", detail: status.message };
    default:
      return { tone: "off", label: status.configured ? "待同步" : "未连接", detail: status.message };
  }
}

/**
 * 右上角同步状态:一眼看出本机信息是否已同步到你指定的收集端。
 * 点开看收集端、最近同步时间与客户端编号,并可手动同步。
 */
export default function SyncStatusChip({ status, onSync }: Props) {
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const view = describe(status);
  const canSync = status != null && status.configured && status.state !== "uploading" && status.state !== "disabled";
  const retry = status?.configured && status.state === "error";
  const hasDetail = Boolean(
    status?.server_url || status?.last_upload_at || status?.client_id || status?.change_count != null,
  );

  useEffect(() => {
    if (!open) return;
    function onPointerDown(event: MouseEvent) {
      if (!box.current?.contains(event.target as Node)) setOpen(false);
    }
    function onKey(event: KeyboardEvent) {
      if (event.key === "Escape") setOpen(false);
    }
    document.addEventListener("mousedown", onPointerDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div ref={box} className="relative">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        aria-expanded={open}
        aria-label={`同步状态：${view.label}`}
        title={view.detail}
        className={`flex h-7 items-center gap-2 rounded-full border border-ash-800 bg-ash-900/80 px-3 text-xs transition-colors hover:border-ember/60 ${TEXT[view.tone]}`}
      >
        <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${DOT[view.tone]}`} />
        <span className="whitespace-nowrap">{view.label}</span>
        {view.tone === "ok" && status?.last_upload_at && (
          <span className="num text-hint">{status.last_upload_at.slice(11, 16)}</span>
        )}
      </button>

      {open && (
        <div
          role="dialog"
          aria-label="同步详情"
          className="absolute top-full right-0 z-30 mt-2 w-[320px] rounded-md border border-ash-800 bg-ash-900 px-4 py-3 text-[13px] shadow-[0_18px_40px_-18px_rgba(0,0,0,0.9)]"
        >
          <div className="flex items-center gap-2">
            <span className={`h-1.5 w-1.5 shrink-0 rounded-full ${DOT[view.tone]}`} />
            <span className={`font-semibold ${TEXT[view.tone]}`}>{view.label}</span>
            {view.tone === "ok" && <IconCheck className="h-3.5 w-3.5 text-rise" />}
            {view.tone === "fail" && <IconAlert className="h-3.5 w-3.5 text-fail" />}
          </div>
          <p className="mt-1.5 break-words text-ash-400">{view.detail}</p>

          <dl className={`mt-2.5 space-y-1.5 text-xs ${hasDetail ? "border-t border-ash-800 pt-2.5" : "hidden"}`}>
            {status?.server_url && (
              <div className="flex gap-2">
                <dt className="w-16 shrink-0 text-hint">收集端</dt>
                <dd className="num min-w-0 flex-1 break-all text-ash-400">{status.server_url}</dd>
              </div>
            )}
            {status?.last_upload_at && (
              <div className="flex gap-2">
                <dt className="w-16 shrink-0 text-hint">最近同步</dt>
                <dd className="num min-w-0 flex-1 text-ash-400">{status.last_upload_at}</dd>
              </div>
            )}
            {status?.client_id && (
              <div className="flex gap-2">
                <dt className="w-16 shrink-0 text-hint">客户端编号</dt>
                <dd className="num min-w-0 flex-1 break-all text-ash-400">{status.client_id}</dd>
              </div>
            )}
            {status?.change_count != null && (
              <div className="flex gap-2">
                <dt className="w-16 shrink-0 text-hint">本次变更</dt>
                <dd className="num min-w-0 flex-1 text-ash-400">{status.change_count} 项</dd>
              </div>
            )}
          </dl>

          <div className="mt-3 flex items-center justify-between gap-3">
            <span className="text-xs text-hint">
              {status?.configured ? "随程序运行自动同步" : "未配置收集端，仅本机查看"}
            </span>
            <button
              type="button"
              disabled={!canSync}
              onClick={() => {
                onSync();
                setOpen(false);
              }}
              className="flex shrink-0 items-center gap-1.5 rounded border border-ash-700 px-2.5 py-1 text-xs text-ash-400 transition-colors hover:border-ember hover:text-ember disabled:cursor-not-allowed disabled:text-hint disabled:hover:border-ash-700"
            >
              <IconRefresh className={`h-3.5 w-3.5 ${status?.state === "uploading" ? "animate-spin" : ""}`} />
              {retry ? "重试同步" : "立即同步"}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}
