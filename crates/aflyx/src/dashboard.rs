//! Dashboard web local: página HTML y WebSocketraw (sin dependencias WS),
//! que emite eventos del daemon. El WS exige el token y corre en el puerto
//! `bind_port + 1`, para no interferir con el API HTTP.

use crate::server::AppState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Response},
};
use base64::Engine;
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::{net::SocketAddr, sync::Arc, time::Duration};

#[derive(Deserialize)]
pub struct WsQuery {
    token: String,
    #[serde(default)]
    since: i64,
}

pub async fn page() -> Html<&'static str> {
    Html(HTML)
}

pub async fn ws_info(Query(query): Query<WsQuery>, State(state): State<AppState>) -> Response {
    if !state
        .token
        .as_deref()
        .map(|token| crate::ext_compat::constant_eq(token, &query.token))
        .unwrap_or(false)
    {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let port = state
        .cfg
        .server
        .bind
        .rsplit(':')
        .next()
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(8787)
        + 1;
    axum::Json(serde_json::json!({"url": format!("ws://127.0.0.1:{port}"), "since": query.since}))
        .into_response()
}

pub fn spawn(state: Arc<AppState>, port: u16) {
    tokio::spawn(async move {
        let addr = SocketAddr::from(([127, 0, 0, 1], port));
        let Ok(listener) = tokio::net::TcpListener::bind(addr).await else {
            return;
        };
        loop {
            if let Ok((stream, _)) = listener.accept().await {
                let state = state.clone();
                tokio::spawn(async move { handle(stream, state).await });
            }
        }
    });
}

async fn handle(mut stream: tokio::net::TcpStream, state: Arc<AppState>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut request = vec![0u8; 8192];
    let Ok(n) = stream.read(&mut request).await else {
        return;
    };
    let request = String::from_utf8_lossy(&request[..n]).to_string();
    let key = request.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        if name.eq_ignore_ascii_case("sec-websocket-key") {
            Some(value.trim().to_string())
        } else {
            None
        }
    });
    let Some(key) = key else { return };
    let token = request
        .split_once("token=")
        .map(|(_, rest)| rest.split([' ', '&', '\r']).next().unwrap_or(""))
        .unwrap_or("");
    if !state
        .token
        .as_deref()
        .map(|expected| crate::ext_compat::constant_eq(expected, token))
        .unwrap_or(false)
    {
        let _ = stream
            .write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    }
    let mut sha = Sha1::new();
    sha.update(key.as_bytes());
    sha.update(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    let accept = base64::engine::general_purpose::STANDARD.encode(sha.finalize());
    let response = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
    );
    if stream.write_all(response.as_bytes()).await.is_err() {
        return;
    }
    let mut since = request
        .split_once("since=")
        .and_then(|(_, rest)| rest.split([' ', '&', '\r']).next())
        .and_then(|value| value.parse().ok())
        .unwrap_or(0i64);
    let mut interval = tokio::time::interval(Duration::from_millis(500));
    loop {
        interval.tick().await;
        let Ok(events) = state.store.list_events_since(since, 50) else {
            break;
        };
        for event in events {
            if let Some(id) = event.get("id").and_then(serde_json::Value::as_i64) {
                since = since.max(id);
            }
            let payload = event.to_string().into_bytes();
            let mut frame = vec![0x81];
            match payload.len() {
                0..=125 => frame.push(payload.len() as u8),
                126..=65535 => {
                    frame.push(126);
                    frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
                }
                _ => {
                    frame.push(127);
                    frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
                }
            }
            frame.extend_from_slice(&payload);
            if stream.write_all(&frame).await.is_err() {
                return;
            }
        }
    }
}

const HTML: &str = r#"<!doctype html>
<html lang="es"><head><meta charset="utf-8"><title>AflyxCode</title>
<style>body{font:14px system-ui;background:#101317;color:#dce3ea;margin:0;padding:1rem}
h1{font-size:1.2rem}#events{white-space:pre-wrap;background:#171c22;padding:1rem;border-radius:8px;min-height:40vh}
.panel{display:flex;gap:.5rem;flex-wrap:wrap;margin:.5rem 0}
button,input{background:#1d242e;color:#dce3ea;border:1px solid #333;padding:.35rem .6rem;border-radius:6px}
#sessions button.active{border-color:#7dd3fc}</style>
</head><body><h1>AflyxCode</h1>
<div class="panel"><button id="new">Nueva sesión</button><span id="current">(sin sesión)</span></div>
<div class="panel" id="sessions"></div>
<form class="panel" id="send"><input id="msg" size="60" placeholder="Mensaje para el agente"><button>Enviar</button></form>
<div id="events">Conectando…</div>
<script>
const token=new URLSearchParams(location.search).get('token')||'';
const H={Authorization:'Bearer '+token,'Content-Type':'application/json'};
let current=null;
async function loadSessions(){
 const r=await fetch('/api/session',{headers:H}); const v=await r.json();
 const list=v.data||v.sessions||[];
 const box=document.getElementById('sessions'); box.innerHTML='';
 for(const s of list){const b=document.createElement('button');b.textContent=s.id||s.sessionID||'?';if(b.textContent===current)b.className='active';b.onclick=()=>{current=b.textContent;document.getElementById('current').textContent=current;loadSessions()};box.appendChild(b)}
 if(!current&&list.length){current=list[0].id;document.getElementById('current').textContent=current}
}
document.getElementById('new').onclick=async()=>{const id='web-'+Date.now();await fetch('/api/session',{method:'POST',headers:H,body:JSON.stringify({id})});current=id;document.getElementById('current').textContent=id;loadSessions()};
document.getElementById('send').onsubmit=async e=>{e.preventDefault();const inp=document.getElementById('msg');if(!current||!inp.value)return;await fetch('/api/session/'+encodeURIComponent(current)+'/message',{method:'POST',headers:H,body:JSON.stringify({role:'user',content:inp.value})});inp.value=''};
loadSessions().catch(()=>{});
fetch('/dashboard/ws?token='+encodeURIComponent(token)).then(r=>r.json()).then(info=>{
 const ws=new WebSocket(info.url+'?token='+encodeURIComponent(token)+'&since='+info.since);
 ws.onmessage=e=>{const n=document.getElementById('events');n.textContent+=e.data+'\n';n.scrollTop=n.scrollHeight};
 ws.onclose=()=>{document.getElementById('events').textContent+='\n(desconectado)'};
});
</script></body></html>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagina_y_info_ws_tienen_token() {
        assert!(HTML.contains("fetch('/dashboard/ws?token='"));
        assert!(HTML.contains("onmessage"));
        assert!(HTML.contains("/api/session"));
    }

    #[test]
    fn token_se_compara_en_tiempo_constante() {
        assert!(crate::ext_compat::constant_eq("secreto", "secreto"));
        assert!(!crate::ext_compat::constant_eq("secreto", "malvado"));
        assert!(!crate::ext_compat::constant_eq("abc", "ab"));
    }
}
