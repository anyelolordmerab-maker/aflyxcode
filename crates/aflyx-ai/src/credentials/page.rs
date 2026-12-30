//! Branded HTML pages for loopback OAuth callback servers (`packages/core/src/oauth/page.ts`).
//!
//! Self-contained HTML (no external assets); the markup, styles and scripts are byte-for-byte ports.

use once_cell::sync::Lazy;

/// Options for [`success`] / [`error`].
#[derive(Debug, Clone, Default)]
pub struct CallbackPageOptions<'a> {
    /// Friendly integration name shown as a subtitle, e.g. "xAI", "Snowflake", "MCP".
    pub provider: Option<&'a str>,
    /// Attempt to close the window shortly after success. Defaults to true.
    pub auto_close: Option<bool>,
}

impl<'a> CallbackPageOptions<'a> {
    pub fn provider(provider: &'a str) -> Self {
        Self {
            provider: Some(provider),
            auto_close: None,
        }
    }
}

pub fn success(options: &CallbackPageOptions<'_>) -> String {
    let message = match options.provider {
        Some(provider) => format!("AflyxCode is now connected to {}.", escape_html(provider)),
        None => "AflyxCode is now authorized.".to_string(),
    };
    render_document(
        "Authorization successful",
        &render_card(
            "success",
            "Authorization successful",
            &message,
            None,
            "You can close this window.",
        ),
        if options.auto_close == Some(false) {
            None
        } else {
            Some(AUTO_CLOSE_SCRIPT.to_string())
        },
    )
}

pub fn error(detail: &str, options: &CallbackPageOptions<'_>) -> String {
    let message = match options.provider {
        Some(provider) => format!(
            "AflyxCode couldn't finish connecting to {}.",
            escape_html(provider)
        ),
        None => "AflyxCode couldn't complete authorization.".to_string(),
    };
    render_document(
        "Authorization failed",
        &render_card(
            "error",
            "Authorization failed",
            &message,
            Some(detail),
            "Close this window and try again from AflyxCode.",
        ),
        None,
    )
}

/// `cancelled` (2.4.5): the neutral page for a sign-in the user declined (`error=access_denied` with a valid state).
pub fn cancelled(options: &CallbackPageOptions<'_>) -> String {
    let message = match options.provider {
        Some(provider) => format!("You didn't connect AflyxCode to {}.", escape_html(provider)),
        None => "AflyxCode wasn't connected.".to_string(),
    };
    render_document(
        "Authorization cancelled",
        &render_card(
            "cancelled",
            "Authorization cancelled",
            &message,
            None,
            "You can close this window.",
        ),
        None,
    )
}

/// For implicit-grant flows: a pending page whose script reads the URL fragment, POSTs it to `token_path`
/// and resolves to the success or error state in place.
pub fn bootstrap(token_path: &str, provider: Option<&str>) -> String {
    let message = match provider {
        Some(provider) => format!("Completing your {} authorization.", escape_html(provider)),
        None => "Completing authorization.".to_string(),
    };
    render_document(
        "Finishing sign-in",
        &render_card(
            "pending",
            "Finishing sign-in",
            &message,
            None,
            "You can close this window once sign-in finishes.",
        ),
        Some(bootstrap_script(token_path, provider)),
    )
}

fn render_card(
    status: &str,
    headline: &str,
    message: &str,
    detail: Option<&str>,
    footnote: &str,
) -> String {
    let detail = detail.map(str::trim).filter(|d| !d.is_empty());
    format!(
        r#"<main class="card" id="aflyx-card" data-status="{status}" role="status" aria-live="polite">
      <div class="brand">{WORDMARK}</div>
      <div class="status" aria-hidden="true">
        <span class="icon icon-pending">{ICON_SPINNER}</span>
        <span class="icon icon-success">{ICON_CHECK}</span>
        <span class="icon icon-error">{ICON_CROSS}</span>
        <span class="icon icon-cancelled">{ICON_DASH}</span>
      </div>
      <h1 class="headline" id="aflyx-headline">{headline}</h1>
      <p class="message" id="aflyx-message">{message}</p>
      <pre class="detail" id="aflyx-detail"{hidden}>{detail}</pre>
      <p class="footnote" id="aflyx-footnote">{footnote}</p>
    </main>"#,
        headline = escape_html(headline),
        hidden = if detail.is_some() { "" } else { " hidden" },
        detail = detail.map(escape_html).unwrap_or_default(),
        footnote = escape_html(footnote),
    )
}

fn render_document(title: &str, body: &str, script: Option<String>) -> String {
    let script = script
        .map(|s| format!("\n    <script>{s}</script>"))
        .unwrap_or_default();
    format!(
        r#"<!doctype html>
<html lang="en">
  <head>
    <meta charset="utf-8" />
    <meta name="viewport" content="width=device-width, initial-scale=1" />
    <meta name="robots" content="noindex" />
    <title>{title} · AflyxCode</title>
    <style>{styles}</style>
  </head>
  <body>
    {body}{script}
  </body>
</html>"#,
        title = escape_html(title),
        styles = &*STYLES,
    )
}

const AUTO_CLOSE_SCRIPT: &str = "setTimeout(function(){try{window.close()}catch(e){}},2500)";

fn bootstrap_script(token_path: &str, provider: Option<&str>) -> String {
    format!(
        "var PROVIDER={};\nvar TOKEN_URL=new URL({},window.location.origin).href;\n{}",
        script_string(provider.unwrap_or("")),
        script_string(token_path),
        BOOTSTRAP_BODY
    )
}

const BOOTSTRAP_BODY: &str = r##"(function(){
  var card=document.getElementById("aflyx-card"),headline=document.getElementById("aflyx-headline"),message=document.getElementById("aflyx-message"),detail=document.getElementById("aflyx-detail"),footnote=document.getElementById("aflyx-footnote");
  function fail(text){card.dataset.status="error";headline.textContent="Authorization failed";message.textContent=PROVIDER?("AflyxCode couldn't finish connecting to "+PROVIDER+"."):"AflyxCode couldn't complete authorization.";if(text){detail.textContent=text;detail.hidden=false}footnote.textContent="Close this window and try again from AflyxCode."}
  function ok(){card.dataset.status="success";headline.textContent="Authorization successful";message.textContent=PROVIDER?("AflyxCode is now connected to "+PROVIDER+"."):"AflyxCode is now authorized.";detail.hidden=true;footnote.textContent="You can close this window.";setTimeout(function(){try{window.close()}catch(e){}},2500)}
  try{
    var hash=new URLSearchParams((window.location.hash||"").slice(1));
    var search=new URLSearchParams(window.location.search||"");
    var err=hash.get("error")||search.get("error");
    var errDescription=hash.get("error_description")||search.get("error_description");
    var body=err?{error:err,error_description:errDescription||""}:{access_token:hash.get("access_token")||"",expires_in:hash.get("expires_in")||"0",state:hash.get("state")||""};
    fetch(TOKEN_URL,{method:"POST",headers:{"Content-Type":"application/json"},body:JSON.stringify(body)}).then(function(res){
      if(!res.ok)return res.text().catch(function(){return""}).then(function(t){throw new Error(t||("callback failed ("+res.status+")"))});
      if(err){fail(errDescription||err);return}
      ok();
    }).catch(function(e){fail(String(e&&e.message?e.message:e))});
  }catch(e){fail(String(e&&e.message?e.message:e))}
})()"##;

/// `JSON.stringify(value).replaceAll("<", "\\u003c")`.
fn script_string(value: &str) -> String {
    serde_json::to_string(value)
        .unwrap_or_default()
        .replace('<', "\\u003c")
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const LIGHT_VARS: &str = r##"
    --aflyx-bg: #f8f8f8;
    --aflyx-card: #fcfcfc;
    --aflyx-text-strong: #171717;
    --aflyx-text-base: #6f6f6f;
    --aflyx-text-weak: #8f8f8f;
    --aflyx-border-weak: #e5e5e5;
    --aflyx-icon-strong: #171717;
    --aflyx-icon-base: #8f8f8f;
    --aflyx-icon-weak: #dbdbdb;
    --aflyx-success: #2dba26;
    --aflyx-error: #ed4831;
    --aflyx-detail-bg: #fff8f6;
    --aflyx-detail-border: #fdc3b7;
    --aflyx-shadow: 0 16px 48px -6px rgba(0,0,0,.10), 0 6px 12px -2px rgba(0,0,0,.05), 0 1px 2px rgba(0,0,0,.06);"##;

const DARK_VARS: &str = r##"
    --aflyx-bg: #101010;
    --aflyx-card: #161616;
    --aflyx-text-strong: rgba(255,255,255,.936);
    --aflyx-text-base: rgba(255,255,255,.618);
    --aflyx-text-weak: rgba(255,255,255,.422);
    --aflyx-border-weak: #282828;
    --aflyx-icon-strong: #ededed;
    --aflyx-icon-base: #7e7e7e;
    --aflyx-icon-weak: #343434;
    --aflyx-success: #12c905;
    --aflyx-error: #fc533a;
    --aflyx-detail-bg: #28110c;
    --aflyx-detail-border: #6a1206;
    --aflyx-shadow: 0 16px 48px -6px rgba(0,0,0,.55), 0 6px 12px -2px rgba(0,0,0,.35), 0 1px 2px rgba(0,0,0,.4);"##;

const STYLES_TEMPLATE: &str = r##"
  :root { color-scheme: light dark;{LIGHT}
    --aflyx-font-sans: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    --aflyx-font-mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace;
  }
  @media (prefers-color-scheme: dark) { :root:not([data-theme="light"]) {{DARK} } }
  :root[data-theme="dark"] {{DARK} }
  :root[data-theme="light"] {{LIGHT} }

  * { box-sizing: border-box; }
  html, body { margin: 0; height: 100%; }
  body {
    min-height: 100vh;
    display: grid;
    place-items: center;
    padding: 24px;
    background: var(--aflyx-bg);
    color: var(--aflyx-text-base);
    font-family: var(--aflyx-font-sans);
    line-height: 1.5;
    -webkit-font-smoothing: antialiased;
    text-rendering: optimizeLegibility;
  }
  .card {
    width: min(100%, 28rem);
    padding: 2.25rem 2rem 1.75rem;
    background: var(--aflyx-card);
    border: 1px solid var(--aflyx-border-weak);
    border-radius: 14px;
    box-shadow: var(--aflyx-shadow);
    text-align: center;
  }
  .brand { display: flex; justify-content: center; margin-bottom: 1.75rem; }
  .brand svg { height: 19px; width: auto; }
  .status { display: flex; justify-content: center; margin-bottom: 1.125rem; }
  .icon { display: none; line-height: 0; }
  .icon svg { display: block; }
  .card[data-status="pending"] .icon-pending,
  .card[data-status="success"] .icon-success,
  .card[data-status="error"] .icon-error,
  .card[data-status="cancelled"] .icon-cancelled { display: block; }
  .icon-success { color: var(--aflyx-success); }
  .icon-error { color: var(--aflyx-error); }
  .icon-pending { color: var(--aflyx-text-weak); }
  .icon-cancelled { color: var(--aflyx-icon-base); }
  .headline { margin: 0; font-size: 1.1875rem; font-weight: 500; line-height: 1.3; letter-spacing: -0.012em; color: var(--aflyx-text-strong); }
  .message { margin: 0.5rem 0 0; font-size: 0.9375rem; color: var(--aflyx-text-base); }
  .detail {
    margin: 1.25rem 0 0;
    padding: 0.75rem 0.875rem;
    text-align: left;
    font-family: var(--aflyx-font-mono);
    font-size: 0.8125rem;
    line-height: 1.55;
    color: var(--aflyx-text-strong);
    background: var(--aflyx-detail-bg);
    border: 1px solid var(--aflyx-detail-border);
    border-radius: 8px;
    white-space: pre-wrap;
    word-break: break-word;
    max-height: 9.5rem;
    overflow: auto;
  }
  .detail[hidden] { display: none; }
  .footnote { margin: 1.5rem 0 0; font-size: 0.8125rem; color: var(--aflyx-text-weak); }
  .spinner { animation: aflyx-spin 0.8s linear infinite; transform-origin: center; }
  @keyframes aflyx-spin { to { transform: rotate(360deg); } }
"##;

static STYLES: Lazy<String> = Lazy::new(|| {
    STYLES_TEMPLATE
        .replace("{LIGHT}", LIGHT_VARS)
        .replace("{DARK}", DARK_VARS)
});

const WORDMARK: &str = r##"<svg class="wordmark" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 234 42" fill="none" aria-label="AflyxCode" role="img">
        <path d="M18 30H6V18H18V30Z" fill="var(--aflyx-icon-weak)" />
        <path d="M18 12H6V30H18V12ZM24 36H0V6H24V36Z" fill="var(--aflyx-icon-base)" />
        <path d="M48 30H36V18H48V30Z" fill="var(--aflyx-icon-weak)" />
        <path d="M36 30H48V12H36V30ZM54 36H36V42H30V6H54V36Z" fill="var(--aflyx-icon-base)" />
        <path d="M84 24V30H66V24H84Z" fill="var(--aflyx-icon-weak)" />
        <path d="M84 24H66V30H84V36H60V6H84V24ZM66 18H78V12H66V18Z" fill="var(--aflyx-icon-base)" />
        <path d="M108 36H96V18H108V36Z" fill="var(--aflyx-icon-weak)" />
        <path d="M108 12H96V36H90V6H108V12ZM114 36H108V12H114V36Z" fill="var(--aflyx-icon-base)" />
        <path d="M144 30H126V18H144V30Z" fill="var(--aflyx-icon-weak)" />
        <path d="M144 12H126V30H144V36H120V6H144V12Z" fill="var(--aflyx-icon-strong)" />
        <path d="M168 30H156V18H168V30Z" fill="var(--aflyx-icon-weak)" />
        <path d="M168 12H156V30H168V12ZM174 36H150V6H174V36Z" fill="var(--aflyx-icon-strong)" />
        <path d="M198 30H186V18H198V30Z" fill="var(--aflyx-icon-weak)" />
        <path d="M198 12H186V30H198V12ZM204 36H180V6H198V0H204V36Z" fill="var(--aflyx-icon-strong)" />
        <path d="M234 24V30H216V24H234Z" fill="var(--aflyx-icon-weak)" />
        <path d="M216 12V18H228V12H216ZM234 24H216V30H234V36H210V6H234V24Z" fill="var(--aflyx-icon-strong)" />
      </svg>"##;

const ICON_CHECK: &str = r##"<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="m8.5 12.5 2.4 2.4 4.6-5.4" /></svg>"##;

const ICON_CROSS: &str = r##"<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="m9 9 6 6m0-6-6 6" /></svg>"##;

const ICON_DASH: &str = r##"<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9" /><path d="M8.5 12h7" /></svg>"##;

const ICON_SPINNER: &str = r##"<svg class="spinner" viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9" opacity="0.2" /><path d="M21 12a9 9 0 0 0-9-9" /></svg>"##;
