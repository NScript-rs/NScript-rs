# NScript-rs

[![Build](https://github.com/NScript-rs/NScript-rs/actions/workflows/apps.yml/badge.svg?branch=main)](https://github.com/NScript-rs/NScript-rs/actions/workflows/apps.yml)
[![Release](https://img.shields.io/github/v/release/NScript-rs/NScript-rs)](https://github.com/NScript-rs/NScript-rs/releases/latest)
[![Web version](https://img.shields.io/website?url=https%3A%2F%2Fnscript-rs.github.io%2Fweb%2F&label=web)](https://nscript-rs.github.io/web/)
[![License](https://img.shields.io/badge/license-GPL--2.0--or--later-blue)](LICENSE)

[English](README.md) | **简体中文**

用 Rust 编写的全新引擎，可在 Windows、macOS、Linux、Android、iOS 和网页上运行 NScripter、ONScripter
和 Ponscripter 游戏。

**状态：** 早期开发中。已有九款游戏可以启动并玩过开头几幕，但还没有一款从头玩到尾。目前不支持在游戏中输入文字；视频只支持
MPEG-1 和普通 MPEG-4（MP4 文件，Simple Profile）。

## 截图

<table>
  <tr><th colspan="2">うみねこのなく頃に咲</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/umineko-saku-linux.webp" width="400" alt="标题画面"></td>
    <td align="center"><img src="docs/screenshots/umineko-saku-windows.webp" width="400" alt="三个角色和文字"></td>
  </tr>
  <tr><th>Linux</th><th>Windows（Wine）</th></tr>
  <tr><th colspan="2">ひぐらしのなく頃に</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/higurashi-windows.webp" width="400" alt="标题画面"></td>
    <td align="center"><img src="docs/screenshots/higurashi-web.webp" width="400" alt="选择章节"></td>
  </tr>
  <tr><th>Windows（Wine）</th><th>网页版</th></tr>
  <tr><th colspan="2">うみねこのなく頃に羽</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/umineko-hane-linux.webp" width="400" alt="标题画面"></td>
    <td align="center"><img src="docs/screenshots/umineko-hane-web.webp" width="400" alt="角色、文字和触屏按钮"></td>
  </tr>
  <tr><th>Linux</th><th>网页版（手机尺寸）</th></tr>
  <tr><th colspan="2">Narcissu 2</th></tr>
  <tr>
    <td align="center"><img src="docs/screenshots/narcissu2-linux.webp" width="400" alt="标题画面"></td>
    <td align="center"><img src="docs/screenshots/narcissu2-web.webp" width="400" alt="雨景、文字和触屏按钮"></td>
  </tr>
  <tr><th>Linux</th><th>网页版（手机尺寸）</th></tr>
</table>

游戏版权归各自作者所有，本仓库不包含任何游戏文件。

## 开始游玩

- **网页版：** 用 Safari 17、Chrome、Edge 或 Firefox 打开[网页版](https://nscript-rs.github.io/web/)，然后添加游戏。游戏只存放在浏览器的私有存储中，不会上传。Safari 会清除七天未访问的网页数据，添加到主屏幕则不受影响。
- **Windows、macOS、Linux：** 从 [Releases](https://github.com/NScript-rs/NScript-rs/releases) 下载程序，运行 `nscript <游戏文件夹>`，或把程序放进游戏文件夹直接启动。
- **Android 9 及以上：** 安装 Releases 中的 APK。
- **iOS 17 及以上：** 用自己的 Apple ID 为 Releases 中的 IPA 签名后安装。

| 按键 | 作用 |
| --- | --- |
| 单击、Enter、空格 | 继续 |
| 按住 Ctrl | 快进 |
| 右键、Esc | 菜单 |
| A | 自动翻页 |
| F10 | 菜单栏（仅限带菜单栏的游戏） |
| F11 | 全屏 |

选项：`--font <文件>` 为没有 `default.ttf` 的游戏指定字体，`--saves <文件夹>` 指定存档位置，`--no-gpu` 不使用显卡绘制。存档格式与原版引擎相同，可以互相读取。

## 构建

```sh
cargo run --release -p nscript-player -- <游戏文件夹>
```

其他平台的构建方法、测试和代码结构见 [docs/development.md](docs/development.md)（英文）。

## 许可证

GPL-2.0-or-later，见 [LICENSE](LICENSE)。部分模块移植自采用相同许可证的 ONScripter，这些模块注明了来源并保留了原版权声明。
