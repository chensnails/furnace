import { FlameMark } from "./Icons";

export type Tab = "home" | "detail" | "history";

const TABS: { key: Tab; label: string }[] = [
  { key: "home", label: "总览" },
  { key: "detail", label: "配置详情" },
  { key: "history", label: "历史记录" },
];

interface Props {
  active: Tab | null;
  /** 跑分中锁住导航 */
  locked: boolean;
  onNavigate: (t: Tab) => void;
}

export default function TopBar({ active, locked, onNavigate }: Props) {
  return (
    <header className="relative flex h-12 shrink-0 items-center gap-8 border-b border-ash-800 bg-ash-950 px-6">
      <div className="flex items-center gap-2">
        <FlameMark className="h-6 w-6" />
        <span className="text-[17px] font-bold tracking-[0.12em]">炉大师</span>
      </div>
      <nav className="flex h-full items-stretch gap-1" aria-label="页面">
        {TABS.map((t) => {
          const on = active === t.key;
          return (
            <button
              key={t.key}
              disabled={locked}
              onClick={() => onNavigate(t.key)}
              aria-current={on ? "page" : undefined}
              className={`relative px-3 text-[13px] transition-colors disabled:cursor-not-allowed ${
                on ? "text-ink" : "text-ash-400 hover:text-ink disabled:hover:text-ash-400"
              } ${locked && !on ? "opacity-40" : ""}`}
            >
              {t.label}
              {/* 当前页底下一道炉火色 */}
              <span
                className={`absolute inset-x-3 -bottom-px h-[2px] transition-opacity ${on ? "opacity-100" : "opacity-0"}`}
                style={{ background: "linear-gradient(90deg, #96240c, #ff6a1a 60%, #ffaa40)" }}
              />
            </button>
          );
        })}
      </nav>
      {locked && <span className="ml-auto text-xs text-ash-400">跑分中,完成或取消后才能切换页面</span>}
    </header>
  );
}
