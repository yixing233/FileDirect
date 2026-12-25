# FileDirect

基于 Tauri 2、Rust 和 TypeScript 的桌面文件整理器，当前以 Windows x64 为主要运行环境。

[下载最新安装包](https://github.com/yixing233/FileDirect/releases/latest)

## 浏览器下载

使用 Edge 或 Chrome 时，可以让浏览器在下载前确定分类路径。这样下载记录会直接指向最终文件。此前已移动的文件不会自动修复历史记录。

1. 在 FileDirect 中添加浏览器的默认下载目录，开启自动整理。
2. 在侧栏打开「浏览器下载」，选择与浏览器设置相同的目录，点击「准备扩展」，复制扩展路径。
3. 打开 `edge://extensions` 或 `chrome://extensions`，开启开发人员模式，选择「加载解压缩的扩展」，粘贴路径并确认。点击扩展图标，显示 OK 即连接成功。每个浏览器配置需分别加载一次。

浏览器使用相对路径，两个浏览器共用一个规则目录。修改默认下载目录后，请在 FileDirect 重新配置。扩展只把候选文件名发给本机 FileDirect，通过当前用户的 Native Messaging 注册项读取已保存规则。关闭自动整理后停止分流。桌面程序退出后，浏览器仍可按已启用的规则下载。

直接下载到子目录的文件只出现在浏览器下载记录中。已有同名文件时按 `-1`、`-2` 编号，同时下载的冲突交给浏览器保留两份。手动另存到根目录、扩展未启用或连接失败时，桌面监听仍可能移动文件，导致浏览器找不到原路径。如需停用，在软件中点击「停用」并从浏览器移除扩展。

## 软件更新

从 0.4.0 起，软件启动后及运行期间每 24 小时检查一次 GitHub Releases。点击侧栏底部的版本号可手动检查。发现新版本时点击「更新并重启」，客户端下载并验证更新签名，等当前整理任务完成后再安装。软件更新与云端规则更新相互独立。

## 使用

1. 点击「添加文件夹」，选择需要整理的目录。每个目录独立保存规则，新目录默认关闭自动整理。
2. 添加或编辑规则，填写后缀和匹配顺序。在「目标子文件夹」旁点击「选择已有」，搜索并选择当前目录的直属子文件夹，也可以直接输入新名称。后缀忽略大小写，只匹配最后一段，例如 `archive.tar.gz` 匹配 `gz`。有多条规则时，第一条启用且匹配的规则生效。
3. 点击「预览整理」核对文件去向和预计的新文件名，确认后才移动。目标子文件夹按需创建。可以在「整理记录」查看每个目录最近 200 条结果，点击记录可查看原名与实际保存的文件名。
4. 开启「自动整理」后，程序在运行期间监听新建、移入和重命名完成的文件，等待文件稳定后处理。下次启动会恢复已启用的监听。退出期间的文件可以手动预览整理。

手动整理和自动整理都保留目标目录中的同名文件。例如，已有 `报告.pdf` 时，新文件会保存为 `报告-1.pdf`。若该名称也已占用，则尝试 `报告-2.pdf`，依次使用第一个空闲编号。常见复合压缩后缀会完整保留，例如 `资料-1.tar.gz`。预览后若有其他文件占用了预计名称，执行时会重新选择空闲编号。

## 系统托盘与自启

- 点击窗口关闭按钮或按 Alt+F4 会隐藏到系统托盘，后台继续监听。单击托盘图标或再次打开 FileDirect 可恢复窗口。右键托盘图标，选择「退出 FileDirect」才会结束进程。
- 在侧栏或托盘菜单中打开「开机自启」后，当前 Windows 用户下次登录时，程序会带着 `--background` 参数在托盘中启动。首次使用默认关闭。移动便携版程序后，请关闭再重新打开自启开关以更新路径。

## 云端规则

新目录默认启用七类规则。点击后缀旁的 `+N` 可展开完整列表。

| 文件类型 | 目标子文件夹 | 部分后缀 |
| --- | --- | --- |
| 图片 | `Images` | .png、.jpg、.webp、.cr3 |
| 文档 | `Documents` | .pdf、.docx、.xlsx、.epub |
| 压缩包 | `Archives` | .zip、.rar、.7z、.tar |
| 视频 | `Video` | .mp4、.mov、.mkv、.avi |
| 音频 | `Audio` | .mp3、.wav、.flac、.m4a |
| 代码 | `Code` | .py、.js、.ts、.java、.cpp、.rs |
| 安装包 | `Installers` | .exe、.msi、.msix、.apk、.dmg、.deb |

点击「云端规则」可查看当前版本和上次成功检查时间，或点击「立即检查」。默认启动时和每 24 小时从 [GitHub](https://github.com/yixing233/FileDirect-rules) 检查一次，后台托盘模式同样生效。定时检查失败后 1 小时重试。关闭「自动更新」对全部文件夹生效，仍可手动检查。

首次从旧版升级会补充安装包分类。此后自动更新只给已有文件夹追加新类别和未占用的新后缀，保留自定义目标、顺序、停用状态以及手动删除的类别和后缀。停用规则已占用的后缀同样会跳过。已整理的文件留在原处。

需要恢复后缀或调整旧版目标时，在「云端规则」中勾选当前目录的变更并点击「应用所选」。例如，原本都指向 `Media` 的视频和音频规则可分别改为 `Video` 和 `Audio`。

程序只下载公开规则，不上传文件、路径或配置。首次离线使用时读取应用随附的 `src-tauri/rules.json`，此后使用最近一次成功保存的版本。更新时会检查规则版本、大小、子文件夹名、后缀冲突和类别完整性。校验失败继续使用当前规则。

维护规则时，编辑 [规则仓库的 rules.json](https://github.com/yixing233/FileDirect-rules/blob/main/rules.json)，递增 `version` 并提交到 `main`，无需重新打包客户端。规则格式见[维护说明](https://github.com/yixing233/FileDirect-rules#readme)。

只处理当前目录下的普通文件，不递归扫描子目录。跳过链接、以点或波浪号开头的文件、常见临时下载后缀以及 Windows 隐藏和系统文件。移除目录会清除其规则和记录，磁盘上的文件保留原状。移动不会自动撤销。

首次启动按系统明暗偏好显示，侧栏底部可切换并保存主题。Windows 规则和记录保存在 `%APPDATA%\app.filedirect.desktop\folders.json`。

## 开发

Windows 需要 Node.js、Rust MSVC 工具链、Visual Studio C++ Build Tools 和 WebView2。使用 npm 和 Cargo 锁文件安装依赖。

```powershell
npm ci
npm run tauri -- dev
```

```powershell
npm run build
npm run lint
npm test
npm run tauri -- build --bundles nsis
```

`npm run build` 构建前端。桌面程序需要 Tauri 运行环境，Windows 发布文件位于 `src-tauri/target/release/`，安装包位于其下的 `bundle/nsis/`。测试使用独立的临时目录。

## 发布版本

同步更新 package.json、package-lock.json、Cargo.toml、Cargo.lock、tauri.conf.json 和 browser/manifest.json 的版本，并填写 `releases/<版本>.md`。运行上述检查后，将干净的 main 分支推送到 GitHub。

维护者使用 PowerShell 7 运行 `./scripts/release.ps1` 生成签名安装包、签名文件、SHA256SUMS 和 latest.json。签名私钥默认位于用户目录下的 `.tauri/filedirect-updater.key`，也可以通过 `TAURI_SIGNING_PRIVATE_KEY` 传入。仅保留公钥在仓库中。确认发布时执行 `./scripts/release.ps1 -Publish`，使用已授权的 GitHub CLI 为 main 的当前提交创建正式 Release。
