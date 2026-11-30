import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";

export interface ToastMsg {
  text: string;
  /** 额外的一行小字,如文件路径 */
  sub?: string;
  tone?: "info" | "error";
  action?: { label: string; onClick: () => void };
}

const Ctx = createContext<(m: ToastMsg) => void>(() => {});

export function useToast() {
  return useContext(Ctx);
}

export function ToastProvider({ children }: { children: ReactNode }) {
  const [msg, setMsg] = useState<(ToastMsg & { key: number }) | null>(null);
  const timer = useRef<number | undefined>(undefined);

  const show = useCallback((m: ToastMsg) => {
    window.clearTimeout(timer.current);
    setMsg({ ...m, key: Date.now() });
    // 带按钮的多留一会儿
    timer.current = window.setTimeout(() => setMsg(null), m.action ? 8000 : 3000);
  }, []);

  useEffect(() => () => window.clearTimeout(timer.current), []);

  return (
    <Ctx.Provider value={show}>
      {children}
      <div className="pointer-events-none fixed inset-x-0 bottom-10 z-50 flex justify-center px-4">
        {msg && (
          <div
            key={msg.key}
            role="status"
            className={`page-in pointer-events-auto flex max-w-[640px] min-w-0 items-center gap-4 rounded-md border bg-ash-850/95 px-4 py-2.5 shadow-[0_12px_40px_-12px_rgba(0,0,0,0.8)] ${
              msg.tone === "error" ? "border-fail/50" : "border-ash-700"
            }`}
          >
            <span
              className={`h-2 w-2 shrink-0 rounded-full ${msg.tone === "error" ? "bg-fail" : "bg-ember"}`}
            />
            <div className="min-w-0">
              <div className="text-[13px]">{msg.text}</div>
              {msg.sub && <div className="selectable truncate text-xs text-ash-400">{msg.sub}</div>}
            </div>
            {msg.action && (
              <button
                className="shrink-0 rounded border border-ash-600 px-2.5 py-1 text-xs text-ink hover:border-ember hover:text-ember"
                onClick={() => {
                  msg.action?.onClick();
                  setMsg(null);
                }}
              >
                {msg.action.label}
              </button>
            )}
            <button
              className="shrink-0 text-xs text-ash-400 hover:text-ink"
              onClick={() => setMsg(null)}
              aria-label="关闭提示"
            >
              ✕
            </button>
          </div>
        )}
      </div>
    </Ctx.Provider>
  );
}
