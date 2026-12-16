//! Cron para automatizaciones, con zona horaria IANA real y offsets UTC.
//!
//! Reutiliza el parser y el calendario de `aflyx_core::automation::time`; este
//! módulo solo conserva la API pública `CronTrigger` del dominio propio.
//!
//! Expresión de 5 campos: minuto hora día mes día_semana. Soporta `*`, listas,
//! rangos y pasos `*/n`. 0 = domingo.

use aflyx_core::automation::time::{Cron, cron_parse_tz};
use anyhow::{Result, anyhow, bail};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CronTrigger {
    pub expression: String,
    #[serde(default = "default_timezone")]
    pub timezone: String,
}

impl Default for CronTrigger {
    fn default() -> Self {
        Self {
            expression: "0 9 * * 1-5".into(),
            timezone: "UTC".into(),
        }
    }
}

fn default_timezone() -> String {
    "UTC".to_string()
}

/// Normaliza zonas que el vendor no reconoce tal cual pero el dominio acepta.
///
/// Vacío, `Z` y cualquier variante de `UTC` se tratan como UTC; `UTC±HH:MM`
/// se traduce al offset que entiende el parser del vendor.
fn normalize_timezone(raw: &str) -> String {
    let raw = raw.trim();
    if raw.is_empty() || raw == "Z" || raw.eq_ignore_ascii_case("utc") {
        return "UTC".to_string();
    }
    if let Some(rest) = raw.strip_prefix("UTC") {
        if rest.is_empty() {
            return "UTC".to_string();
        }
        if rest.starts_with('+') || rest.starts_with('-') {
            return format!("GMT{rest}");
        }
    }
    raw.to_string()
}

fn parse_vendor(expression: &str, timezone: &str) -> Result<Cron> {
    let fields: Vec<&str> = expression.split_whitespace().collect();
    if fields.len() != 5 {
        bail!("cron: se esperan 5 campos (minuto hora día mes día_semana)");
    }
    let zone = normalize_timezone(timezone);
    cron_parse_tz(expression, &zone).map_err(|e| anyhow!("cron inválido: {e}"))
}

impl CronTrigger {
    pub fn parse(expression: &str, timezone: &str) -> Result<Self> {
        let trigger = Self {
            expression: expression.trim().to_string(),
            timezone: timezone.trim().to_string(),
        };
        parse_vendor(&trigger.expression, &trigger.timezone)?;
        Ok(trigger)
    }

    /// Próxima ejecución UTC estrictamente posterior a `after`.
    pub fn next_after(&self, after: DateTime<Utc>) -> Result<DateTime<Utc>> {
        let cron = parse_vendor(&self.expression, &self.timezone)?;
        let next = cron
            .next(after.timestamp_millis())
            .ok_or_else(|| anyhow!("cron: no se encontró próxima ejecución"))?;
        DateTime::<Utc>::from_timestamp_millis(next)
            .ok_or_else(|| anyhow!("cron: fecha resultante fuera de rango"))
    }

    pub fn next_timestamp(&self, now: DateTime<Utc>) -> Result<i64> {
        Ok(self.next_after(now)?.timestamp())
    }

    /// Próxima ejecución en milisegundos Unix, para `next_run_at` y la API nativa.
    pub fn next_timestamp_ms(&self, now: DateTime<Utc>) -> Result<i64> {
        Ok(self.next_after(now)?.timestamp_millis())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    #[test]
    fn valida_expresiones_y_zonas() {
        assert!(CronTrigger::parse("*/15 * * * *", "UTC").is_ok());
        assert!(CronTrigger::parse("0 9 * * 1-5", "America/New_York").is_ok());
        assert!(CronTrigger::parse("0 9 * * *", "UTC+05:30").is_ok());
        assert!(CronTrigger::parse("* * * *", "UTC").is_err());
        assert!(CronTrigger::parse("60 * * * *", "UTC").is_err());
        assert!(CronTrigger::parse("0 9 * * *", "Marte/Olimpo").is_err());
    }

    #[test]
    fn proxima_ejecucion_minutos() {
        let cron = CronTrigger::parse("*/15 * * * *", "UTC").unwrap();
        let after = Utc.with_ymd_and_hms(2026, 12, 11, 10, 1, 0).unwrap();
        assert_eq!(
            cron.next_after(after).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 11, 10, 15, 0).unwrap()
        );
    }

    #[test]
    fn zona_iana_respeta_horario_de_invierno_y_verano() {
        let cron = CronTrigger::parse("0 9 * * *", "America/New_York").unwrap();
        let winter = Utc.with_ymd_and_hms(2026, 12, 11, 12, 0, 0).unwrap();
        assert_eq!(
            cron.next_after(winter).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 11, 14, 0, 0).unwrap()
        );
        let summer = Utc.with_ymd_and_hms(2026, 7, 1, 12, 0, 0).unwrap();
        assert_eq!(
            cron.next_after(summer).unwrap(),
            Utc.with_ymd_and_hms(2026, 7, 1, 13, 0, 0).unwrap()
        );
    }

    #[test]
    fn offset_fijo_utc() {
        let cron = CronTrigger::parse("30 9 * * *", "UTC+02:00").unwrap();
        let after = Utc.with_ymd_and_hms(2026, 12, 11, 8, 0, 0).unwrap();
        assert_eq!(
            cron.next_after(after).unwrap(),
            Utc.with_ymd_and_hms(2026, 12, 12, 7, 30, 0).unwrap()
        );
    }
}
