//! 绘图客户端：egui 负责 UI，tokio 后台任务负责 WebSocket 网络 IO。
//! 两者通过 mpsc 通道传递 DrawMessage，避免阻塞 GUI 主线程。

use common::DrawMessage;
use eframe::egui;
use futures_util::{SinkExt, StreamExt};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use tokio::sync::mpsc as tokio_mpsc;
use tokio_tungstenite::{connect_async, tungstenite::Message as WsMessage};

const SERVER_URL: &str = "ws://127.0.0.1:8080";

fn main() -> Result<(), eframe::Error> {
    let options = eframe::NativeOptions::default();
    eframe::run_native(
        "协作绘图板",
        options,
        Box::new(|cc| {
            install_chinese_font(&cc.egui_ctx);
            Box::new(DrawingApp::new())
        }),
    )
}

/// egui 默认字体不含中文，加载 Windows 自带中文字体，让按钮和状态文字可见。
fn install_chinese_font(ctx: &egui::Context) {
    let candidates = [
        "C:/Windows/Fonts/simhei.ttf",
        "C:/Windows/Fonts/Deng.ttf",
        "C:/Windows/Fonts/msyh.ttc",
    ];
    for path in candidates {
        if let Ok(bytes) = std::fs::read(path) {
            let mut fonts = egui::FontDefinitions::default();
            fonts
                .font_data
                .insert("chinese".to_owned(), egui::FontData::from_owned(bytes));
            fonts
                .families
                .entry(egui::FontFamily::Proportional)
                .or_default()
                .insert(0, "chinese".to_owned());
            fonts
                .families
                .entry(egui::FontFamily::Monospace)
                .or_default()
                .insert(0, "chinese".to_owned());
            ctx.set_fonts(fonts);
            return;
        }
    }
    eprintln!("未找到中文字体，界面文字可能显示为空白");
}

struct DrawingApp {
    /// 本地维护的绘图命令列表，按顺序重放即可得到当前画布。
    draw_commands: Vec<DrawMessage>,
    is_drawing: bool,
    last_pos: egui::Pos2,
    current_color: egui::Color32,
    eraser: bool,
    /// UI -> 网络任务。
    outgoing: tokio_mpsc::UnboundedSender<DrawMessage>,
    /// 网络任务 -> UI。
    incoming: Receiver<DrawMessage>,
    status_rx: Receiver<String>,
    status: String,
}

impl DrawingApp {
    fn new() -> Self {
        let (incoming_tx, incoming_rx) = mpsc::channel::<DrawMessage>();
        let (status_tx, status_rx) = mpsc::channel::<String>();
        let (outgoing_tx, outgoing_rx) = tokio_mpsc::unbounded_channel::<DrawMessage>();

        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("创建 tokio 运行时失败");
            runtime.block_on(network_loop(outgoing_rx, incoming_tx, status_tx));
        });

        Self {
            draw_commands: Vec::new(),
            is_drawing: false,
            last_pos: egui::pos2(0.0, 0.0),
            current_color: egui::Color32::RED,
            eraser: false,
            outgoing: outgoing_tx,
            incoming: incoming_rx,
            status_rx,
            status: "连接服务器中…".to_string(),
        }
    }
}

/// 网络任务：断线后自动重连；不在 egui 的 update 里做任何阻塞 IO。
async fn network_loop(
    mut outgoing: tokio_mpsc::UnboundedReceiver<DrawMessage>,
    incoming: Sender<DrawMessage>,
    status: Sender<String>,
) {
    loop {
        let _ = status.send("连接服务器中…".to_string());
        match connect_async(SERVER_URL).await {
            Ok((ws_stream, _)) => {
                let _ = status.send(format!("已连接 {SERVER_URL}"));
                let (mut write, mut read) = ws_stream.split();
                let hello = DrawMessage::Connect.to_json();
                let _ = write.send(WsMessage::Text(hello.into())).await;

                loop {
                    tokio::select! {
                        Some(cmd) = outgoing.recv() => {
                            let text = cmd.to_json();
                            if write.send(WsMessage::Text(text.into())).await.is_err() {
                                break;
                            }
                        }
                        msg = read.next() => {
                            match msg {
                                Some(Ok(WsMessage::Text(text))) => {
                                    match DrawMessage::from_json(&text) {
                                        Ok(cmd) => { let _ = incoming.send(cmd); }
                                        Err(err) => eprintln!("收到非法消息: {err}"),
                                    }
                                }
                                Some(Ok(_)) => {}
                                Some(Err(err)) => {
                                    eprintln!("WebSocket 读取失败: {err}");
                                    break;
                                }
                                None => break,
                            }
                        }
                    }
                }
                let _ = status.send("与服务器断开，正在重连…".to_string());
            }
            Err(err) => {
                eprintln!("连接服务器失败: {err}");
                let _ = status.send("未连接服务器，正在重试…".to_string());
            }
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

impl eframe::App for DrawingApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 把网络任务收到的消息应用到本地画布。
        while let Ok(cmd) = self.incoming.try_recv() {
            match cmd {
                DrawMessage::ClearCanvas => self.draw_commands.clear(),
                DrawMessage::Line { .. } | DrawMessage::Erase { .. } => {
                    self.draw_commands.push(cmd)
                }
                _ => {}
            }
        }
        while let Ok(status) = self.status_rx.try_recv() {
            self.status = status;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("颜色：");
                ui.color_edit_button_srgba(&mut self.current_color);
                ui.toggle_value(&mut self.eraser, "橡皮擦");
                if ui.button("清空画布").clicked() {
                    self.draw_commands.clear();
                    let _ = self.outgoing.send(DrawMessage::ClearCanvas);
                }
                ui.label(&self.status);
            });
            ui.separator();
            ui.label("按住鼠标左键拖拽绘图。先启动 server，再打开多个 client 即可协作。");

            let (response, painter) =
                ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());

            if response.drag_started() {
                if let Some(pos) = response.interact_pointer_pos() {
                    self.is_drawing = true;
                    self.last_pos = pos;
                }
            }
            if response.drag_stopped() {
                self.is_drawing = false;
            }
            if self.is_drawing {
                if let Some(pos) = response.interact_pointer_pos() {
                    let cmd = if self.eraser {
                        DrawMessage::Erase {
                            x1: self.last_pos.x,
                            y1: self.last_pos.y,
                            x2: pos.x,
                            y2: pos.y,
                        }
                    } else {
                        DrawMessage::Line {
                            x1: self.last_pos.x,
                            y1: self.last_pos.y,
                            x2: pos.x,
                            y2: pos.y,
                            color: format!(
                                "#{:02x}{:02x}{:02x}",
                                self.current_color.r(),
                                self.current_color.g(),
                                self.current_color.b()
                            ),
                        }
                    };
                    self.draw_commands.push(cmd.clone());
                    let _ = self.outgoing.send(cmd);
                    self.last_pos = pos;
                }
            }

            for cmd in &self.draw_commands {
                match cmd {
                    DrawMessage::Line {
                        x1,
                        y1,
                        x2,
                        y2,
                        color,
                    } => {
                        painter.line_segment(
                            [egui::pos2(*x1, *y1), egui::pos2(*x2, *y2)],
                            egui::Stroke::new(3.0_f32, parse_hex_color(color)),
                        );
                    }
                    DrawMessage::Erase { x1, y1, x2, y2 } => {
                        painter.line_segment(
                            [egui::pos2(*x1, *y1), egui::pos2(*x2, *y2)],
                            egui::Stroke::new(12.0_f32, egui::Color32::WHITE),
                        );
                    }
                    _ => {}
                }
            }
        });

        // 让 UI 持续轮询网络通道。
        ctx.request_repaint();
    }
}

/// 把 "#ff0000" 解析成 egui 颜色；非法输入回退为白色。
fn parse_hex_color(s: &str) -> egui::Color32 {
    if !s.starts_with('#') || s.len() != 7 {
        return egui::Color32::WHITE;
    }
    let r = u8::from_str_radix(s.get(1..3).unwrap_or("ff"), 16).unwrap_or(255);
    let g = u8::from_str_radix(s.get(3..5).unwrap_or("ff"), 16).unwrap_or(255);
    let b = u8::from_str_radix(s.get(5..7).unwrap_or("ff"), 16).unwrap_or(255);
    egui::Color32::from_rgb(r, g, b)
}
