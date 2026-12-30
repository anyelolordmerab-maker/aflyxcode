//! Branded HTML pages for the loopback OAuth callback (`packages/core/src/oauth/page.ts`).
//! Self-contained (no external assets); every interpolation is HTML-escaped.

const AUTO_CLOSE_SCRIPT: &str = "setTimeout(function(){try{window.close()}catch(e){}},2500)";

/// Options for [`success`] and [`error`].
#[derive(Debug, Clone, Default)]
pub struct CallbackPageOptions {
    /// Friendly integration name shown in the message.
    pub provider: Option<String>,
    /// Attempt to close the window shortly after success. Defaults to true.
    pub auto_close: Option<bool>,
}

impl CallbackPageOptions {
    pub fn provider(name: impl Into<String>) -> Self {
        Self {
            provider: Some(name.into()),
            auto_close: None,
        }
    }
}

pub fn success(options: &CallbackPageOptions) -> String {
    let message = match &options.provider {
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
            Some(AUTO_CLOSE_SCRIPT)
        },
    )
}

pub fn error(detail: &str, options: &CallbackPageOptions) -> String {
    let message = match &options.provider {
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
      </div>
      <h1 class="headline" id="aflyx-headline">{headline}</h1>
      <p class="message" id="aflyx-message">{message}</p>
      <pre class="detail" id="aflyx-detail"{hidden}>{detail_text}</pre>
      <p class="footnote" id="aflyx-footnote">{footnote}</p>
    </main>"#,
        headline = escape_html(headline),
        hidden = if detail.is_some() { "" } else { " hidden" },
        detail_text = detail.map(escape_html).unwrap_or_default(),
        footnote = escape_html(footnote),
    )
}

fn render_document(title: &str, body: &str, script: Option<&str>) -> String {
    let script = script
        .map(|s| format!("\n    <script>{s}</script>"))
        .unwrap_or_default();
    format!(
        "<!doctype html>\n<html lang=\"en\">\n  <head>\n    <meta charset=\"utf-8\" />\n    <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\" />\n    <meta name=\"robots\" content=\"noindex\" />\n    <title>{title} · AflyxCode</title>\n    <style>{styles}</style>\n  </head>\n  <body>\n    {body}{script}\n  </body>\n</html>",
        title = escape_html(title),
        styles = styles(),
    )
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

const LIGHT_VARS: &str = r#"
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
    --aflyx-shadow: 0 16px 48px -6px rgba(0,0,0,.10), 0 6px 12px -2px rgba(0,0,0,.05), 0 1px 2px rgba(0,0,0,.06);"#;

const DARK_VARS: &str = r#"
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
    --aflyx-shadow: 0 16px 48px -6px rgba(0,0,0,.55), 0 6px 12px -2px rgba(0,0,0,.35), 0 1px 2px rgba(0,0,0,.4);"#;

fn styles() -> String {
    format!(
        r#"
  :root {{ color-scheme: light dark;{LIGHT_VARS}
    --aflyx-font-sans: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    --aflyx-font-mono: ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, "Liberation Mono", "Courier New", monospace;
  }}
  @media (prefers-color-scheme: dark) {{ :root:not([data-theme="light"]) {{{DARK_VARS} }} }}
  :root[data-theme="dark"] {{{DARK_VARS} }}
  :root[data-theme="light"] {{{LIGHT_VARS} }}

  * {{ box-sizing: border-box; }}
  html, body {{ margin: 0; height: 100%; }}
  body {{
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
  }}
  .card {{
    width: min(100%, 28rem);
    padding: 2.25rem 2rem 1.75rem;
    background: var(--aflyx-card);
    border: 1px solid var(--aflyx-border-weak);
    border-radius: 14px;
    box-shadow: var(--aflyx-shadow);
    text-align: center;
  }}
  .brand {{ display: flex; justify-content: center; margin-bottom: 1.75rem; }}
  .brand svg {{ height: 19px; width: auto; }}
  .status {{ display: flex; justify-content: center; margin-bottom: 1.125rem; }}
  .icon {{ display: none; line-height: 0; }}
  .icon svg {{ display: block; }}
  .card[data-status="pending"] .icon-pending,
  .card[data-status="success"] .icon-success,
  .card[data-status="error"] .icon-error {{ display: block; }}
  .icon-success {{ color: var(--aflyx-success); }}
  .icon-error {{ color: var(--aflyx-error); }}
  .icon-pending {{ color: var(--aflyx-text-weak); }}
  .headline {{ margin: 0; font-size: 1.1875rem; font-weight: 500; line-height: 1.3; letter-spacing: -0.012em; color: var(--aflyx-text-strong); }}
  .message {{ margin: 0.5rem 0 0; font-size: 0.9375rem; color: var(--aflyx-text-base); }}
  .detail {{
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
  }}
  .detail[hidden] {{ display: none; }}
  .footnote {{ margin: 1.5rem 0 0; font-size: 0.8125rem; color: var(--aflyx-text-weak); }}
  .spinner {{ animation: aflyx-spin 0.8s linear infinite; transform-origin: center; }}
  @keyframes aflyx-spin {{ to {{ transform: rotate(360deg); }} }}
"#
    )
}

const WORDMARK: &str = r#"<svg class="wordmark" xmlns="http://www.w3.org/2000/svg" viewBox="0 0 234 42" fill="none" aria-label="AflyxCode" role="img">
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
      </svg>"#;

const ICON_CHECK: &str = r#"<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="m8.5 12.5 2.4 2.4 4.6-5.4" /></svg>"#;

const ICON_CROSS: &str = r#"<svg viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="9" /><path d="m9 9 6 6m0-6-6 6" /></svg>"#;

const ICON_SPINNER: &str = r#"<svg class="spinner" viewBox="0 0 24 24" width="30" height="30" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9" opacity="0.2" /><path d="M21 12a9 9 0 0 0-9-9" /></svg>"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_page() {
        let html = success(&CallbackPageOptions::provider("My <Server>"));
        assert!(html.starts_with("<!doctype html>\n<html lang=\"en\">"));
        assert!(html.contains("<title>Authorization successful · AflyxCode</title>"));
        assert!(html.contains("AflyxCode is now connected to My &lt;Server&gt;."));
        assert!(html.contains("You can close this window."));
        assert!(html.contains("<pre class=\"detail\" id=\"aflyx-detail\" hidden></pre>"));
        assert!(html.ends_with("<script>setTimeout(function(){try{window.close()}catch(e){}},2500)</script>\n  </body>\n</html>"));
    }

    #[test]
    fn error_page() {
        let html = error(
            "OAuth state mismatch",
            &CallbackPageOptions::provider("srv"),
        );
        assert!(html.contains("<title>Authorization failed · AflyxCode</title>"));
        assert!(html.contains("AflyxCode couldn&#39;t finish connecting to srv.") == false);
        assert!(html.contains("AflyxCode couldn't finish connecting to srv."));
        assert!(
            html.contains("<pre class=\"detail\" id=\"aflyx-detail\">OAuth state mismatch</pre>")
        );
        assert!(html.contains("Close this window and try again from AflyxCode."));
        assert!(!html.contains("<script>"));
        assert!(
            html.contains("<style>\n  :root { color-scheme: light dark;\n    --aflyx-bg: #f8f8f8;")
        );
    }
}
