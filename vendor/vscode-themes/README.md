# VS Code 的主题文件

这些文件是 VS Code 的**原样搬运**，来自 VS Code 的源码树：

| 文件 | 来源 |
|---|---|
| `2026-dark.json` | `vscode-main/extensions/theme-defaults/themes/2026-dark.json` |
| `2026-light.json` | `vscode-main/extensions/theme-defaults/themes/2026-light.json` |
| `dark_modern.json` | `vscode-main/extensions/theme-defaults/themes/dark_modern.json` |
| `dark_plus.json` | `vscode-main/extensions/theme-defaults/themes/dark_plus.json` |
| `dark_vs.json` | `vscode-main/extensions/theme-defaults/themes/dark_vs.json` |
| `light_modern.json` | `vscode-main/extensions/theme-defaults/themes/light_modern.json` |
| `light_plus.json` | `vscode-main/extensions/theme-defaults/themes/light_plus.json` |
| `light_vs.json` | `vscode-main/extensions/theme-defaults/themes/light_vs.json` |
| `hc_black.json` | `vscode-main/extensions/theme-defaults/themes/hc_black.json` |

## 为什么搬过来

编辑器的主题要跟 VS Code 的主题是同一种东西，人才能用自己已经有的主题文件。
主题文件里有几样东西是 VS Code 特有的写法，照抄比重新发明要靠得住：

- **不是纯 JSON**：文件里有 `//` 注释，对象的最后一项后面还带着逗号；
- **`include`**：一个主题可以站在另一个主题上（`dark_modern` 站在 `dark_plus` 上，
  `dark_plus` 站在 `dark_vs` 上），站在上面的那个说了算；
- **`tokenColors`**：文档里文字的颜色是用 **TextMate 的 scope** 写的
  （`keyword`、`entity.name.function`），不是用编辑器自己的名字写的。

## 怎么用

`crates/platform/src/theme/parse.rs` 读这些文件：先去掉注释，再去掉多余的逗号，
然后按 VS Code 的规矩合并 `include` 的文件，最后把 scope 变成编辑器的
**种类**（`HighlightKind`）。scope 与种类的对照在
`crates/platform/src/theme/scopes.rs`。

## 许可证

VS Code 是 MIT 许可证，许可证原文在 `LICENSE.txt`。这些文件是**数据**，
不是代码：它们被原样读进来，没有被改写。
