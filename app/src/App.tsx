// M0 占位页:只确认窗口、样式和主题色都通了,M2 换成真正的首页
export default function App() {
  return (
    <main className="flex h-full flex-col items-center justify-center gap-4">
      <h1 className="text-5xl font-bold tracking-widest text-ember">炉大师</h1>
      <p className="text-ash-400">开源、无广告、不联网的电脑配置查看与跑分工具</p>
    </main>
  );
}
