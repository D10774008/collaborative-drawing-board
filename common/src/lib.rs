//! common 库：服务端和客户端共享的消息定义。
//! 两边都依赖这个包，避免复制结构体导致解析不一致。

use serde::{Deserialize, Serialize};

/// 客户端与服务器之间传递的全部指令。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum DrawMessage {
    /// 客户端连接握手。
    Connect,
    /// 客户端断开。
    Disconnect,
    /// 画一条线段：起点 (x1,y1)、终点 (x2,y2)，color 是 "#RRGGBB"。
    Line {
        x1: f32,
        y1: f32,
        x2: f32,
        y2: f32,
        color: String,
    },
    /// 橡皮擦：教程中用白色粗线模拟。
    Erase { x1: f32, y1: f32, x2: f32, y2: f32 },
    /// 清空全部画布。
    ClearCanvas,
    /// 心跳包，防止连接被断开。
    HeartBeat,
}

impl DrawMessage {
    /// 序列化为 JSON 字符串。
    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("DrawMessage 序列化失败")
    }

    /// 从 JSON 字符串反序列化。
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_message_serde() {
        let msg = DrawMessage::Line {
            x1: 10.0,
            y1: 10.0,
            x2: 100.0,
            y2: 100.0,
            color: "#ff0000".to_string(),
        };
        let json_str = msg.to_json();
        println!("序列化结果：{}", json_str);
        let msg_back = DrawMessage::from_json(&json_str).unwrap();
        assert_eq!(msg_back, msg);
    }

    #[test]
    fn test_clear_canvas_serde() {
        let json_str = DrawMessage::ClearCanvas.to_json();
        assert_eq!(json_str, "\"ClearCanvas\"");
        assert_eq!(
            DrawMessage::from_json(&json_str).unwrap(),
            DrawMessage::ClearCanvas
        );
    }
}
