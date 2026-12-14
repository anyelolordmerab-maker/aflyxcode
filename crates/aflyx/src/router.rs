use crate::{
    config::Config,
    error::AflyxError,
    models::{ChatRequest, ChatResponse, Usage},
    providers::ProviderClient,
    store::Store,
};
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Clone)]
pub struct ModelRouter {
    providers: Vec<ProviderClient>,
    store: Store,
    daily_budget: f64,
}
impl ModelRouter {
    pub fn new(cfg: &Config, store: Store) -> anyhow::Result<Self> {
        let mut providers = Vec::new();
        for p in cfg.providers.iter().filter(|p| p.enabled) {
            if let Ok(key) = std::env::var(&p.api_key_env) {
                if !key.is_empty() {
                    providers.push(ProviderClient::new(p.clone(), key)?);
                }
            }
        }
        providers.sort_by_key(ProviderClient::priority);
        Ok(Self {
            providers,
            store,
            daily_budget: cfg.budgets.daily_usd,
        })
    }
    /// Etiqueta (proveedor, modelo) que usaría `complete` para esta petición, sin ejecutarla.
    pub fn primary_label(&self, req: &ChatRequest) -> (String, String) {
        for provider in self.providers.iter().rev() {
            if let Some(name) = &req.provider {
                if provider.name() != name {
                    continue;
                }
            }
            let model = req
                .model
                .clone()
                .unwrap_or_else(|| provider.model().to_string());
            return (provider.name().to_string(), model);
        }
        (String::new(), String::new())
    }

    pub fn has_providers(&self) -> bool {
        !self.providers.is_empty()
    }

    /// Streaming con el mismo proveedor y límite de presupuesto que `complete`.
    #[allow(dead_code)] // conservado: el chat usa agent_loop con progreso
    pub async fn stream(
        &self,
        req: ChatRequest,
    ) -> Result<
        (
            String,
            String,
            mpsc::UnboundedReceiver<Result<String, AflyxError>>,
        ),
        AflyxError,
    > {
        let provider = self.providers.first().ok_or_else(|| AflyxError::Provider {
            provider: "router".into(),
            message: "no hay proveedores con credenciales".into(),
            retryable: false,
        })?;
        let max = req.max_output_tokens.unwrap_or(2048).min(32768);
        let rx = provider.stream(&req.messages, max, req.temperature).await?;
        Ok((
            provider.name().to_string(),
            provider.model().to_string(),
            rx,
        ))
    }

    pub async fn complete(&self, req: ChatRequest) -> Result<ChatResponse, AflyxError> {
        let span_started = std::time::Instant::now();
        if self.providers.is_empty() {
            return Err(AflyxError::Provider {
                provider: "router".into(),
                message: "no enabled provider has credentials configured".into(),
                retryable: false,
            });
        }
        let spent = self
            .store
            .daily_cost()
            .map_err(|e| AflyxError::Storage(e.to_string()))?;
        let remaining = (self.daily_budget - spent).max(0.0);
        let per_request = req.max_cost_usd.unwrap_or(remaining).min(remaining);
        let max = req.max_output_tokens.unwrap_or(2048).min(32768);
        let approx_input = (req.messages.iter().map(|m| m.content.len()).sum::<usize>() as u64 / 4)
            .saturating_add(1);
        let mut last = None;
        let mut fallback = 0;
        for provider in &self.providers {
            if let Some(name) = &req.provider {
                if provider.name() != name {
                    continue;
                }
            }
            let selected = match &req.model {
                Some(model) => std::borrow::Cow::Owned(provider.with_model(model)),
                None => std::borrow::Cow::Borrowed(provider),
            };
            let p = selected.as_ref();
            if !p.is_free() && (self.daily_budget <= 0.0 || remaining <= 0.0 || per_request <= 0.0)
            {
                last = Some(AflyxError::BudgetExceeded {
                    requested: 0.0,
                    remaining,
                });
                fallback += 1;
                continue;
            }
            // Reserve a conservative upper bound before sending a billable request.
            let estimate = p.estimate_cost(approx_input.saturating_mul(2), max as u64);
            if estimate > per_request {
                last = Some(AflyxError::BudgetExceeded {
                    requested: estimate,
                    remaining: per_request,
                });
                fallback += 1;
                continue;
            }
            let cap = estimate;
            let reservation = Uuid::new_v4().to_string();
            let allowed = self
                .store
                .reserve_budget(&reservation, cap, self.daily_budget)
                .map_err(|e| AflyxError::Storage(e.to_string()))?;
            if !allowed {
                last = Some(AflyxError::BudgetExceeded {
                    requested: cap,
                    remaining,
                });
                break;
            }
            match p
                .complete_with_tools(&req.messages, max, req.temperature, &req.tools)
                .await
            {
                Ok(reply) => {
                    let estimated = reply.input_tokens == 0 || reply.output_tokens == 0;
                    let input_for_cost = if reply.input_tokens == 0 {
                        approx_input.saturating_mul(2)
                    } else {
                        reply.input_tokens
                    };
                    let output_for_cost = if reply.output_tokens == 0 {
                        max as u64
                    } else {
                        reply.output_tokens
                    };
                    let cost = p.estimate_cost(input_for_cost, output_for_cost);
                    self.store
                        .record_usage(
                            &reservation,
                            p.name(),
                            reply.input_tokens,
                            reply.output_tokens,
                            cost,
                        )
                        .map_err(|e| AflyxError::Storage(e.to_string()))?;
                    if cost > per_request || cost > cap {
                        return Err(AflyxError::BudgetExceeded {
                            requested: cost,
                            remaining: remaining.min(per_request),
                        });
                    }
                    {
                        let mut attrs = std::collections::BTreeMap::new();
                        attrs.insert("provider".to_string(), p.name().to_string());
                        attrs.insert("model".to_string(), p.model().to_string());
                        attrs.insert("fallback".to_string(), fallback.to_string());
                        crate::telemetry::record_span("chat.complete", span_started, &attrs, true);
                    }
                    return Ok(ChatResponse {
                        id: reservation,
                        provider: p.name().to_owned(),
                        model: p.model().to_owned(),
                        content: reply.content,
                        usage: Usage {
                            input_tokens: reply.input_tokens,
                            output_tokens: reply.output_tokens,
                            cost_usd: cost,
                            cost_is_estimate: estimated,
                        },
                        fallback_count: fallback,
                        tool_calls: reply.tool_calls,
                    });
                }
                Err(
                    e @ AflyxError::Provider {
                        retryable: true, ..
                    },
                ) => {
                    self.store.release_budget(&reservation).ok();
                    last = Some(e);
                    fallback += 1;
                }
                Err(e) => {
                    self.store.release_budget(&reservation).ok();
                    last = Some(e);
                    break;
                }
            }
        }
        Err(last.unwrap_or_else(|| AflyxError::Provider {
            provider: "router".into(),
            message: "all providers exhausted".into(),
            retryable: true,
        }))
    }
}
