# Side B Official Plugins

[插件市场](https://github.com/ZUENS2020/SideB-Plugins) · [播放器与原生代码](https://github.com/ZUENS2020/SideBStudio) · [插件 SDK](https://github.com/ZUENS2020/SideBStudio/tree/main/sdk)

这里托管官方插件的发行文件。每个 .sbp 都是 ZIP，包含原始 plugin.json 及其声明的脚本或对应平台的二进制文件。历史发行包从公开市场按原始字节迁入。迁入提交标识发行文件的快照，不代表原生源码的构建提交。

## 发布

1. 把测试过的包放入插件自己的版本目录，例如 `plugins/iris/1.1.0/<sha256>.sbp`。同版本重新构建时保留旧文件。
2. 提交并推送，记录 `git rev-parse HEAD` 输出的完整提交号。
3. 按市场的贡献指南提交索引变更。只推送本仓库不会改变市场中的下载版本。

第三方作者使用自己的公开 GitHub 仓库，无需将文件复制到这里。安装后联网授权仍由用户控制。
