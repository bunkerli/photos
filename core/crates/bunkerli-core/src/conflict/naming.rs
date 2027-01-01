//! How a conflicted copy is named: `name (conflicted copy <device> <stamp>).ext`, with `-2`,
//! `-3`… after the stamp when that name is taken.

/// `YYYY-MM-DDTHH-MM-SS-mmmZ` for Unix milliseconds, the form a rebase stamps its copies in.
pub fn format_stamp(ms: i64) -> String {
    format!("{}-{:03}Z", date_time(ms.div_euclid(1000)), ms.rem_euclid(1000))
}

/// `DateTime.toUtc().toIso8601String()` with `:` and `.` replaced by `-`, the form a fork merge
/// stamps its copies in: milliseconds, and microseconds too when there are any.
pub fn format_stamp_micros(micros: i64) -> String {
    let fraction = micros.rem_euclid(1_000_000);
    let (ms, us) = (fraction / 1000, fraction % 1000);
    let fraction = if us == 0 { format!("{ms:03}") } else { format!("{ms:03}{us:03}") };
    format!("{}-{fraction}Z", date_time(micros.div_euclid(1_000_000)))
}

fn date_time(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}-{:02}-{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn conflicted_name(name: &str, is_dir: bool, device: &str, stamp: &str, attempt: usize) -> String {
    let marker = format!("conflicted copy {device} {stamp}{}", if attempt > 1 { format!("-{attempt}") } else { String::new() });
    if is_dir { format!("{name} ({marker})") } else { insert_before_extension(name, &marker) }
}

pub fn insert_before_extension(name: &str, marker: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} ({marker}){}", &name[..dot], &name[dot..]),
        _ => format!("{name} ({marker})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_keep_the_precision_each_conflict_path_used() {
        assert_eq!(format_stamp(1_792_238_096_789), "2026-10-17T11-54-56-789Z");
        assert_eq!(format_stamp_micros(1_792_238_096_789_123), "2026-10-17T11-54-56-789123Z");
        assert_eq!(format_stamp_micros(1_792_238_096_789_000), "2026-10-17T11-54-56-789Z");
        assert_eq!(format_stamp(-1), "1969-12-31T23-59-59-999Z");
    }

    #[test]
    fn names_put_the_marker_before_the_extension_and_after_a_folder() {
        assert_eq!(conflicted_name("notes.txt", false, "d", "s", 1), "notes (conflicted copy d s).txt");
        assert_eq!(conflicted_name("notes.txt", false, "d", "s", 2), "notes (conflicted copy d s-2).txt");
        assert_eq!(conflicted_name("a.b", true, "d", "s", 1), "a.b (conflicted copy d s)");
        assert_eq!(insert_before_extension(".env", "m"), ".env (m)");
    }
}
