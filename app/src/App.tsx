import { useCallback, useEffect, useState } from "react";
import type { BenchOptions, BenchRecord, HardwareInfo } from "./lib/api";
import { api } from "./lib/api";
import TopBar, { type Tab } from "./components/TopBar";
import { ToastProvider, useToast } from "./components/Toast";
import { BENCH_ORDER, type UiBenchOptions } from "./components/BenchOptionsPanel";
import HomePage from "./pages/HomePage";
import DetailPage from "./pages/DetailPage";
import BenchPage from "./pages/BenchPage";
import ResultPage from "./pages/ResultPage";
import HistoryPage from "./pages/HistoryPage";

type Page =
  | { name: Tab }
  | { name: "bench" }
  | { name: "result"; record: BenchRecord; from: "bench" | "history" | "home" };

function errText(e: unknown): string {
  return typeof e === "string" ? e : e instanceof Error ? e.message : String(e);
}

export default function App() {
  return (
    <ToastProvider>
      <Shell />
    </ToastProvider>
  );
}

function Shell() {
  const toast = useToast();
  const [page, setPage] = useState<Page>({ name: "home" });

  const [info, setInfo] = useState<HardwareInfo | null>(null);
  const [infoError, setInfoError] = useState<string | null>(null);
  const [history, setHistory] = useState<BenchRecord[] | null>(null);
  const [historyError, setHistoryError] = useState<string | null>(null);

  const [opts, setOpts] = useState<UiBenchOptions>({
    categories: BENCH_ORDER,
    diskRoot: null,
    sizeMb: 1024,
    gpuIndex: null,
  });
  const [bench, setBench] = useState<{ options: BenchOptions; token: number } | null>(null);
  const [locked, setLocked] = useState(false);

  const loadInfo = useCallback(() => {
    setInfoError(null);
    api
      .getHardwareInfo()
      .then(setInfo)
      .catch((e) => setInfoError(errText(e)));
  }, []);

  const loadHistory = useCallback(() => {
    setHistoryError(null);
    api
      .listHistory()
      .then(setHistory)
      .catch((e) => setHistoryError(errText(e)));
  }, []);

  useEffect(() => {
    loadInfo();
    loadHistory();
  }, [loadInfo, loadHistory]);

  function startBench() {
    const options: BenchOptions = {
      categories: opts.categories,
      disk_dir: opts.diskRoot,
      disk_size_mb: opts.sizeMb,
      gpu_index: opts.gpuIndex,
      quick: false,
    };
    setBench({ options, token: Date.now() });
    setLocked(true);
    setPage({ name: "bench" });
  }

  function navigate(t: Tab) {
    if (locked) return;
    if (t === "history") loadHistory();
    setPage({ name: t });
  }

  const activeTab: Tab | null =
    page.name === "bench"
      ? "home"
      : page.name === "result"
        ? page.from === "history"
          ? "history"
          : "home"
        : page.name;

  const latest = history?.[0] ?? null;

  return (
    <div className="flex h-full flex-col">
      <TopBar active={activeTab} locked={locked} onNavigate={navigate} />
      <main className="forge-glow min-h-0 flex-1 overflow-x-hidden overflow-y-auto">
        {page.name === "home" && (
          <HomePage
            info={info}
            infoError={infoError}
            onRetryInfo={loadInfo}
            latest={latest}
            opts={opts}
            setOpts={setOpts}
            onStart={startBench}
            onOpenResult={(record) => setPage({ name: "result", record, from: "home" })}
            onOpenDetail={() => navigate("detail")}
          />
        )}
        {page.name === "detail" && <DetailPage info={info} infoError={infoError} onRetryInfo={loadInfo} />}
        {page.name === "bench" && bench && (
          <BenchPage
            options={bench.options}
            token={bench.token}
            onFinished={(record) => {
              setLocked(false);
              setHistory((h) => [record, ...(h ?? []).filter((x) => x.id !== record.id)]);
              setPage({ name: "result", record, from: "bench" });
            }}
            onCancelled={() => {
              setLocked(false);
              setPage({ name: "home" });
              toast({ text: "已取消,测试文件已清理" });
            }}
            onFailed={() => setLocked(false)}
            onExit={() => setPage({ name: "home" })}
          />
        )}
        {page.name === "result" && (
          <ResultPage
            key={page.record.id}
            record={page.record}
            back={
              page.from === "history"
                ? { label: "返回历史记录", onClick: () => navigate("history") }
                : page.from === "home"
                  ? { label: "返回总览", onClick: () => navigate("home") }
                  : undefined
            }
          />
        )}
        {page.name === "history" && (
          <HistoryPage
            records={history}
            error={historyError}
            onReload={loadHistory}
            onOpen={(record) => setPage({ name: "result", record, from: "history" })}
            onDelete={async (id) => {
              await api.deleteHistory(id);
              setHistory((h) => (h ?? []).filter((x) => x.id !== id));
            }}
            onGoHome={() => navigate("home")}
          />
        )}
      </main>
      <footer className="flex h-7 shrink-0 items-center border-t border-ash-800 bg-ash-950 px-6 text-xs text-hint">
        开源 · 无广告 · 不联网 · 与鲁大师及其公司无关
      </footer>
    </div>
  );
}
