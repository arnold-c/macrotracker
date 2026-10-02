//! Legacy compatibility confined to database upgrades and original-owner
//! recovery. Normal program queries and personal import do not use this module.

/// Canonicalize old interval metadata only with evidence. Other malformed
/// intervals are left intact so constraints reject them rather than guess.
/// Returns (start, end, superseded); numeric configuration and IDs never change.
pub fn repair_legacy_interval(
    start: Option<&str>,
    end: Option<&str>,
    first: Option<&str>,
    same_day_successor: bool,
) -> (Option<String>, Option<String>, bool) {
    let legacy = start == Some("0001-01-01");
    let previous_day = start
        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .and_then(|d| d.pred_opt())
        .map(|d| d.to_string());
    let superseded = (legacy
        && (end == Some("0000-12-31")
            || end
                .is_some_and(|end| end >= "0001-01-01" && first.is_none_or(|first| end < first))))
        || (!legacy && same_day_successor && end.is_some() && end == previous_day.as_deref());
    if superseded {
        (None, None, true)
    } else {
        (
            if legacy { first } else { start }.map(str::to_owned),
            end.map(str::to_owned),
            false,
        )
    }
}
