// 内联 SVG 图标,不引图标库

interface P {
  className?: string;
}

const base = {
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.7,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

/** 品牌火苗:炉口里的一簇火 */
export function FlameMark({ className }: P) {
  return (
    <svg viewBox="0 0 24 24" className={className} aria-hidden>
      <defs>
        <linearGradient id="flame-g" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffe7be" />
          <stop offset="0.5" stopColor="#ff6a1a" />
          <stop offset="1" stopColor="#96240c" />
        </linearGradient>
      </defs>
      <path
        fill="url(#flame-g)"
        d="M12 2c1.2 3.6 5.5 6 5.5 11a5.5 5.5 0 0 1-11 0c0-2.4 1.2-3.9 2.3-5 .2 1.6 1 2.6 2 3 .1-3.6 .6-6.2 1.2-9z"
      />
      <path fill="#0f0d0c" d="M12 12.5c.9 1.5 2.3 2.4 2.3 4.2a2.3 2.3 0 0 1-4.6 0c0-1.4.9-2.4 2.3-4.2z" />
      <rect x="4" y="21" width="16" height="1.5" fill="#ff6a1a" />
    </svg>
  );
}

export function IconCopy({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="8" y="8" width="12" height="12" rx="2" />
      <path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2" />
    </svg>
  );
}

export function IconCheck({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M5 12.5l4.5 4.5L19 7.5" />
    </svg>
  );
}

export function IconChevron({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M9 6l6 6-6 6" />
    </svg>
  );
}

export function IconArrowLeft({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M19 12H5M11 6l-6 6 6 6" />
    </svg>
  );
}

export function IconTrash({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3" />
    </svg>
  );
}

export function IconImage({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M3 16l5-5 4 4 3-3 6 6" />
      <circle cx="16" cy="9" r="1.5" />
    </svg>
  );
}

export function IconFile({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M14 3H6a1 1 0 0 0-1 1v16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1V8z" />
      <path d="M14 3v5h5M9 13h6M9 17h6" />
    </svg>
  );
}

export function IconFolder({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M3 7a1 1 0 0 1 1-1h5l2 2h9a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1z" />
    </svg>
  );
}

export function IconAlert({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M12 3l10 18H2z" />
      <path d="M12 10v5M12 18v.01" />
    </svg>
  );
}

export function IconCpu({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="6" y="6" width="12" height="12" rx="1.5" />
      <rect x="9.5" y="9.5" width="5" height="5" />
      <path d="M9 2v4M15 2v4M9 18v4M15 18v4M2 9h4M2 15h4M18 9h4M18 15h4" />
    </svg>
  );
}

export function IconGpu({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M2 6h18a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H6v3" />
      <circle cx="10" cy="12" r="3" />
      <path d="M16 10h2M16 14h2" />
    </svg>
  );
}

export function IconMemory({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="2" y="7" width="20" height="9" rx="1" />
      <path d="M6 10.5v2M10 10.5v2M14 10.5v2M18 10.5v2M5 16v3M9 16v3M15 16v3M19 16v3" />
    </svg>
  );
}

export function IconDisk({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="3" y="4" width="18" height="16" rx="2" />
      <circle cx="12" cy="11" r="4" />
      <path d="M12 11l4.5 6M7 17h.01" />
    </svg>
  );
}

export function IconBoard({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="3" y="3" width="18" height="18" rx="1.5" />
      <rect x="7" y="7" width="6" height="6" />
      <path d="M16 7h2M16 10h2M7 17h10M16 13h2" />
    </svg>
  );
}

export function IconDisplay({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="2" y="4" width="20" height="13" rx="1.5" />
      <path d="M9 21h6M12 17v4" />
    </svg>
  );
}

export function IconNet({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="4" y="9" width="16" height="11" rx="1" />
      <path d="M8 9V5h8v4M8 13v3M11 13v3M14 13v3M17 13v3" />
    </svg>
  );
}

export function IconAudio({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M4 9h4l5-4v14l-5-4H4z" />
      <path d="M16.5 9a4 4 0 0 1 0 6M19 6.5a8 8 0 0 1 0 11" />
    </svg>
  );
}

export function IconOs({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="3" y="4" width="18" height="16" rx="1.5" />
      <path d="M3 8h18M6 6h.01M8.5 6h.01" />
    </svg>
  );
}

export function IconBattery({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="2" y="7" width="18" height="10" rx="1.5" />
      <path d="M22 11v2M6 10v4M9.5 10v4" />
    </svg>
  );
}

export function IconPc({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="2" y="4" width="14" height="11" rx="1" />
      <path d="M6 19h6M9 15v4M19 4h3v16h-3z" />
    </svg>
  );
}

/** 导航:总览(一张配置单) */
export function IconOverview({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="4" y="3" width="16" height="18" rx="2" />
      <path d="M8 8h8M8 12h8M8 16h5" />
    </svg>
  );
}

/** 导航:详情(分类明细) */
export function IconDetail({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M9 6h11M9 12h11M9 18h11" />
      <rect x="3.5" y="4.5" width="3" height="3" rx="0.5" />
      <rect x="3.5" y="10.5" width="3" height="3" rx="0.5" />
      <rect x="3.5" y="16.5" width="3" height="3" rx="0.5" />
    </svg>
  );
}

/** 导航:设备标识 */
export function IconSerial({ className }: P) {
  return (
    <svg {...base} className={className}>
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M7 8v8M10 8v8M13 8v8M16 8v5M19 8v8" />
    </svg>
  );
}

/** 导航:历史 */
export function IconHistory({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M3.5 12a8.5 8.5 0 1 0 2.5-6" />
      <path d="M3 4v4h4M12 7.5V12l3 2" />
    </svg>
  );
}

/** 导航:关于 */
export function IconInfo({ className }: P) {
  return (
    <svg {...base} className={className}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5.5M12 7.5v.01" />
    </svg>
  );
}

/** 手动刷新硬件与遥测 */
export function IconRefresh({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M20 11a8 8 0 1 0-2.3 5.7" />
      <path d="M20 4v7h-7" />
    </svg>
  );
}

export function IconLink({ className }: P) {
  return (
    <svg {...base} className={className}>
      <path d="M14 4h6v6M20 4l-9 9" />
      <path d="M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" />
    </svg>
  );
}
