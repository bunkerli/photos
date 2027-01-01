use std::path::PathBuf;

use chrono::{DateTime, Datelike, FixedOffset, TimeZone, Timelike, Utc};

/// The server's clock. `Testing__ClockFile`, honoured only in Development, names a file holding
/// the current time in Unix milliseconds, so the black-box tests can move time forward.
#[derive(Clone, Debug, Default)]
pub struct Clock {
    file: Option<PathBuf>,
}

impl Clock {
    pub fn new(file: Option<PathBuf>) -> Self {
        Self { file }
    }

    pub fn now(&self) -> DateTime<Utc> {
        if let Some(file) = &self.file
            && let Ok(text) = std::fs::read_to_string(file)
            && let Ok(ms) = text.trim().parse::<i64>()
            && let Some(at) = Utc.timestamp_millis_opt(ms).single()
        {
            return at;
        }
        Utc::now()
    }

    pub fn now_ms(&self) -> i64 {
        self.now().timestamp_millis()
    }

    pub fn now_secs(&self) -> i64 {
        self.now().timestamp()
    }

    /// .NET ticks (100 ns since 0001-01-01), which `sessions.created_at` holds.
    pub fn now_ticks(&self) -> i64 {
        let now = self.now();
        now.timestamp() * 10_000_000 + i64::from(now.timestamp_subsec_nanos() / 100) + 621_355_968_000_000_000
    }
}

/// A time as System.Text.Json writes a `DateTimeOffset`: seconds, then up to seven fraction
/// digits with trailing zeros dropped, then the offset (`2026-10-25T10:00:00.12+00:00`).
pub fn format_offset(at: DateTime<FixedOffset>) -> String {
    let ticks = at.nanosecond() / 100;
    let mut out = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
        at.year(),
        at.month(),
        at.day(),
        at.hour(),
        at.minute(),
        at.second()
    );
    if ticks > 0 {
        let fraction = format!("{ticks:07}");
        out.push('.');
        out.push_str(fraction.trim_end_matches('0'));
    }
    let offset = at.offset().local_minus_utc();
    let sign = if offset < 0 { '-' } else { '+' };
    let offset = offset.abs();
    out.push_str(&format!("{sign}{:02}:{:02}", offset / 3600, offset % 3600 / 60));
    out
}

pub fn format_utc(at: DateTime<Utc>) -> String {
    format_offset(at.fixed_offset())
}

pub fn format_unix_ms(ms: i64) -> String {
    format_utc(Utc.timestamp_millis_opt(ms).single().unwrap_or_default())
}

/// A stored `ts`, written back the way the .NET server would after reading it.
pub fn normalize(ts: &str) -> String {
    DateTime::parse_from_rfc3339(ts).map(format_offset).unwrap_or_else(|_| ts.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_like_system_text_json() {
        let at = Utc.with_ymd_and_hms(2026, 10, 1, 0, 0, 0).unwrap();
        assert_eq!(format_utc(at), "2026-10-01T00:00:00+00:00");
        assert_eq!(format_unix_ms(1_760_000_000_120), "2025-10-09T08:53:20.12+00:00");
        assert_eq!(normalize("2026-10-25T10:00:00.1234567+00:00"), "2026-10-25T10:00:00.1234567+00:00");
        assert_eq!(normalize("2026-10-25T10:00:00.1230000+00:00"), "2026-10-25T10:00:00.123+00:00");
    }
}
