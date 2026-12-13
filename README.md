# 实时协作绘图板（Rust Workspace）

多个 egui 客户端连接到 WebSocket 中继服务器，通过 JSON 序列化的 `DrawMessage` 同步绘图指令，实现共享画布。
项目用一个 Rust Workspace 管理三个子包：

| 子包 | 作用 |
| --- | --- |
| `common` | 公共库，定义 `DrawMessage`，服务端和客户端共用 |
| `server` | WebSocket 中继服务器，收到消息后广播给其他客户端 |
| `client` | egui GUI 客户端，本地渲染 + tokio 后台网络任务 |

## 1. 安装 Rust

Windows 下载并运行 <https://win.rustup.rs/x86_64> 的 `rustup-init.exe`；其他系统执行：

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

重启终端后验证：

```bash
rustc --version
cargo --version
```

## 2. 克隆与编译

```bash
git clone https://github.com/D10774008/collaborative-drawing-board.git
cd collaborative-drawing-board
cargo build
cargo test
```

常用单包命令：

```bash
cargo test -p common
cargo test -p server
```

## 3. 运行与演示

需要开三个终端（都在项目根目录）：

```bash
# 终端 1：启动服务器
cargo run -p server

# 终端 2：启动客户端 A
cargo run -p client

# 终端 3：启动客户端 B
cargo run -p client
```

在任一客户端按住鼠标拖拽即可画线；A 画线，B 会实时看到。颜色按钮可换颜色，“橡皮擦”用白色粗线模拟，“清空画布”会同步到其他客户端。

## 4. 协议与架构

- 消息定义：`common/src/lib.rs`
- 协议说明：`common/protocol.md`
- 服务器：监听 `127.0.0.1:8080`，收到消息广播给**除发送者外**的在线客户端，不保存画布。
- 客户端：egui 主线程只处理 UI；tokio 后台线程负责 WebSocket，用 mpsc 跨线程传递 `DrawMessage`，避免 GUI 卡死。

## 5. 已知限制

- 新加入的客户端看不到连接之前的历史绘图（教程简易方案）。
- 橡皮擦是白色粗线，不是真正的图层擦除。
- 断线后会自动重连，但重连期间的新画布不会自动补发。

更完整的课程报告见 `PROJECT_REPORT.md`。
