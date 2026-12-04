# Möbius Editor（麦比乌斯编辑器）

<img src="assets/logo.png" width="96" height="96" alt="Möbius Editor（麦比乌斯编辑器）标志" />

Möbius Editor 是一款自研原生代码编辑器，支持通过 ACP 接入 CodeWeaver 的 Agent 运行时。渲染基于 `wgpu`，窗口事件基于 `winit`；项目会借鉴
GPUI 的单向状态更新、帧调度和组件化思想，但不依赖 GPUI，也不复制其实现。

## 开发与协作

- [协作指南](AGENTS.md) 说明搜索范围、修改边界和验证方式。
- [代码地图](docs/CODEBASE_MAP.md) 按功能定位源码入口。
- [架构约束](docs/ARCHITECTURE.md) 和 [ADR 索引](docs/adr/README.md) 记录分层约束与设计理由。

## 当前状态

阶段 0 的原型已经包含：  

- 原生窗口生命周期；
- wgpu adapter/device/surface 初始化；
- resize、重绘和 surface 异常恢复；
- 不可变 `FrameScene`，矩形实例批渲染与逐图元裁剪；
- cosmic-text shaping 与 glyphon GPU 字形图集；
- Windows IME `preedit` / `commit` 输入状态；
- 基于 `ropey` 的大文件文本模型：不可变 Snapshot、版本化 Transaction、逆事务；
- `Anchor` 稳定位置引用（带 bias 语义），跨编辑不失效；
- Selection、Unicode 光标移动、撤销和重做；
- ACP 客户端：JSON-RPC 2.0 over stdio，接入 CodeWeaver 的 agent endpoint；
- Agent 面板：流式回复、工具调用、权限审批、取消；
- 文件打开与保存：`workspace` 服务层，保存时拒绝覆盖外部改动；
- 自动保存：`files.autoSave` 可以选 `afterDelay`（停手一会儿）、`onFocusChange`
  （键盘离开编辑器）或 `onWindowChange`（窗口失去焦点）；
- 崩溃恢复：没保存的文件每 5 秒留一份备份，编辑器再次启动时放回编辑器；
- `app -> platform -> render` 的单向依赖边界。

当前窗口是完整的工作台：文件树、标签页与分栏、查找替换、全局搜索、命令面板、
设置、Tree-sitter 高亮、LSP（补全、诊断、跳转、重命名、格式化）、Git、DAP 调试，
右侧是 Agent 面板。

## 打开文件

```powershell
cargo run -- path/to/file.rs
```

无参数时启动在空文档上。`Ctrl+S` 保存；保存前会检查文件是否在磁盘上被改过，
被改过就**拒绝写入**并提示，而不是覆盖别人的改动。

## 与 Agent 运行时联调

编辑器通过 ACP（JSON-RPC 2.0 over stdio）接入 CodeWeaver 的 agent endpoint。
端点由环境变量指定，编辑器不猜路径：

```powershell
$env:CODEWEAVER_ACP_COMMAND = "node"
$env:CODEWEAVER_ACP_ARGS = "D:\github\DocuFlowAI\codeweaver-hermes-lab\dist\runners\acp-server.js"
$env:CODEWEAVER_ACP_CWD = "D:\github\DocuFlowAI"
cargo run
```

会话在第一次发问时创建。未配置端点时，面板会明确说明原因。

| 按键 | 作用 |
|---|---|
| `Ctrl+M` | 把当前缓冲区内容作为提示发给 Agent |
| `Ctrl+S` | 保存当前文件 |
| `Ctrl+.` | 取消当前轮次 |
| `Ctrl+Alt+A` | 允许待审批的工具调用 |
| `Ctrl+Alt+N` | 拒绝待审批的工具调用 |

会话的工作目录是**当前文件所在目录**，所以 Agent 拿到的是用户正在看的那个文件。

## 自动保存

设置页（`Ctrl+,`）的“文件”分类里可以选什么时候自动保存，也可以直接写进
`settings.json`：

```json
{
    "files.autoSave": "afterDelay",
    "files.autoSaveDelay": 1000
}
```

| `files.autoSave` | 什么时候写回磁盘 |
|---|---|
| `off` | 不自动保存（默认） |
| `afterDelay` | 改了以后停手 `files.autoSaveDelay` 毫秒（默认 1000） |
| `onFocusChange` | 键盘离开编辑器时 |
| `onWindowChange` | 窗口失去焦点时 |

自动保存走的是和 `Ctrl+S` 同一条路：文件在磁盘上被人改过，自动保存**不会**覆盖它，
而是像手动保存一样把这件事交给人决定。

## 崩溃恢复

改了却没保存的文件，每 5 秒会在 `%APPDATA%\CodeWeaver\hot-exit\` 里留一份备份。
编辑器下次启动时把备份放回编辑器——**磁盘上的文件不动**，放回来的是缓冲区里的内容，
状态栏会说明恢复了几个文件；某个文件如果在备份之后被别人改过，也会一并说出来。

文件保存之后，它的备份就被删掉。设置页（`Ctrl+,`）的“文件”分类里 `files.hotExit`
可以关掉这个行为（`off`），默认是 `onExit`。

端到端自检（真实端点 + mock 运行时）：

```powershell
cargo run -p codeweaver-platform --example agent_end_to_end
cargo run -p codeweaver-platform --example file_agent_check
```

## 运行

使用 Rust 1.96 或更新版本。通过 rustup 安装 Rust 时，`rust-toolchain.toml` 会为本项目选用 stable 工具链。

在 `editor` 项目根目录启动编辑器：

```powershell
cargo run --manifest-path .\Cargo.toml
```

首次运行需要编译依赖。默认打开空白文档，也可以在启动时指定文件：

```powershell
cargo run --manifest-path .\Cargo.toml -- .\path\to\file.rs
```

验证：

```powershell
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

性能基准：

```powershell
cargo bench -p codeweaver-text
cargo run -p codeweaver-text --example text_report --release
```

`text_report` 按阶段 0 的退出条件（100 MB 打开 < 3 s、单次编辑 < 16 ms）输出
对照表，超过目标时以非零码退出，可直接用作 CI 门禁。

## 分层约束

- `app`：组合应用和功能服务，不直接使用 wgpu。
- `platform`：窗口、输入、IME 和事件循环，不暴露 winit 类型给未来业务模块。
- `render`：GPU surface、device、queue、帧与图元渲染，不处理业务状态。
- `text`：Rope 文本模型、Snapshot、UTF-8 offset、Transaction 与逆事务、Anchor。
- `editor-core`：Selection、输入命令与 undo/redo 历史。
- `ui`、`text`、`editor-core` 通过稳定接口使用下层能力。

详细路线见 [`../doc/EDITOR_DEVELOPMENT_PLAN.md`](../doc/EDITOR_DEVELOPMENT_PLAN.md)，
文本模型的设计决策见 [`docs/adr/0001-rope-and-anchor.md`](docs/adr/0001-rope-and-anchor.md)。

