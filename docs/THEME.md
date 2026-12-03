# 样式主题（Theme）

编辑器的主题是一套颜色：窗口的颜色，和文档文字的颜色。主题由**设置**里的一项
决定，换主题不用改代码。

## 为什么照着 VS Code 写

主题文件在世界上已经有一种形状了：**VS Code 的颜色主题**。照着它写有三重好处：

1. 人手里已经有的主题文件（`*.color-theme.json`）直接能用；
2. VS Code 自带的主题（Dark Modern、Dark+、Light Modern、Light+、高对比度）可以
   **原样搬过来**，编辑器里的颜色就是 VS Code 的颜色，不是「像」；
3. 别的工具（Kiro、Cursor、Windsurf）也都用这个形状。

VS Code 的主题文件有三个特别的地方，编辑器都照做了：

- **不是纯 JSON**：文件里有 `//` 注释，对象最后一项后面还带逗号；
- **`include`**：一个主题可以站在另一个主题上（`dark_modern` 站在 `dark_plus` 上，
  `dark_plus` 站在 `dark_vs` 上），**站在上面的那个说了算**；
- **`tokenColors`**：文档文字的颜色是用 **TextMate 的 scope** 写的
  （`keyword`、`entity.name.function`），不是用编辑器自己的名字写的。

VS Code 的主题文件原样放在 `vendor/vscode-themes/`，许可证（MIT）也在那里，
说明见该目录的 README。

## 代码在哪里

| 文件 | 是什么 |
|---|---|
| `crates/platform/src/theme.rs` | 主题的模型：`Palette`（配色）、`Theme`、`Registry` |
| `crates/platform/src/theme/parse.rs` | 读主题文件：去注释、去尾逗号、合并 `include`、解析颜色 |
| `crates/platform/src/theme/scopes.rs` | TextMate 的 scope ↔ 编辑器的**种类**（`HighlightKind`）的对照 |
| `crates/platform/src/theme/builtin.rs` | 内置主题的清单 |
| `crates/platform/src/themes/codeweaver-dark.json` | 编辑器自己那套主题（可选，默认是 Dark 2026） |
| `vendor/vscode-themes/*.json` | VS Code 的主题文件（原样搬运） |

## 配色是怎么存的

`Palette` 里有两个部分：

- `window`：**窗口**的颜色，约 110 个槽位，每个槽位一个字段；
- `text`：**文档文字**的颜色，十六种（跟 `HighlightKind` 一一对应）。

槽位的名字是 VS Code 给颜色起的名字（`editor.background`、`sideBar.background`、
`tab.activeForeground`…）。编辑器自己的、VS Code 没有的东西（文件图标的颜色、
小地图上每行的颜色）用 `codeweaver.` 开头。

一个主题文件只写它要改的槽位；**没写的槽位有兜底**：先找兜底的那个名字
（比如 `codeweaver.editor.foldedForeground` 找不到就找
`editorLineNumber.activeForeground`），再找不到就用编辑器自己的颜色。

## 文字的颜色是怎么对上的

编辑器不用 TextMate，它用的是**种类**：关键字、函数、类型、字符串、数字、注释……
一共十六种。主题文件说的是 scope，所以要有一张对照表：

```text
scope                        → 种类
keyword                      → 关键字
keyword.control              → 关键字
keyword.operator             → 运算符
entity.name.function         → 函数
entity.name.type             → 类型
entity.name.class            → 构造函数
support.type                 → 类型
string                       → 字符串
constant.numeric             → 数字
constant.character.escape     → 转义
comment                      → 注释
punctuation                  → 标点
variable                     → 变量
entity.other.attribute-name   → 属性
entity.name.label            → 标签
entity.other.attribute        → 标注
entity.name.namespace        → 模块
```

对照表在 `theme/scopes.rs`，规则按**从具体到笼统**排列：`entity.name.type.class`
说是构造函数，它比 `entity.name.type` 具体，所以它先说。

一个种类只有一个颜色，而一个主题里有成百上千条规则，所以每种**种类**都要有
一个**代表 scope**（`scopes::CANONICAL`）：关键字是 `keyword`，运算符是
`keyword.operator`，数字是 `constant.numeric`，常量是 `variable.other.constant`……

一条规则只有在它的 scope 是代表 scope 的**前缀**时才给这个种类上色；好几条都
算数时，**最长**的那条说了算，一样长时**写在后面的**那条说了算。这正是 VS Code
给一个 token 找颜色的办法：按 token 的 scope 找主题里最长的那条前缀规则。编辑器
只是把「token 的 scope」换成了「种类的代表 scope」。

代表 scope 取的是**一族 scope 的根**，不是某一种语言的：`keyword` 而不是
`keyword.control.flow`，`variable` 而不是 `variable.language.wildcard.java`。
一条只说一种语言的规则（Java 的通配符导入、CSS 的 class）并不在说整个种类，
不这样的话，一份给很多语言写的主题会让其中一条规则把所有关键字都染成它自己的
颜色——Dark Modern 里那条 Java 规则原本就把关键字染成了 `#d4d4d4`。

代价是有的种类拿不到颜色：VS Code 的主题没有为标点写规则，标点就用正文颜色，
这跟 VS Code 一样。

## 默认主题是哪个

默认是 **Dark 2026**：VS Code 1.150 自带的深色主题，编辑区 `#121314`、侧栏
`#191A1B`、标签栏 `#202122`。主题文件原样从 `vscode-main` 搬过来，所以屏幕上的
颜色就是 VS Code 的颜色，一个字不差。

编辑器自己那套 **CodeWeaver Dark**（很暗的底 + 蓝色强调色）仍然在设置里可以挑，
只是不再是默认。

**屏幕上的像素就是主题里的十六进制**。这一点是渲染管线保证的：窗口的表面是
sRGB 的格式，方块的颜色写进去之前要先转成线性，硬件再转回 sRGB；如果不转，
主题的 `#1F1F1F` 在屏幕上会变成 `#626262`（亮一倍多）。文字走的是另一条路，
它自己就做了 sRGB→线性，所以一直是对的。

因此**窗口级验收脚本要把主题钉住**：脚本在自己的 `%APPDATA%` 里写
`{"workbench.colorTheme": "CodeWeaver Dark"}`，颜色常数就是那个主题的槽位值。
选 CodeWeaver Dark 是因为它的槽位**全是不透明的**，屏显值就是槽位值，不必算
半透明颜色和底色混出来的结果；Dark 2026 有几个槽位带 alpha（选区、括号匹配、
菜单选中、focusBorder），断言它们要同时知道底色再算混合，容易脆。

## 怎么加一个主题

1. 写一个主题文件（VS Code 的形状）；
2. 放在 `crates/platform/src/themes/`，在 `theme/builtin.rs` 的 `FILES` 里登记；
3. 在 `registry()` 里给它一个 id 和一个名字。

id 是写进设置文件的那一个（`workbench.colorTheme`），名字是给人看的。

## 设置

设置项叫 **`workbench.colorTheme`**（VS Code 的名字），值是主题的 id：

```json
{
  "workbench.colorTheme": "Default Dark Modern"
}
```

设置读不出来时，编辑器用默认主题，并把错说出来——一个坏的主题不该让编辑器起不来。
