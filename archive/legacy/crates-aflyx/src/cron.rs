#![allow(dead_code)] // Motor cron compartido por CLI/TUI/daemon; cada bin usa un subconjunto.
//! Cron para automatizaciones, con zona horaria IANA real (`chrono-tz`) y offsets UTC.
//!
//! Expresión de 5 campos: minuto hora día mes día_semana. Soporta `*`, listas,
//! rangos y pasos `*/n`. 0 = domingo.

use anyhow::{anyhow, bail, Result};
use chrono::{DateTime, Datelike, Duration, FixedOffset, Offset, TimeZone, Timelike, Utc};
use chrono_tz::Tz;
use serde::{Deserialize, Serialize};
use std::str::FromStr;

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

#[derive(Debug, Clone, Copy)]
enum Zone {
    Iana(Tz),
    Fixed(FixedOffset),
}

impl CronTrigger {
    fn zone(&self) -> Result<Zone> {
        let raw = self.timezone.trim();
        if raw.is_empty() || raw.eq_ignore_ascii_case("utc") || raw == "Z" {
            return Ok(Zone::Iana(Tz::UTC));
        }
        if let Some(rest) = raw.strip_prefix("UTC") {
            if rest.is_empty() {
                return Ok(Zone::Iana(Tz::UTC));
            }
            let (sign, value) = match rest.as_bytes()[0] {
                b'+' => (1i32, &rest[1..]),
                b'-' => (-1i32, &rest[1..]),
                _ => bail!("timezone debe ser IANA, UTC o UTC±HH:MM"),
            };
            let (hours, minutes) = value
                .split_once(':')
                .ok_or_else(|| anyhow!("timezone UTC±HH:MM inválido"))?;
            let hours = hours.parse::<i32>().map_err(|_| anyhow!("hora inválida"))?;
            let minutes = minutes
                .parse::<i32>()
                .map_err(|_| anyhow!("minutos inválidos"))?;
            if hours > 23 || minutes > 59 {
                bail!("offset fuera de rango");
            }
            return Ok(Zone::Fixed(
                FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
                    .ok_or_else(|| anyhow!("offset inválido"))?,
            ));
        }
        Tz::from_str(raw)
            .map(Zone::Iana)
            .map_err(|_| anyhow!("zona IANA desconocida: {raw}"))
    }

    fn offset_at(&self, at: DateTime<Utc>) -> Result<FixedOffset> {
        Ok(match self.zone()? {
            Zone::Iana(tz) => tz.offset_from_utc_datetime(&at.naive_utc()).fix(),
            Zone::Fixed(offset) => offset,
        })
    }

    pub fn parse(expression: &str, timezone: &str) -> Result<Self> {
        let fields: Vec<&str> = expression.split_whitespace().collect();
        if fields.len() != 5 {
            bail!("cron: se esperan 5 campos (minuto hora día mes día_semana)");
        }
        parse_field(fields[0], 0, 59)?;
        parse_field(fields[1], 0, 23)?;
        parse_field(fields[2], 1, 31)?;
        parse_field(fields[3], 1, 12)?;
        parse_field(fields[4], 0, 7)?;
        let trigger = Self {
            expression: expression.trim().to_string(),
            timezone: timezone.trim().to_string(),
        };
        trigger.zone()?;
        Ok(trigger)
    }

    fn matches(&self, at: DateTime<Utc>) -> Result<bool> {
        let local = at.with_timezone(&self.offset_at(at)?);
        let fields: Vec<&str> = self.expression.split_whitespace().collect();
        let minute = parse_field(fields[0], 0, 59)?;
        let hour = parse_field(fields[1], 0, 23)?;
        let day = parse_field(fields[2], 1, 31)?;
        let month = parse_field(fields[3], 1, 12)?;
        let weekday = parse_field(fields[4], 0, 7)?;
        Ok(minute.contains(&local.minute())
            && hour.contains(&local.hour())
            && day.contains(&local.day())
            && month.contains(&local.month())
            && weekday.contains(&local.weekday().num_days_from_sunday()))
    }

    /// Próxima ejecución UTC estrictamente posterior a `after`.
    pub fn next_after(&self, after: DateTime<Utc>) -> Result<DateTime<Utc>> {
        let mut candidate = (after + Duration::minutes(1))
            .with_second(0)
            .and_then(|value| value.with_nanosecond(0))
            .ok_or_else(|| anyhow!("no se pudo normalizar fecha"))?;
        for _ in 0..(366 * 24 * 60) {
            if self.matches(candidate)? {
                return Ok(candidate);
            }
            candidate += Duration::minutes(1);
        }
        bail!("cron: no se encontró próxima ejecución en un año")
    }

    pub fn next_timestamp(&self, now: DateTime<Utc>) -> Result<i64> {
        Ok(self.next_after(now)?.timestamp())
    }
}

fn parse_field(raw: &str, min: u32, max: u32) -> Result<Vec<u32>> {
    let mut values = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            bail!("cron: campo vacío");
        }
        let (range, step) = match part.split_once('/') {
            Some((range, step)) => {
                let step = step
                    .parse::<u32>()
                    .map_err(|_| anyhow!("cron: paso inválido {step}"))?;
                if step == 0 {
                    bail!("cron: paso debe ser >= 1");
                }
                (range, step)
            }
            None => (part, 1),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (
                a.parse::<u32>()
                    .map_err(|_| anyhow!("cron: inicio inválido {a}"))?,
                b.parse::<u32>()
                    .map_err(|_| anyhow!("cron: fin inválido {b}"))?,
            )
        } else {
            let value = range.parse::<u32>().map_err(|_| {
                anyhow!("cron: valor inválido {range}; usa números, *, rangos o pasos")
            })?;
            (value, value)
        };
        if start < min || end > max || start > end {
            bail!("cron: rango {start}-{end} fuera de {min}-{max}");
        }
        for value in (start..=end).step_by(step as usize) {
            if !values.contains(&value) {
                values.push(value);
            }
        }
    }
    if values.is_empty() {
        bail!("cron: campo sin valores");
    }
    values.sort_unstable();
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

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
