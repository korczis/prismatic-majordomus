//! This checkout's runtime notices, folded into signals (I4892).
//!
//! The shared server records a notice only when the standing of its runtime or of its
//! checkout changed ([`crate::release::standing::transitions`]), so every notice is news and
//! nothing is folded away. Like the executor's trail, the file has no sequence of its own: a
//! position is how many of its lines were read, and a file shorter than the position
//! (rewritten) reads as having nothing new.

use crate::peers::parse_rfc3339;
use crate::release::standing::{Notice, CHECKOUT_LAGGING, RUNTIME_OUTDATED};

use super::{MonitorSeverity, MonitorSignal, MonitorSource, SourceRead};

/// Fold `notices` (the whole file, oldest first) after `after` lines into signals; without a
/// position, only notices at or after `since` (Unix seconds) are shown.
pub(crate) fn fold(notices: &[Notice], after: Option<usize>, since: u64) -> SourceRead<usize> {
    let mut read = SourceRead::default();
    let start = after.unwrap_or(0).min(notices.len());
    for (offset, notice) in notices.iter().enumerate().skip(start) {
        let position = offset + 1;
        read.high = Some(position);
        let at = parse_rfc3339(&notice.at).unwrap_or(0);
        if after.is_none() && at < since {
            continue;
        }
        read.signals.push((position, signal(notice, at)));
    }
    if after.is_some() && read.high.is_none() {
        read.high = after.map(|a| a.min(notices.len()));
    }
    read
}

/// The signal a notice is: what fell behind asks for attention, what came current is news.
fn signal(notice: &Notice, at: u64) -> MonitorSignal {
    let severity = if notice.kind == RUNTIME_OUTDATED || notice.kind == CHECKOUT_LAGGING {
        MonitorSeverity::Attention
    } else {
        MonitorSeverity::Info
    };
    let mut s = MonitorSignal::new(
        at,
        MonitorSource::Runtime,
        &notice.kind,
        severity,
        &notice.summary,
    );
    s.link = Some("/api/v1/server".into());
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(at: &str, kind: &str) -> Notice {
        Notice {
            schema: crate::release::standing::NOTICE_SCHEMA.into(),
            at: at.into(),
            kind: kind.into(),
            summary: format!("{kind} summary"),
        }
    }

    #[test]
    fn each_notice_is_one_signal_and_a_page_resumes_after_its_lines() {
        let all = vec![
            notice("2026-11-30T10:00:00Z", "runtime.outdated"),
            notice("2026-11-30T10:05:00Z", "checkout.lagging"),
            notice("2026-11-30T11:00:00Z", "runtime.current"),
        ];
        let first = fold(&all, None, 0);
        let kinds: Vec<(&str, MonitorSeverity)> = first
            .signals
            .iter()
            .map(|(_, s)| (s.kind.as_str(), s.severity))
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("runtime.outdated", MonitorSeverity::Attention),
                ("checkout.lagging", MonitorSeverity::Attention),
                ("runtime.current", MonitorSeverity::Info),
            ]
        );
        assert_eq!(first.high, Some(3));
        assert_eq!(first.suppressed, 0);
        // after every line, nothing new, and the position holds
        let again = fold(&all, Some(3), 0);
        assert!(again.signals.is_empty());
        assert_eq!(again.high, Some(3));
        // a file rewritten shorter than the position has nothing new either
        assert_eq!(fold(&all[..1], Some(3), 0).high, Some(1));
        // without a position, what is older than the window only moves the position
        let since = parse_rfc3339("2026-11-30T10:30:00Z").unwrap();
        let windowed = fold(&all, None, since);
        assert_eq!(windowed.signals.len(), 1);
        assert_eq!(windowed.high, Some(3));
    }
}
