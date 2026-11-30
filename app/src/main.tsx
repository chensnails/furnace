import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import ErrorBoundary from "./components/ErrorBoundary";
import "./index.css";

// 正式版拦掉刷新快捷键(F5、Ctrl+R、Ctrl+Shift+R)和右键菜单:这是桌面程序,不该像网页一样被刷新;
// 万一刷新了(如出错页的"重新加载"),跑分在后端照跑,App 启动时用 bench_status 接回。开发模式保留,方便调试
if (!import.meta.env.DEV) {
  window.addEventListener(
    "keydown",
    (e) => {
      if (e.key === "F5" || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r")) e.preventDefault();
    },
    true,
  );
  window.addEventListener("contextmenu", (e) => e.preventDefault(), true);
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ErrorBoundary>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
