use thiserror::Error;

#[derive(Debug, Error)]
pub enum AflyxError {
    #[error("provider {provider} failed: {message}")]
    Provider {
        provider: String,
        message: String,
        retryable: bool,
    },
    #[error(
        "daily spending budget exceeded: requested ${requested:.6}, remaining ${remaining:.6}"
    )]
    BudgetExceeded { requested: f64, remaining: f64 },
    #[error("storage error: {0}")]
    Storage(String),
}

impl From<rusqlite::Error> for AflyxError {
    fn from(value: rusqlite::Error) -> Self {
        Self::Storage(value.to_string())
    }
}
