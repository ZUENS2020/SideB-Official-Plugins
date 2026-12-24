# Side B Official Plugins

[开发工具与协议](https://github.com/ZUENS2020/SideB-SDK) · [市场索引](https://github.com/ZUENS2020/SideB-Plugins) · [基础合集](https://github.com/ZUENS2020/SideB-Essentials) · [播放器](https://github.com/ZUENS2020/SideBStudio)

## 选择插件

在 Side B 的「设置 → 插件 → 插件市场」安装。首次启动按[基础清单](https://github.com/ZUENS2020/SideB-Essentials)下载前三项，其余按需安装。安装和联网授权分开管理。

| 插件 | 用途 | 使用条件 |
| --- | --- | --- |
| [本地歌词](native/lyrics) | 时间轴、内嵌歌词、歌词目录 | 离线 |
| [双语译文](native/translation) | 对齐来源译文和同名译文文件 | 本地歌词 |
| [JavaScript 引擎](native/javascript) | 按需运行脚本，每次调用使用独立环境 | 仅脚本需要 |
| [网易云歌词](sdk/netease-lyrics) | 逐行、逐字歌词与已有原文补译 | Side B 和 JS 引擎 ≥ 2.2.2，music.163.com |
| [LRCLIB 同步歌词](sdk/lrclib) | 查找带时间轴的原文 | Side B 和 JS 引擎 ≥ 2.2.2，lrclib.net |
| [网易云歌词导入](native/cloudmusic) | 读取本地导出的歌词 JSON | 离线，无需账号 |
| [NCM 音频](native/ncm) | 本地音频、标签与封面 | 离线 |
| [FFmpeg 转码](native/converter) | 播放时转码，保留原文件 | 系统安装 FFmpeg 和 ffprobe |
| [VST3 效果器](sandbox/effects) | Windows x64 独立进程音效 | 本地立体声效果器 |
| [只读目录](sdk/folder-mount) | 访问文件夹或挂载盘 | 无脚本 |
| [收藏优先](sdk/favorites-first) | 调整侧栏顺序 | 无脚本 |
| [夜色](sdk/night-mode) | 深色侧栏与内容区 | 无脚本 |
| [快捷播放](sdk/quick-controls) | 主页、小窗与快捷键命令 | 无脚本 |

同一位置有多个插件时，在「界面优先项」选择。开发示例统一放在 [SDK](https://github.com/ZUENS2020/SideB-SDK/tree/main/sdk)。

## 歌词与授权

两个在线来源分别安装、启用和授权。旧「聚合歌词」已停止分发，升级时请按需安装新来源并重新授权，再停用旧插件。离线导入插件始终只读本地文件。

- 网易云歌词以曲名和歌手搜索，在本机核对版本、专辑与时长，按公开歌曲 ID 请求歌词。已有带轴原文时，启用双语译文后可以在播放时补译。保留原文、原始时间和逐字轴。没有可信匹配时保留原文。
- LRCLIB 提供同步原文。多人合作曲目在完整搜索结果为空时可仅用曲名重查，仍在本机核对歌手、时长与版本。
- 两者均无需登录，不读取账号，不上传本地歌词、音频或文件路径。译文由来源提供。手动刷新只访问指定来源。

## 构建和发布

1. 在 Windows x64 按 [工作流](.github/workflows/build.yml) 执行测试和编译。推送到 main 的构建生成候选包与每个文件的 SHA-256。
2. 发布者审核源码与构建记录，在持有签名密钥的 Windows 账户安装 cryptography 和 pywin32，运行 `python tools/publish.py <完整源码提交> <Actions运行编号>`。工具仅接受本仓库 main 推送产生的成功构建。签名私钥留在发布者本机，CI 不接触私钥。
3. 任何人均可安装 cryptography 并运行 `python tools/publish.py <完整源码提交>` 复核 API 2 发行目录。原生包使用 Ed25519 对前缀 SideB-SBP-2、一个零字节和未附加签名的紧凑 UTF-8 清单签名。清单包含源码提交、平台和载荷摘要。脚本由市场锁定完整发行提交与 SHA-256。
4. 仅发布在线歌词脚本时，用 `python tools/publish.py <完整源码提交> <Actions运行编号> --scripts`，核对构建、清单、源码和摘要后生成两个独立版本目录。此步骤无需原生签名密钥。
5. 同步更新 JS 引擎和两个歌词源时，将上条命令的参数改为 `--lyrics`。工具对照同一份源码和候选包，只签署 JS 引擎，复核签名后将三份包及构建凭据写入各自版本目录。
6. 引擎单独修复且接口不变时，使用 `--engine-revision 2` 生成同版本第 2 次构建。先用新包完成播放器的安装、权限和脚本集成测试，再登记新修订。之前的发行目录保持不变。
7. 提交发行目录后，以这次发行提交和文件路径登记市场。基础包的更新还需单独更新 Essentials。仅发布可选插件无需重新构建播放器。

第三方脚本作者可直接使用自己的公开仓库。安装插件不会自动授予联网权限。

## 许可

本仓库的原创代码采用 [GNU AGPL v3.0 only](https://github.com/ZUENS2020/SideB-Official-Plugins/blob/main/LICENSE)。第三方组件、素材及索引指向的外部项目保留各自许可。
