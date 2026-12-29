#![allow(dead_code)] // Módulo usado por el bin CLI; el daemon solo lo enlaza.
//! Catálogo local de proveedores/modelos. Los nombres son los del proveedor.

use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ModelEntry {
    pub id: String,
    pub name: String,
    pub context_window: u64,
    pub max_output: u64,
    pub free_tier: bool,
    /// Los modelos gratuitos de ese proveedor requieren su cliente oficial; otros clientes deben usar pago/Go.
    pub requires_native_client: bool,
    pub price: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProviderEntry {
    pub id: String,
    pub name: String,
    pub endpoints: Vec<String>,
    pub models: Vec<ModelEntry>,
    pub region_supported: Option<bool>,
    pub region_note: String,
    pub upgrade_plan: String,
    pub upgrade_url: String,
}

fn zen_models() -> Vec<ModelEntry> {
    let data: Vec<(&str, u64, u64, bool)> = vec![
        ("hy4-flash-free", 1_048_576, 65_536, true),
        ("deepseek-v4.1-flash-free", 200_000, 32_000, true),
        ("glm-5.3-flash-free", 200_000, 32_000, true),
        ("nemotron-3.5-super-vl-free", 1_048_576, 131_000, true),
        ("kimi-k3", 1_048_576, 1_048_576, false),
        ("minimax-m3", 512_000, 128_000, false),
    ];
    data.into_iter()
        .map(|(id, context_window, max_output, free_tier)| ModelEntry {
            id: id.to_string(),
            name: id.to_string(),
            context_window,
            max_output,
            free_tier,
            requires_native_client: free_tier,
            price: if free_tier {
                "gratis en el cliente OpenCode; otros clientes: pago/Go".into()
            } else {
                "según catálogo del proveedor".into()
            },
            source: "opencode.ai/inference/v1/models (documentación pública)".into(),
        })
        .collect()
}

pub fn all() -> Vec<ProviderEntry> {
    vec![
        ProviderEntry {
            id: "opencode".into(),
            name: "OpenCode Zen/Console".into(),
            endpoints: vec![
                "https://opencode.ai/inference/openai/v1/chat/completions".into(),
                "https://opencode.ai/inference/anthropic/v1/messages".into(),
                "https://opencode.ai/inference/google/v1beta/models".into(),
                "https://opencode.ai/inference/systemone/v1/systemone".into(),
                "https://opencode.ai/inference/v1/models".into(),
            ],
            models: zen_models(),
            region_supported: None,
            region_note:
                "Depende del proveedor subyacente; verifica tu región antes de usar la API.".into(),
            upgrade_plan: "Go".into(),
            upgrade_url: "https://opencode.ai/upgrade".into(),
        },
        ProviderEntry {
            id: "anthropic".into(),
            name: "Anthropic".into(),
            endpoints: vec!["https://api.anthropic.com/v1/messages".into()],
            models: vec![],
            region_supported: Some(false),
            region_note: "Cuba no figura en Supported Regions (política vigente 12 nov 2026)."
                .into(),
            upgrade_plan: "Claude Pro/Max".into(),
            upgrade_url: "https://claude.com/upgrade".into(),
        },
        ProviderEntry {
            id: "openai".into(),
            name: "OpenAI".into(),
            endpoints: vec!["https://api.openai.com/v1/chat/completions".into()],
            models: vec![],
            region_supported: Some(false),
            region_note: "Cuba no figura en la lista de países soportados; confirmar manualmente."
                .into(),
            upgrade_plan: "ChatGPT Plus/Pro".into(),
            upgrade_url: "https://chatgpt.com/upgrade".into(),
        },
        ProviderEntry {
            id: "openrouter".into(),
            name: "OpenRouter".into(),
            endpoints: vec!["https://openrouter.ai/api/v1/chat/completions".into()],
            models: vec![],
            region_supported: None,
            region_note: "El proveedor subyacente puede restringir regiones; revisa su ficha."
                .into(),
            upgrade_plan: "Créditos".into(),
            upgrade_url: "https://openrouter.ai/credits".into(),
        },
        ProviderEntry {
            id: "google".into(),
            name: "Google Gemini".into(),
            endpoints: vec!["https://generativelanguage.googleapis.com/v1beta".into()],
            models: vec![],
            region_supported: None,
            region_note: "Verifica la disponibilidad regional del proveedor.".into(),
            upgrade_plan: "Google AI Studio".into(),
            upgrade_url: "https://aistudio.google.com".into(),
        },
        ProviderEntry {
            id: "xai".into(),
            name: "xAI Grok".into(),
            endpoints: vec!["https://api.x.ai/v1".into()],
            models: vec![],
            region_supported: None,
            region_note: "Verifica la disponibilidad regional del proveedor.".into(),
            upgrade_plan: "BYOK".into(),
            upgrade_url: "https://console.x.ai".into(),
        },
        ProviderEntry {
            id: "deepseek".into(),
            name: "DeepSeek".into(),
            endpoints: vec!["https://api.deepseek.com".into()],
            models: vec![],
            region_supported: None,
            region_note: "Verifica la disponibilidad regional del proveedor.".into(),
            upgrade_plan: "BYOK".into(),
            upgrade_url: "https://platform.deepseek.com".into(),
        },
        ProviderEntry {
            id: "qwen".into(),
            name: "Qwen (DashScope)".into(),
            endpoints: vec!["https://dashscope.aliyuncs.com/compatible-mode/v1".into()],
            models: vec![],
            region_supported: None,
            region_note: "Verifica la disponibilidad regional del proveedor.".into(),
            upgrade_plan: "BYOK".into(),
            upgrade_url: "https://bailian.console.aliyun.com".into(),
        },
        ProviderEntry {
            id: "mistral".into(),
            name: "Mistral".into(),
            endpoints: vec!["https://api.mistral.ai/v1".into()],
            models: vec![],
            region_supported: None,
            region_note: "Verifica la disponibilidad regional del proveedor.".into(),
            upgrade_plan: "BYOK".into(),
            upgrade_url: "https://console.mistral.ai".into(),
        },
        ProviderEntry {
            id: "groq".into(),
            name: "Groq".into(),
            endpoints: vec!["https://api.groq.com/openai/v1".into()],
            models: vec![],
            region_supported: None,
            region_note: "Verifica la disponibilidad regional del proveedor.".into(),
            upgrade_plan: "BYOK".into(),
            upgrade_url: "https://console.groq.com".into(),
        },
        ProviderEntry {
            id: "ollama".into(),
            name: "Ollama (local)".into(),
            endpoints: vec!["http://127.0.0.1:11434/v1/chat/completions".into()],
            models: vec![],
            region_supported: Some(true),
            region_note: "Modelos locales: sin región de proveedor.".into(),
            upgrade_plan: "Sin plan".into(),
            upgrade_url: "https://ollama.com".into(),
        },
    ]
}

pub fn lookup(id: &str) -> Result<ProviderEntry> {
    all()
        .into_iter()
        .find(|p| p.id.eq_ignore_ascii_case(id))
        .ok_or_else(|| anyhow::anyhow!("proveedor '{id}' no está en el catálogo local"))
}

pub fn render_providers(json: bool) -> Result<()> {
    let providers = all();
    if json {
        println!("{}", serde_json::to_string_pretty(&providers)?);
        return Ok(());
    }
    for p in providers {
        let region = match p.region_supported {
            Some(true) => "sí",
            Some(false) => "NO",
            None => "según proveedor",
        };
        println!("{} ({}) | región: {}", p.id, p.name, region);
        println!("  upgrade: {} -> {}", p.upgrade_plan, p.upgrade_url);
    }
    Ok(())
}

/// Refresca la caché local de modelos: la vuelve a escribir desde el
/// catálogo vigente con marca de tiempo. Devuelve la ruta escrita.
pub fn refresh_cache_at(dir: &std::path::Path) -> Result<std::path::PathBuf> {
    std::fs::create_dir_all(dir)?;
    let providers = all();
    let payload = serde_json::json!({
        "refreshed_at": std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        "providers": providers.iter().map(|entry| entry.id.clone()).collect::<Vec<_>>(),
        "models": providers.iter().map(|entry| entry.models.len()).sum::<usize>(),
    });
    let path = dir.join("models-cache.json");
    std::fs::write(&path, serde_json::to_string_pretty(&payload)?)?;
    Ok(path)
}

pub fn render_models(provider: Option<&str>, json: bool) -> Result<()> {
    render_models_options(provider, json, false, false)
}

pub fn render_models_options(
    provider: Option<&str>,
    json: bool,
    verbose: bool,
    refresh: bool,
) -> Result<()> {
    if refresh {
        let path = refresh_cache_at(&crate::settings::config_dir()?)?;
        if !json {
            println!("catálogo de modelos actualizado: {}", path.display());
        }
    }
    let list = match provider {
        Some(id) => vec![lookup(id)?],
        None => all(),
    };
    if json {
        let mut models = Vec::new();
        for entry in &list {
            for model in &entry.models {
                let mut value = serde_json::json!({"id": model.id, "free_tier": model.free_tier});
                if verbose {
                    value["context_window"] = serde_json::json!(model.context_window);
                    value["max_output"] = serde_json::json!(model.max_output);
                    value["price"] = serde_json::json!(model.price);
                    value["provider"] = serde_json::json!(entry.id);
                    value["endpoints"] = serde_json::json!(entry.endpoints);
                }
                models.push(value);
            }
        }
        println!("{}", serde_json::to_string_pretty(&models)?);
        return Ok(());
    }
    for entry in &list {
        if entry.models.is_empty() {
            println!(
                "{}: catálogo remoto (usa `settings models --json` tras configurar la clave)",
                entry.id
            );
            continue;
        }
        for model in &entry.models {
            println!(
                "{}/{} | contexto {} | salida {} | {}",
                entry.id, model.id, model.context_window, model.max_output, model.price
            );
            if model.requires_native_client {
                println!(
                    "  nota: modelo gratuito; requiere un cliente con soporte nativo (otros clientes: pago/Go)."
                );
            }
            if verbose {
                println!("  endpoints: {}", entry.endpoints.join(", "));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanLimit {
    pub provider: String,
    pub plan: String,
    pub upgrade_url: String,
    pub message: String,
}

/// Detecta errores de cuota/plan y devuelve la ruta de upgrade del proveedor.
pub fn plan_limit(status: u16, body: &str) -> Option<PlanLimit> {
    let lowered = body.to_ascii_lowercase();
    let limit = status == 429
        || lowered.contains("freeusagelimiterror")
        || lowered.contains("request limit reached")
        || lowered.contains("credit balance is low")
        || lowered.contains("insufficient balance");
    if !limit {
        return None;
    }
    let zen = lookup("opencode").ok()?;
    Some(PlanLimit {
        provider: "opencode".into(),
        plan: zen.upgrade_plan,
        upgrade_url: zen.upgrade_url,
        message: "Límite del plan gratuito alcanzado; contrata el plan superior del proveedor."
            .into(),
    })
}

pub fn render_quota(provider: &str, json: bool) -> Result<()> {
    let p = lookup(provider)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&p)?);
        return Ok(());
    }
    println!("Proveedor: {} ({})", p.name, p.id);
    println!("Plan superior: {}", p.upgrade_plan);
    println!("Upgrade (gestionado por el proveedor): {}", p.upgrade_url);
    if let Some(supported) = p.region_supported {
        if !supported {
            println!("AVISO: {}", p.region_note);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zen_uses_native_provider_names() {
        let zen = lookup("opencode").expect("catálogo Zen");
        assert!(zen.models.iter().any(|m| m.id == "hy4-flash-free"));
        assert!(
            zen.endpoints
                .iter()
                .any(|e| e.contains("/inference/openai/v1/chat/completions"))
        );
        assert_eq!(zen.upgrade_plan, "Go");
    }

    #[test]
    fn free_models_warn_about_native_client() {
        let zen = lookup("OPENCODE").expect("case-insensitive");
        let free = zen
            .models
            .iter()
            .find(|m| m.id == "hy4-flash-free")
            .expect("modelo free");
        assert!(free.requires_native_client && free.free_tier);
    }

    #[test]
    fn detects_plan_limit() {
        let limit = plan_limit(429, "FreeUsageLimitError").expect("detecta límite");
        assert_eq!(limit.plan, "Go");
        assert!(limit.upgrade_url.contains("opencode.ai"));
        assert!(plan_limit(200, "ok").is_none());
    }

    #[test]
    fn cuba_is_not_supported_by_anthropic() {
        let p = lookup("anthropic").expect("Anthropic");
        assert_eq!(p.region_supported, Some(false));
    }
    #[test]
    fn refresh_cache_escribe_el_catalogo() {
        let dir = tempfile::tempdir().unwrap();
        let path = refresh_cache_at(dir.path()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert!(value["refreshed_at"].as_u64().unwrap_or(0) > 0);
        assert!(value["models"].as_u64().unwrap_or(0) > 0);
        assert!(!value["providers"].as_array().unwrap().is_empty());
    }
}
