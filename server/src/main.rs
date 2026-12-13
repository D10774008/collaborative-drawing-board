//! WebSocket 中继服务器：收到某客户端消息后广播给其他在线客户端。
//! 服务器不保存画布，只转发消息。

use common::DrawMessage;
use futures_util::{SinkExt, StreamExt};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, RwLock};
use tokio_tungstenite::{accept_async, tungstenite::Message};

type ClientId = usize;
type ClientMap = Arc<RwLock<HashMap<ClientId, mpsc::Sender<Message>>>>;

#[tokio::main]
async fn main() {
    let addr = "127.0.0.1:8080";
    let listener = match TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(err) => {
            eprintln!("无法监听 {addr}: {err}");
            std::process::exit(1);
        }
    };
    println!("协作绘图板服务器启动，监听 {addr}");

    let clients: ClientMap = Arc::new(RwLock::new(HashMap::new()));
    if let Err(err) = serve(listener, clients).await {
        eprintln!("服务器异常退出: {err}");
    }
}

async fn serve(
    listener: TcpListener,
    clients: ClientMap,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut next_id: ClientId = 0;

    loop {
        let (stream, peer) = listener.accept().await?;
        let ws_stream = match accept_async(stream).await {
            Ok(stream) => stream,
            Err(err) => {
                eprintln!("WebSocket 握手失败: {err}");
                continue;
            }
        };

        let client_id = next_id;
        next_id += 1;
        let (mut write, mut read) = ws_stream.split();
        let (tx, mut rx) = mpsc::channel::<Message>(100);
        clients.write().await.insert(client_id, tx);
        println!(
            "客户端 {client_id} ({peer}) 已连接，当前在线 {} 人",
            clients.read().await.len()
        );

        let clients_for_reader = clients.clone();
        tokio::spawn(async move {
            while let Some(result) = read.next().await {
                match result {
                    Ok(msg) => {
                        if msg.is_text() {
                            if let Message::Text(text) = &msg {
                                match DrawMessage::from_json(text) {
                                    Ok(cmd) => println!("客户端 {client_id} 发送: {cmd:?}"),
                                    Err(err) => eprintln!("忽略非法消息: {err}"),
                                }
                            }
                            broadcast(&clients_for_reader, client_id, msg).await;
                        } else if msg.is_binary() {
                            broadcast(&clients_for_reader, client_id, msg).await;
                        }
                    }
                    Err(err) => {
                        eprintln!("客户端 {client_id} 读取失败: {err}");
                        break;
                    }
                }
            }
            clients_for_reader.write().await.remove(&client_id);
            println!("客户端 {client_id} 断开连接");
        });

        tokio::spawn(async move {
            while let Some(msg) = rx.recv().await {
                if write.send(msg).await.is_err() {
                    break;
                }
            }
        });
    }
}

/// 把消息发给除发送者之外的所有在线客户端。
async fn broadcast(clients: &ClientMap, from: ClientId, msg: Message) {
    let map = clients.read().await;
    for (&id, tx) in map.iter() {
        if id == from {
            continue;
        }
        match tx.try_send(msg.clone()) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => {
                eprintln!("客户端 {id} 消息积压，丢弃一条")
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::time::{timeout, Duration};
    use tokio_tungstenite::connect_async;

    #[tokio::test]
    async fn relay_broadcasts_to_other_client_only() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let clients: ClientMap = Arc::new(RwLock::new(HashMap::new()));
        let server = tokio::spawn(serve(listener, clients));

        let (mut a, _) = connect_async(format!("ws://{addr}")).await.unwrap();
        let (mut b, _) = connect_async(format!("ws://{addr}")).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;

        let line = DrawMessage::Line {
            x1: 1.0,
            y1: 2.0,
            x2: 3.0,
            y2: 4.0,
            color: "#ff0000".to_string(),
        };
        a.send(Message::Text(line.to_json().into())).await.unwrap();

        let received = timeout(Duration::from_secs(2), b.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(received.into_text().unwrap(), line.to_json());

        let echoed = timeout(Duration::from_millis(200), a.next()).await;
        assert!(echoed.is_err(), "发送方不应收到自己的消息");

        server.abort();
    }
}
