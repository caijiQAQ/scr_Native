# SCR Native（Windows x64）

这是一个让screatch游戏摆脱浏览器内核的项目，旨在降低内存占用 目前该项目已废弃，因为scratch繁杂的插件生态，适配难以推进，仅测试了少量项目可以正常运行。


只运行 TurboWarp Packager 导出的 SCR 项目。使用 V8 + OpenGL，不依赖 Construct 2 或浏览器组件。兼容原双引擎版打包的 SCR `game.dat`；不支持 Construct 2 或任意网页。

## 使用

- **直接运行导出**：把 TurboWarp 导出文件夹或 `.html` / `.htm` 拖到 `scrnative.exe`，也可传路径。ZIP 先解压；SB3 先用 TurboWarp Packager 导出。多文件导出需要保留整个目录。
- **打包**：在 PowerShell 中进入发行目录，执行 `.\scrpack.exe "导出文件夹或单文件.html"`。默认在输入旁生成 `game.dat`，也可追加路径指定输出位置。多文件导出请传整个文件夹。
- **发给玩家**：将游戏的 `game.dat` 和 `scrnative.exe` 放在一起，双击 `scrnative.exe`。也可以显式传入已有的 SCR `.dat`；不必重打包。

如果导出仍引用 TurboWarp 官方扩展库的 HTTPS 脚本，运行器会在启动时通过 Windows 网络设置下载这些脚本，因此这些项目需要联网。已内嵌的扩展可继续离线加载；其他站点的扩展请在导出时内嵌。只更新运行器不必重打 `game.dat`。

发行工具不含游戏素材或存档。为兼容旧版，运行同标题项目时仍使用原 `C2Native` 存档路径。原工具包不需要替换。

## 从源码构建

使用 Rust 的 `x86_64-pc-windows-msvc` 工具链、MSVC C++ Build Tools 和 Windows SDK。在本目录运行 `cargo build --release --locked --bins`，生成 `target/release/scrnative.exe` 和 `target/release/scrpack.exe`。首次构建需要对应 `Cargo.lock` 的 V8 预编译库；本机的非标准 SDK 与 V8 离线配置见仓库根目录 `HANDOFF.md`。
