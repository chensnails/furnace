import { Component, type ErrorInfo, type ReactNode } from "react";
import { errText } from "../lib/format";

interface State {
  error: string | null;
}

/** 界面渲染出错时兜底:显示一句话和"重新加载",不白屏。跑分在后端跑,重新加载后会自动接回 */
export default class ErrorBoundary extends Component<{ children: ReactNode }, State> {
  state: State = { error: null };

  static getDerivedStateFromError(e: unknown): State {
    return { error: errText(e) };
  }

  componentDidCatch(e: unknown, info: ErrorInfo) {
    console.error("界面出错", e, info.componentStack);
  }

  render() {
    if (this.state.error == null) return this.props.children;
    return (
      <div className="flex h-full flex-col items-center justify-center gap-4 px-6 text-center">
        <p className="text-[15px] text-ink" title={this.state.error}>
          界面出了点问题,重新加载一下就好;正在进行的跑分不受影响。
        </p>
        <button
          className="rounded-md border border-ash-700 px-4 py-2 text-ash-400 transition-colors hover:border-ember hover:text-ember"
          onClick={() => window.location.reload()}
        >
          重新加载
        </button>
      </div>
    );
  }
}
