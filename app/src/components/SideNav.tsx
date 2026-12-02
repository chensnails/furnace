import type { ReactNode } from "react";
import { FlameMark, IconDetail, IconHistory, IconInfo, IconOverview, IconRefresh, IconSerial } from "./Icons";

export type Tab = "home" | "detail" | "serials" | "history" | "about";

const MAIN: { key: Tab; label: string; icon: ReactNode }[] = [
  { key: "home", label: "总览", icon: <IconOverview /> },
  { key: "detail", label: "详情", icon: <IconDetail /> },
  { key: "serials", label: "序列码", icon: <IconSerial /> },
  { key: "history", label: "历史", icon: <IconHistory /> },
];

interface Props {
  active: Tab | null;
  /** 跑分中锁住导航 */
  locked: boolean;
  onNavigate: (t: Tab) => void;
  /** 手动重新采集硬件与遥测 */
  onRefresh: () => void;
  refreshing: boolean;
}

function NavItem({
  tab,
  label,
  icon,
  active,
  locked,
  onNavigate,
}: {
  tab: Tab;
  label: string;
  icon: ReactNode;
  active: boolean;
  locked: boolean;
  onNavigate: (t: Tab) => void;
}) {
  return (
    <button
      disabled={locked}
      onClick={() => onNavigate(tab)}
      aria-current={active ? "page" : undefined}
      title={locked && !active ? "跑分中,完成或取消后才能切换" : undefined}
      className={`group relative flex h-[58px] w-[60px] flex-col items-center justify-center gap-1 rounded-lg transition-colors disabled:cursor-not-allowed ${
        active
          ? "bg-ember/[0.13] text-ink"
          : locked
            ? "text-hint"
            : "text-ash-400 hover:bg-ash-900 hover:text-ink"
      }`}
    >
      {/* 选中:贴着栏左缘的一道炉火 */}
      <span
        className={`absolute top-3 bottom-3 -left-[6px] w-[3px] rounded-r transition-opacity ${
          active ? "opacity-100" : "opacity-0"
        }`}
        style={{ background: "linear-gradient(180deg, #ffaa40, #ff6a1a 55%, #96240c)" }}
      />
      <span
        className={`h-[22px] w-[22px] transition-colors ${
          active ? "text-ember" : locked ? "text-hint" : "text-ash-400 group-hover:text-ink"
        }`}
      >
        {icon}
      </span>
      <span className="text-xs leading-none tracking-[0.15em]">{label}</span>
    </button>
  );
}

/** 左侧图标栏 */
export default function SideNav({ active, locked, onNavigate, onRefresh, refreshing }: Props) {
  return (
    <nav
      aria-label="页面"
      className="relative flex w-[72px] shrink-0 flex-col items-center border-r border-ash-800 pt-3 pb-3"
      style={{ background: "linear-gradient(180deg, #171210 0%, #120f0d 60%, #160f0b 100%)" }}
    >
      {/* 栏底一点炉膛余光 */}
      <div
        className="pointer-events-none absolute inset-x-0 bottom-0 h-40"
        style={{ background: "radial-gradient(80% 60% at 50% 100%, rgba(255,106,26,0.10), transparent 70%)" }}
      />
      <div className="relative mb-2 flex h-12 w-12 items-center justify-center rounded-xl border border-ash-800 bg-ash-950 shadow-[inset_0_-10px_18px_-10px_rgba(255,106,26,0.45)]">
        <FlameMark className="h-7 w-7" />
      </div>
      <button
        type="button"
        onClick={onRefresh}
        disabled={locked || refreshing}
        title={locked ? "跑分中暂不能刷新" : "重新采集硬件与遥测数据"}
        className={`relative mb-3 flex h-[46px] w-[60px] flex-col items-center justify-center gap-0.5 rounded-lg transition-colors ${
          locked || refreshing
            ? "cursor-not-allowed text-hint"
            : "text-ash-400 hover:bg-ash-900 hover:text-ember"
        }`}
      >
        <IconRefresh className={`h-[18px] w-[18px] ${refreshing ? "animate-spin" : ""}`} />
        <span className="text-[11px] leading-none tracking-[0.1em]">{refreshing ? "刷新中" : "刷新"}</span>
      </button>
      <div className="relative flex flex-col items-center gap-1.5">
        {MAIN.map((t) => (
          <NavItem
            key={t.key}
            tab={t.key}
            label={t.label}
            icon={t.icon}
            active={active === t.key}
            locked={locked}
            onNavigate={onNavigate}
          />
        ))}
      </div>
      <div className="relative mt-auto">
        <NavItem
          tab="about"
          label="关于"
          icon={<IconInfo />}
          active={active === "about"}
          locked={locked}
          onNavigate={onNavigate}
        />
      </div>
    </nav>
  );
}
