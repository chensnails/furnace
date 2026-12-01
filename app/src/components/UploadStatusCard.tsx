import type { UploadStatus } from "../lib/api";
import { IconAlert, IconCheck } from "./Icons";

interface Props {
  status: UploadStatus | null;
  onUpload?: () => void;
  detailed?: boolean;
}

const TITLES = {
  disabled: "收集端上传未启用",
  idle: "收集端已配置",
  uploading: "正在上传本机配置",
  success: "已上传到收集端",
  error: "上传失败",
};

export default function UploadStatusCard({ status, onUpload, detailed = false }: Props) {
  if (!status) return null;
  const tone =
    status.state === "error"
      ? "border-fail/40 bg-fail/5 text-fail"
      : status.state === "success"
        ? "border-ember/40 bg-ember/5 text-ink"
        : status.state === "uploading"
          ? "border-warn/40 bg-warn/5 text-ink"
          : "border-ash-800 bg-ash-900 text-ash-400";

  return (
    <section className={`rounded-md border px-4 py-3 text-[13px] ${tone}`} aria-live="polite">
      <div className="flex items-start gap-2.5">
        {status.state === "success" ? (
          <IconCheck className="mt-0.5 h-4 w-4 shrink-0 text-ember" />
        ) : (
          <IconAlert className="mt-0.5 h-4 w-4 shrink-0" />
        )}
        <div className="min-w-0 flex-1">
          <div className="font-semibold">{TITLES[status.state]}</div>
          <div className="mt-1 break-words text-ash-400">{status.message}</div>
          {detailed && status.server_url && (
            <div className="num mt-2 break-all text-hint">收集端：{status.server_url}</div>
          )}
          {detailed && status.config_path && (
            <div className="num mt-1 break-all text-hint">配置：{status.config_path}</div>
          )}
          {detailed && status.client_id && (
            <div className="num mt-1 break-all text-hint">客户端编号：{status.client_id}</div>
          )}
          {detailed && status.last_upload_at && (
            <div className="num mt-1 text-hint">最近上传：{status.last_upload_at}</div>
          )}
        </div>
        {onUpload && status.configured && status.state !== "uploading" && status.state !== "disabled" && (
          <button
            onClick={onUpload}
            className="shrink-0 rounded border border-ash-700 px-2.5 py-1 text-ash-300 transition-colors hover:border-ember hover:text-ember"
          >
            {status.state === "error" ? "重试上传" : "立即上传"}
          </button>
        )}
      </div>
    </section>
  );
}
