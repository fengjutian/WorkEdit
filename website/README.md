# Möbius Editor 官网

官网使用 Astro 和 React，源代码位于 `website/`，构建输出为 `website/dist/`。

## 本地开发与构建

从编辑器仓库根目录运行以下命令。

```powershell
cd website
npm ci
npm run dev
```

生成可部署的静态文件。

```powershell
npm run build
```

构建成功后，确认 `dist/index.html` 存在。首页内容位于 `src/pages/index.astro`，样式位于 `src/styles.css`，Logo 位于 `src/assets/logo.png`。

## Netlify 配置

在项目左侧打开 **Project configuration → Build & deploy → Continuous deployment → Build settings**，点击 **Configure**。部分界面把 Continuous deployment 放在 Developer settings 下。

根据 GitHub 仓库中 `package.json` 的实际位置填写。

| 设置 | 仓库包含 website/package.json | 仓库根目录直接包含官网 package.json |
| --- | --- | --- |
| Base directory | `website` | 留空 |
| Package directory | 留空 | 留空 |
| Build command | `npm run build` | `npm run build` |
| Publish directory | `dist` | `dist` |

Publish directory 相对于 Base directory 解析。当 Base directory 为 `website` 时，`dist` 对应仓库中的 `website/dist`。

`netlify.toml` 已指定构建命令和发布目录。文件配置会覆盖对应的界面设置。使用外层仓库部署时，需要在界面将 Base directory 设为 `website`，让 Netlify 找到此目录里的依赖和配置。

保存后，进入 **Deploys**，通过 **Trigger deploy** 发起新部署。确认新部署使用预期的 Git 分支和提交。

## 排查首页 404

1. 在 GitHub 上打开 Netlify 连接的仓库和部署分支，确认存在官网的 `package.json`、`src/pages/index.astro` 和 `netlify.toml`。
2. 点击 **Deploys** 中最新的 Published 记录，查看 **Deploy log**。确认执行了 `npm run build`，日志包含生成 `/index.html` 的记录。
3. 在部署详情页向下滚动至 **Deploy File Explorer**。发布文件根目录应包含 `index.html`，并有 `_astro` 资源目录。
4. 打开项目首页地址 `/`，检查页面和图片能否加载。

如果发布文件根目录只有源码、README 或 Cargo 文件，检查 Base directory 和 Publish directory。Git 自动部署使用远程仓库里的文件，本地新建的文件需要提交并推送到部署分支。

使用 Netlify Drop 手动上传时，先运行构建，再上传生成的 `dist` 文件夹。

参考 [Netlify 构建配置](https://docs.netlify.com/build/configure-builds/overview/) 和 [404 排查指南](https://docs.netlify.com/resources/troubleshooting/page-not-found-error-guide/)。
