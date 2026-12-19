# Side B Official Plugins

[开发工具与协议](https://github.com/ZUENS2020/SideB-SDK) · [市场索引](https://github.com/ZUENS2020/SideB-Plugins) · [基础合集](https://github.com/ZUENS2020/SideB-Essentials) · [播放器](https://github.com/ZUENS2020/SideBStudio)

## Side B 2.1.0

下列四个可选插件都使用原生声明。不需要 JavaScript、联网权限或后台进程。需要 Side B 2.1.0 或更高版本。可在「设置 → 插件 → 插件市场」按需安装。

- [夜色](sdk/night-mode) 为侧栏和主内容区提供深色外观，保留当前布局。
- [快捷播放](sdk/quick-controls) 将队列、喜欢和播放顺序放进主页、小窗菜单和快捷键设置。
- [只读目录](sdk/folder-mount) 在音乐来源中选择文件夹或系统挂载盘，按需播放。断开后原文件不变。
- [收藏优先](sdk/favorites-first) 将收藏和最近播放移至侧栏前面。停用后恢复默认导航。

两项扩展同时修改相同位置时，在「设置 → 插件 → 界面优先项」选择该位置的提供者。关闭任意一项，其他区域的选择保留。

[JavaScript 引擎](native/javascript) 2.1 声明会话协议 1，支持短时进程复用。每个请求创建独立脚本环境。旧引擎仍按次启动。发布索引保留旧包，客户端只选与当前版本兼容的构建。

这里维护官方插件源码和 Windows x64 发行包。播放器和插件各自锁定 SDK 提交，可独立构建与升级。当前只构建 API 2 包，原生签名域为 `SideB-SBP-2`。

| 目录 | 内容 |
| --- | --- |
| native | 本地歌词、翻译、JavaScript、NCM、FFmpeg、云音乐歌词、VST3 |
| sandbox | Windows 效果器进程和清单 |
| sdk | 只读目录、收藏优先、夜色、快捷播放、LRCLIB 和聚合歌词。其余示例仅供开发 |
| releases | 按源码提交归档的发行清单和插件 |

## 聚合歌词

在「设置 → 插件 → 插件市场」先把 JavaScript 引擎更新到 2.0.0 或更新版本，然后安装「聚合歌词」。在该插件的联网权限中按需授权 music.163.com 和 lrclib.net。可只授权一项。播放器对自动查询的相同站点去重。手动刷新只请求原来源，也可单独指定站点。

仅在缺少本地时间轴时查询。首先向网易云音乐发送曲名和歌手，在本机比对版本、时长与专辑，再按歌曲 ID 请求可用的歌词和译文。没有可信结果时按授权查询 LRCLIB。翻译取决于来源，不生成机器翻译。无需登录，不读取其他客户端或上传音频。公开接口可能发生变化或受地区限制。

## 构建和发布

1. 在 Windows x64 按 [工作流](.github/workflows/build.yml) 执行测试和编译。推送到 main 的构建生成候选包与每个文件的 SHA-256。
2. 发布者审核源码与构建记录，在持有签名密钥的 Windows 账户安装 cryptography 和 pywin32，运行 `python tools/publish.py <完整源码提交> <Actions运行编号>`。工具仅接受本仓库 main 推送产生的成功构建。签名私钥留在发布者本机，CI 不接触私钥。
3. 任何人均可安装 cryptography 并运行 `python tools/publish.py <完整源码提交>` 复核发行目录。原生包使用 Ed25519 对前缀 SideB-SBP-2、一个零字节和未附加签名的紧凑 UTF-8 清单签名。清单包含源码提交、平台和载荷摘要。脚本由市场锁定完整发行提交与 SHA-256。
4. 提交发行目录后，以这次发行提交和文件路径登记市场。基础包的更新还需单独更新 Essentials。仅发布可选插件无需重新构建播放器。

第三方脚本作者可直接使用自己的公开仓库。安装插件不会自动授予联网权限。

## 许可

本仓库的原创代码采用 [GNU AGPL v3.0 only](https://github.com/ZUENS2020/SideB-Official-Plugins/blob/main/LICENSE)。第三方组件、素材及索引指向的外部项目保留各自许可。
