# 实时协作绘图板项目报告

## 1 项目简介

本项目基于 Rust 实现多用户实时协作绘图板。多个 egui GUI 客户端连接 WebSocket 中继服务器，绘图指令经 JSON 序列化后广播给其他客户端，各客户端本地重放指令渲染共享画布。

## 2 系统架构

系统分为三部分：`common` 公共库、`server` 中继服务器、`client` egui 客户端。

```text
client A  ──WebSocket(JSON DrawMessage)──┐
client B  ──WebSocket(JSON DrawMessage)──┼──> server 中继 ──广播──> 其他在线 client
client C  ──WebSocket(JSON DrawMessage)──┘
```

服务器只转发消息，不持久化画布，会话是临时的。所有客户端各自维护 `Vec<DrawMessage>`，按顺序重放得到当前画面。

## 3 网络协议设计

WebSocket 传输 JSON 序列化的 `DrawMessage`，使用 `serde` + `serde_json` 完成序列化与反序列化。完整字段说明见 `common/protocol.md`。

| 消息 | 含义 |
| --- | --- |
| `Connect` | 客户端连接握手 |
| `Disconnect` | 客户端断开 |
| `Line` | 线段：`x1/y1/x2/y2/color` |
| `Erase` | 橡皮擦线段：`x1/y1/x2/y2`，渲染为白色粗线 |
| `ClearCanvas` | 清空画布 |
| `HeartBeat` | 心跳包 |

## 4 客户端同步与冲突处理策略

1. 服务器不维护画布状态，只转发绘图指令；每个客户端本地维护完整绘图命令列表并渲染画布。
2. 服务器只把消息广播给**除发送者之外**的客户端，避免本地重复绘制。
3. 新接入客户端无法获取连接之前的历史指令。本项目采用教程简易策略：新用户只接收连接之后的新指令，报告如实说明该局限。
4. WebSocket 基于 TCP，同一连接内消息有序；不同客户端间因网络延迟可能存在微小渲染时间差。
5. 客户端检测 WebSocket 断开后提示“正在重连”，并每秒重试连接。

## 5 并发模型分析

- **服务器**：tokio 异步运行时；每个客户端连接对应两个异步任务——读任务接收消息并广播，写任务从 mpsc 队列取消息发回该客户端。共享的客户端表用 `RwLock<HashMap<ClientId, Sender<Message>>>` 保护。
- **客户端**：egui UI 主线程只处理界面与渲染；独立线程上的 tokio 当前线程运行时负责 WebSocket IO；`tokio::sync::mpsc` 负责 UI → 网络，`std::sync::mpsc` 负责网络 → UI。所有网络操作都在后台任务中，不在 `update()` 里 `await`，因此 GUI 不会被网络阻塞。

## 6 开发遇到的挑战

1. Rust 所有权与跨线程数据传递：用 `Arc<RwLock<...>>` 和 mpsc 通道解决。
2. egui 与 tokio 两套运行时共存：把网络放到独立线程，UI 只做非阻塞轮询。
3. 消息序列化一致性：服务端和客户端都依赖 `common` 包，不复制粘贴结构体。
4. 新客户端历史画布缺失：按教程选择简易方案，并在协议文档中说明限制。

## 7 运行截图与验证

下图为两个客户端同时在线时的实测截图：左侧窗口绘制后，右侧窗口同步出现相同线条；点击“清空画布”后两个窗口同时清空。

![双客户端同步绘图](docs/sync-drawing.png)

![清空画布同步](docs/after-clear.png)

## 8 总结与改进方向

当前版本已经可以完成多人实时画线、换色、橡皮擦和清空画布同步，并通过 `cargo test` 验证消息序列化与服务器广播逻辑。后续可改进：

- 服务器保存历史 `DrawMessage`，新客户端连接时补发全量画布；
- 用真正的图层遮罩实现橡皮擦；
- 给消息加客户端 ID 和序号，支持更严格的冲突处理与断线补发；
- 补充多人同时绘图、频繁开关客户端的压力测试与运行截图。
