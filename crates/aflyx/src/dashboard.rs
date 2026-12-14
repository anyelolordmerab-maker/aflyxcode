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
<html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>AflyxCode · consola</title>
<style>
:root{--bg:#0d1117;--panel:#161b22;--panel2:#1c2430;--line:#30363d;--fg:#e6edf3;--muted:#8b949e;--accent:#7dd3fc;--green:#8fd28c;--red:#ff7b72}
*{box-sizing:border-box}body{margin:0;font:14px/1.5 ui-sans-serif,system-ui,-apple-system,"Segoe UI",sans-serif;background:radial-gradient(1200px 600px at 20% -10%,#12202c,var(--bg));color:var(--fg);height:100vh;display:flex;flex-direction:column}
header{display:flex;align-items:center;gap:1rem;padding:.8rem 1.2rem;border-bottom:1px solid var(--line);background:rgba(13,17,23,.85);backdrop-filter:blur(8px)}
header b{font-size:1.05rem;letter-spacing:.02em}header b span{color:var(--accent)}
.badge{font-size:.75rem;color:var(--muted);border:1px solid var(--line);border-radius:99px;padding:.15rem .6rem}
.badge.live{color:var(--green);border-color:#2a5a36}
main{flex:1;display:grid;grid-template-columns:240px minmax(0,1fr) 300px;gap:1rem;padding:1rem;min-height:0}
@media(max-width:900px){main{grid-template-columns:1fr;overflow:auto}}
.panel{background:var(--panel);border:1px solid var(--line);border-radius:12px;display:flex;flex-direction:column;min-height:0;overflow:hidden}
.panel h2{font-size:.72rem;text-transform:uppercase;letter-spacing:.12em;color:var(--muted);margin:0;padding:.7rem .9rem;border-bottom:1px solid var(--line)}
.panel .body{padding:.7rem .9rem;overflow:auto;flex:1}
#sessions button{display:block;width:100%;text-align:left;margin:.2rem 0}
button,input,textarea{font:inherit;background:var(--panel2);color:var(--fg);border:1px solid var(--line);border-radius:8px;padding:.45rem .65rem}
button{cursor:pointer}button:hover{border-color:var(--accent)}button.active{border-color:var(--accent);box-shadow:inset 0 0 0 1px var(--accent)}
#messages{white-space:pre-wrap;display:flex;flex-direction:column;gap:.5rem}
.msg{border:1px solid var(--line);border-radius:10px;padding:.5rem .7rem;background:#121821}
.msg.user{border-left:3px solid var(--accent)}.msg.assistant{border-left:3px solid var(--green)}.msg.error{border-left:3px solid var(--red)}
form.composer{display:flex;gap:.5rem;padding:.7rem;border-top:1px solid var(--line)}
form.composer input{flex:1}
#events{white-space:pre-wrap;font:12px/1.45 ui-monospace,SFMono-Regular,Menlo,monospace;color:var(--muted)}
.kv{display:flex;justify-content:space-between;gap:.5rem;padding:.2rem 0;border-bottom:1px dashed var(--line)}
.kv span:last-child{color:var(--accent)}
</style></head><body>
<header><b>Aflyx<span>Code</span></b><span class="badge" id="current">(sin sesión)</span><span class="badge live" id="status">conectando…</span></header>
<main>
<section class="panel"><h2>Sesiones</h2><div class="body">
<button id="new">+ Nueva sesión</button><input id="filter" placeholder="Filtrar sesiones" style="width:100%;margin-top:.6rem">
<div id="sessions" style="margin-top:.5rem"></div></div></section>
<section class="panel"><h2>Conversación</h2><div class="body" id="messages">(sin mensajes)</div>
<form class="composer" id="send"><input id="msg" placeholder="Mensaje para el agente" autocomplete="off"><button>Enviar</button></form></section>
<section class="panel"><h2>Estado en vivo</h2><div class="body"><div id="info"></div><h2 style="padding:.6rem 0;border:0">Proveedores</h2><div id="providers">Cargando…</div><h2 style="padding:.6rem 0;border:0">Configuración</h2><div id="settings">Cargando…</div><h2 style="padding:.6rem 0;border:0">Eventos</h2><div id="events">Conectando…</div></div></section>
</main>
<script>
const token=new URLSearchParams(location.search).get('token')||'';
const H={Authorization:'Bearer '+token,'Content-Type':'application/json'};
let current=null,sessions=[];
function esc(s){return String(s).replace(/[&<>]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;'}[c]))}
async function loadSessions(){
 const r=await fetch('/api/session',{headers:H});const v=await r.json();sessions=v.data||v.sessions||[];
 const q=(document.getElementById('filter').value||'').toLowerCase();const box=document.getElementById('sessions');box.innerHTML='';
 for(const s of sessions){const id=s.id||s.sessionID||'?';if(q&&!id.toLowerCase().includes(q))continue;const b=document.createElement('button');b.textContent=id;b.className=id===current?'active':'';b.onclick=()=>select(id);box.appendChild(b)}
 if(!current&&sessions.length)select(sessions[0].id||sessions[0].sessionID);
}
function select(id){current=id;document.getElementById('current').textContent=id;loadSessions();loadMessages()}
async function loadMessages(){
 const n=document.getElementById('messages');if(!current){n.textContent='(sin mensajes)';return}
 const r=await fetch('/api/session/'+encodeURIComponent(current)+'/message',{headers:H});const v=await r.json();
 const list=v.data||v.messages||[];n.innerHTML='';
 for(const m of list){const d=document.createElement('div');d.className='msg '+esc(m.role||'assistant');d.textContent=(m.role||'assistant')+': '+(typeof m.content==='string'?m.content:JSON.stringify(m.content));n.appendChild(d)}
 n.scrollTop=n.scrollHeight;
}
document.getElementById('filter').oninput=loadSessions;
document.getElementById('new').onclick=async()=>{const id='web-'+Date.now();await fetch('/api/session',{method:'POST',headers:H,body:JSON.stringify({id})});select(id)};
document.getElementById('send').onsubmit=async e=>{e.preventDefault();const inp=document.getElementById('msg');if(!current||!inp.value)return;await fetch('/api/session/'+encodeURIComponent(current)+'/message',{method:'POST',headers:H,body:JSON.stringify({role:'user',content:inp.value})});inp.value='';loadMessages()};
async function loadProviders(){
 const box=document.getElementById('providers');try{
 const r=await fetch('/api/provider',{headers:H});const v=await r.json();const list=v.data||v.providers||[];
 box.innerHTML=list.length?'':'<div class="kv"><span>sin proveedores</span><span></span></div>';
 for(const prov of list){const id=prov.id||prov.name||'?';const models=Array.isArray(prov.models)?prov.models.length:'?';const d=document.createElement('div');d.className='kv';d.innerHTML='<span>'+esc(id)+'</span><span>'+esc(models)+' modelos</span>';box.appendChild(d)}
 }catch(_){box.textContent='no disponible'}
}
async function loadSettings(){
 const box=document.getElementById('settings');try{
 const r=await fetch('/api/config',{headers:H});const v=await r.json();const cfg=v.data||v;
 box.innerHTML='';
 for(const [k,val] of Object.entries(cfg).slice(0,12)){if(typeof val==='object')continue;const d=document.createElement('div');d.className='kv';d.innerHTML='<span>'+esc(k)+'</span><span>'+esc(val)+'</span>';box.appendChild(d)}
 }catch(_){box.textContent='no disponible'}
}
loadSessions().catch(()=>{});loadProviders();loadSettings();
fetch('/dashboard/ws?token='+encodeURIComponent(token)).then(r=>r.json()).then(info=>{
 const ws=new WebSocket(info.url+'?token='+encodeURIComponent(token)+'&since='+info.since);
 ws.onopen=()=>{document.getElementById('status').textContent='en vivo'};
 ws.onmessage=e=>{const n=document.getElementById('events');n.textContent+=e.data+'\n';n.scrollTop=n.scrollHeight;
  try{const j=JSON.parse(e.data);const box=document.getElementById('info');box.innerHTML='';for(const [k,v] of Object.entries(j)){if(typeof v==='object')continue;const d=document.createElement('div');d.className='kv';d.innerHTML='<span>'+esc(k)+'</span><span>'+esc(v)+'</span>';box.appendChild(d)}}catch(_){}};
 ws.onclose=()=>{document.getElementById('status').textContent='desconectado';document.getElementById('events').textContent+='\n(desconectado)'};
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
