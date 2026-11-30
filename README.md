# 炉大师

> **开源、无广告、不联网,与鲁大师及其公司无任何关系。**

打开就能看全配置,点一下就能跑分。没有广告、没有捆绑、不联网、不装驱动。

当前状态:开发中(M0 项目骨架),还不能用。完整计划见 [PLAN.md](PLAN.md)。

## 开发

需要:Rust(stable,MSVC 工具链)、Node.js、pnpm、WebView2(Win11 自带)。

```
cd app
pnpm install
pnpm tauri dev      # 启动桌面端
```

检查:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd app && pnpm build
```

## 目录

| 目录 | 说明 |
|---|---|
| `crates/hwinfo` | 读取硬件配置,纯库 |
| `crates/bench` | 跑分与计分,纯库 |
| `crates/cli` | 命令行工具 `furnace-cli` |
| `app/src-tauri` | Tauri 后端,只做胶水 |
| `app/src` | React 前端 |

## 许可证

MIT
