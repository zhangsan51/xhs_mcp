# xhs_mcp

![License](https://img.shields.io/badge/license-MIT-blue.svg)
![Language](https://img.shields.io/badge/language-Rust-orange.svg)
![MCP](https://img.shields.io/badge/protocol-MCP%20stdio-green.svg)

> **仅供学习研究使用 / For Educational Purposes Only**
>
> 仓库地址：<https://github.com/zhangsan51/xhs_mcp>

## ⚠️ 免责声明

1. **学习用途**：本项目仅供学习 Rust 网络编程、MCP 服务开发与签名算法研究使用。
2. **严禁商用**：严禁用于任何商业用途、黑灰产或其他非法目的。
3. **后果自负**：使用本项目产生的任何后果（包括但不限于账号封禁、法律责任）由使用者自行承担。
4. **接口变动**：项目基于特定时间点的目标网站状态开发，不保证长期有效性。
5. **合规使用**：请遵守《中华人民共和国网络安全法》及目标网站的用户协议与 robots 规则。

## 📖 项目概述

`xhs_mcp` 是一个 **100% Rust** 的小红书 Web 端 API 工具集，同时提供两种运行形态：

- **`xhs-rs`**：Axum HTTP 服务，对外暴露 27 个 REST 接口与 Swagger 文档。
- **`xhs-mcp`**：MCP stdio 服务，把同一套 27 个能力封装为 MCP tools，供 AI 客户端直接拉起调用。

两者共享同一套业务函数、签名实现与 `AppState` 登录状态，**无需浏览器、无需 Python、无需 Docker**。

### 核心实现

- **请求签名**：`crates/xhs-signer` 纯 Rust 实现 `XYS_` / `XYW_` / `X-S-Common` 等签名算法。
- **访客 Cookie**：`a1`、`webId`、`gid` 等通过纯算法生成。
- **二维码登录**：创建二维码、轮询状态、471 风控二次验证全部由 Rust 调用官方 API 完成。
- **会话持久化**：Cookie 保存到当前工作目录下的 `cookie.json`（主站）与 `cookie-creator.json`（创作者中心）。
- **二维码图片**：MCP 登录相关工具在 JSON 文本之外额外返回 `image/png` 内容块，并自动在默认浏览器打开二维码页面（同一二维码 URL 只打开一次，可在浏览器中直接扫码）。

## 🚀 快速开始

**环境要求**：Rust stable（edition 2021）。

### 1. 构建

```bash
cargo build --release --bins
```

产物：

- `target/release/xhs-rs`（Windows：`xhs-rs.exe`）— HTTP 服务
- `target/release/xhs-mcp`（Windows：`xhs-mcp.exe`）— MCP stdio 服务

> 若构建环境无法下载 Swagger UI 静态资源，可设置 `SWAGGER_UI_DOWNLOAD_URL` 指向本地缓存的 `v5.17.14.zip`。

### 2. 启动 HTTP 服务（xhs-rs）

```bash
# 默认监听 0.0.0.0:3000
cargo run --release --bin xhs-rs

# 也可直接运行产物
./target/release/xhs-rs
```

端口优先级：`XHS_API_PORT` > `PORT` > `3000`。

```bash
XHS_API_PORT=3001 cargo run --release --bin xhs-rs
```

启动后访问：

- Swagger UI：<http://127.0.0.1:3000/docs>
- OpenAPI JSON：<http://127.0.0.1:3000/api-docs/openapi.json>

### 3. 配置 MCP 服务（xhs-mcp）

`xhs-mcp` 通过 stdio 与 MCP 客户端通信，由客户端按需拉起，日志只写入 stderr。示例客户端配置：

```json
{
  "mcpServers": {
    "xhs-mcp": {
      "command": "/absolute/path/to/xhs_mcp/target/release/xhs-mcp",
      "args": [],
      "cwd": "/absolute/path/to/xhs_mcp"
    }
  }
}
```

Windows 示例：

```json
{
  "mcpServers": {
    "xhs-mcp": {
      "command": "F:/rust/XHS_RS_TOOLS/target/release/xhs-mcp.exe",
      "args": [],
      "cwd": "F:/rust/XHS_RS_TOOLS"
    }
  }
}
```

> `cwd` **必须是仓库根目录**，`cookie.json` / `cookie-creator.json` 按进程工作目录读写，与 HTTP 服务规则一致。

### 4. CLI 演示（可选）

先启动 `xhs-rs`，再运行 Python 演示脚本（仅依赖 Python 3.10+ 标准库，可选 `qrcode` 用于终端二维码）：

```bash
python client_demo.py --mode user
python client_demo.py --mode creator
python client_demo.py --mode api
```

默认请求 `http://127.0.0.1:3000`，可通过 `--base-url` 或环境变量 `XHS_BASE_URL` 覆盖。

## 🔐 登录流程

### MCP 工具流程

```text
xhs_auth_guest_init
        ↓
xhs_auth_qrcode_create      → 返回 JSON 文本 + 登录二维码 PNG
        ↓
xhs_auth_qrcode_status      → 轮询直到 code_status=2；出现 verify_url 时返回二次验证二维码 PNG
```

创作者中心类似：

```text
xhs_creator_guest_init
        ↓
xhs_creator_qrcode_create   → 参数 { "cookies": {...} }，返回 JSON 文本 + PNG
        ↓
xhs_creator_qrcode_status   → 参数 { "qr_id": "...", "cookies": {...} }
```

### HTTP 接口流程

```text
POST /api/auth/guest-init
POST /api/auth/qrcode/create
GET  /api/auth/qrcode/status
```

- `code_status=0`：等待扫码
- `code_status=1`：已扫码，等待确认（或等待二次验证）
- `code_status=2`：登录成功，服务端自动保存 `cookie.json`

创作者中心对应接口前缀为 `/api/creator/auth/...`，登录成功后保存 `cookie-creator.json`。

## 🧰 MCP Tools 与 REST API

MCP 工具名与 HTTP 能力一一对应。工具统一返回紧凑 JSON 文本；`success=false` 时以 MCP tool error（`isError=true`）返回，不抛出 JSON-RPC protocol error。参数通过 `tools/list` 的 `inputSchema` 获取。

| 分组 | MCP Tool | HTTP 接口 | 说明 / 参数要点 |
| :--- | :--- | :--- | :--- |
| 搜索 | `xhs_search_trending` | `GET /api/search/trending` | 猜你想搜 |
| 搜索 | `xhs_search_recommend` | `GET /api/search/recommend` | 搜索推荐，参数 `{ keyword }` |
| 搜索 | `xhs_search_notes` | `POST /api/search/notes` | 搜索笔记；`page_size` 建议 20 |
| 搜索 | `xhs_search_onebox` | `POST /api/search/onebox` | 搜索 OneBox（`keyword`、`search_id`、`biz_type`） |
| 搜索 | `xhs_search_filter` | `GET /api/search/filter` | 搜索筛选器，参数 `{ keyword, search_id }` |
| 搜索 | `xhs_search_users` | `POST /api/search/usersearch` | 搜索用户 |
| 用户 | `xhs_user_me` | `GET /api/user/me` | 页面-我（当前登录用户） |
| 用户 | `xhs_user_profile` | `POST /api/user/profile` | 用户公开资料，参数 `{ user_id }` |
| Feed | `xhs_feed_recommend` | `POST /api/feed/homefeed/recommend` | 主页发现-推荐（固定参数） |
| Feed | `xhs_feed_category` | `POST /api/feed/homefeed/{category}` | 主页发现-频道，参数 `{ category, ...分页 }` |
| 笔记 | `xhs_note_page` | `GET /api/note/page` | 笔记评论列表 |
| 笔记 | `xhs_note_detail` | `POST /api/note/detail` | 笔记详情 |
| 笔记 | `xhs_note_by_share_url` | `POST /api/note/by-share-url` | 通过分享链接获取笔记详情 |
| 通知 | `xhs_notification_mentions` | `GET /api/notification/mentions` | 通知页-评论和@ |
| 通知 | `xhs_notification_connections` | `GET /api/notification/connections` | 通知页-新增关注 |
| 通知 | `xhs_notification_likes` | `GET /api/notification/likes` | 通知页-赞和收藏 |
| 媒体 | `xhs_note_video` | `POST /api/note/video` | 视频地址解析 |
| 媒体 | `xhs_note_images` | `POST /api/note/images` | 图片地址解析（有水印/无水印） |
| 媒体 | `xhs_media_download` | `POST /api/media/download` | 媒体下载到服务端本地路径（仅白名单 CDN 域名） |
| 登录 | `xhs_auth_guest_init` | `POST /api/auth/guest-init` | 初始化访客会话 |
| 登录 | `xhs_auth_qrcode_create` | `POST /api/auth/qrcode/create` | 创建登录二维码；成功额外返回 PNG |
| 登录 | `xhs_auth_qrcode_status` | `GET /api/auth/qrcode/status` | 轮询状态；出现 `verify_url` 时额外返回 PNG |
| 创作者 | `xhs_creator_guest_init` | `POST /api/creator/auth/guest-init` | 初始化创作者访客会话 |
| 创作者 | `xhs_creator_qrcode_create` | `POST /api/creator/auth/qrcode/create` | 申请创作者登录二维码；成功额外返回 PNG |
| 创作者 | `xhs_creator_qrcode_status` | `POST /api/creator/auth/qrcode/status` | 轮询创作者登录状态并持久化 Cookie |
| 创作者 | `xhs_creator_user_info` | `GET /api/galaxy/user/info` | 创作者用户信息 |
| 创作者 | `xhs_creator_home_info` | `GET /api/galaxy/creator/home/personal_info` | 创作者主页信息 |

### Feed 频道

```text
recommend / fashion / food / cosmetics / movie_and_tv / career /
love / household_product / gaming / travel / fitness
```

分页细节见 `doc/homefeed_pagination.md` 及 `doc/*_pagination.md`。

## 🏗️ 项目结构

```text
xhs_mcp/
├── Cargo.toml                 # Workspace 根（xhs-rs + xhs-signer）
├── crates/xhs-signer/         # 纯 Rust 签名算法 crate
├── src/
│   ├── api/                   # 各业务域 API 封装
│   ├── auth/                  # 凭据存储与 Cookie 管理
│   ├── handlers/              # HTTP handlers 与共享业务函数
│   ├── models/                # 请求/响应模型
│   ├── signature/             # 同步签名服务
│   ├── mcp.rs                 # XhsMcpServer 与 27 个 MCP tools
│   ├── server.rs              # AppState、init_state、路由与 HTTP 启动
│   ├── openapi.rs             # OpenAPI 文档定义
│   ├── lib.rs                 # 库入口
│   ├── main.rs                # xhs-rs HTTP 二进制入口
│   └── bin/xhs-mcp.rs         # xhs-mcp MCP stdio 入口
├── client_demo.py             # HTTP 流程演示脚本
├── doc/                       # 分页参数说明
└── examples/                  # 示例
```

## ✅ 测试

```bash
# 构建两个二进制
cargo build --bins

# 运行库单元测试（xhs-rs + xhs-signer）
cargo test --workspace --lib
```

MCP 端到端验证可通过 MCP 客户端或直接向 `xhs-mcp` 的 stdin 发送 JSON-RPC 行：`initialize` → `notifications/initialized` → `tools/list` → `tools/call`。

## 🙏 致谢

- **[xhshow](https://github.com/Cloxl/xhshow)**：小红书签名算法参考，本项目已将其移植为纯 Rust crate `xhs-signer`。
- 所有开源贡献者。

## 📄 开源协议

[MIT License](LICENSE)

---
*以技术探索为名，行守法合规之事。*
