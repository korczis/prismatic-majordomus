//! Notices: what a session did, said once to every linked machine (I2874).
//!
//! A removal on one machine used to be visible elsewhere only as something no longer there. A
//! notice is the sentence that goes with it: a session states what it did and the subject it
//! did it to — a worktree cleanup run, a disk prune run with its bytes — as a
//! [`EventBody::NoticePublished`] event, signed and replicated like every other.
//!
//! **Not part of the folded state.** A notice decides nothing, so it is read into a view of
//! its own and the state two runtimes compare carries only that it exists, counted with the
//! events a runtime does not interpret. A runtime older than the kind counts it the same way,
//! and a mesh of mixed versions keeps one digest.
//!
//! **Permanent for its stream's life.** Compaction drops whole dead streams and nothing else,
//! so a notice counts against its node's event quota until its runtime is gone. That is why a
//! session publishes at most one every [`NOTICE_INTERVAL_SECONDS`], and a caller publishes one
//! per run rather than one per item.
//!
//! ```
//! use std::sync::Arc;
//! use majordomus_cli::mesh::identity::NodeIdentity;
//! use majordomus_cli::mesh::journal::{EventBody, Journal};
//! use majordomus_cli::mesh::notices::read;
//!
//! let j = Journal::open(Arc::new(NodeIdentity::ephemeral().unwrap()), "0000000000000001",
//!     "repo".into(), None).unwrap();
//! j.append_own(EventBody::NoticePublished { session: "s1".into(),
//!     subject: "worktree cleanup".into(), text: "removed 3 merged worktrees".into(),
//!     bytes: Some(4096) }).unwrap();
//! let notices = read(&j.events());
//! assert_eq!(notices[0].subject, "worktree cleanup");
//! assert_eq!(notices[0].bytes, Some(4096));
//! ```

use std::collections::{BTreeMap, VecDeque};

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::journal::{causal_key, EventBody, MeshEvent, StreamId};

/// The notices a reading keeps of one stream: its newest.
pub const KEPT_PER_STREAM: usize = 64;

/// The seconds that pass between two notices of one session.
pub const NOTICE_INTERVAL_SECONDS: u64 = 60;

/// The most bytes a notice's subject carries.
pub const SUBJECT_MAX: usize = 256;

/// The most bytes a notice's text carries.
pub const TEXT_MAX: usize = 1024;

/// One notice as a reader sees it.
///
/// ```
/// use majordomus_cli::mesh::notices::Notice;
///
/// let notice = Notice { event: "n-r-1/7".into(), session: "n-r-1/s1".into(),
///     runtime: "n-r".into(), published_at: "2026-12-20T10:00:00Z".into(),
///     published_lamport: 7, subject: "disk prune".into(), text: "one run".into(),
///     bytes: None };
/// assert!(serde_json::to_value(&notice).unwrap().get("bytes").is_none(), "absent, not null");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[schemars(rename = "MeshNotice")]
pub struct Notice {
    /// The event that carries it: one event is one notice, whatever road it took here.
    pub event: String,
    /// The session that published it, `<stream>/<session>`.
    pub session: String,
    /// The runtime it published it on.
    pub runtime: String,
    /// When, RFC 3339, by that runtime's clock.
    pub published_at: String,
    /// Its Lamport stamp.
    pub published_lamport: u64,
    /// What the session did it to.
    pub subject: String,
    /// What it did.
    pub text: String,
    /// The bytes it freed or moved, when that is what it did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bytes: Option<u64>,
}

/// Notices read in causal order: by the Lamport stamp they were published at, then by the
/// event that carries them, which is unique and makes the order total.
impl crate::order::Ordered for Notice {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        crate::order::OrderKey::plain(&self.event, &self.event)
            .ranked(i64::try_from(self.published_lamport).unwrap_or(i64::MAX))
    }
}

/// The newest [`KEPT_PER_STREAM`] notices of every stream in `events`, in causal order.
///
/// ```
/// assert!(majordomus_cli::mesh::notices::read(&[]).is_empty());
/// ```
pub fn read(events: &[MeshEvent]) -> Vec<Notice> {
    // keyed by the causal position, as the fold keys it: the map orders, and the same event
    // twice (one notice that took two roads here) is one entry
    let ordered: Vec<&MeshEvent> = (events.iter())
        .filter(|e| e.kind() == "notice_published")
        .map(|e| (causal_key(e), e))
        .collect::<BTreeMap<_, _>>()
        .into_values()
        .collect();
    let mut kept: BTreeMap<&StreamId, VecDeque<Notice>> = BTreeMap::new();
    for event in ordered {
        if let Some(EventBody::NoticePublished {
            session,
            subject,
            text,
            bytes,
        }) = event.body()
        {
            let of_stream = kept.entry(&event.stream).or_default();
            if of_stream.len() == KEPT_PER_STREAM {
                of_stream.pop_front();
            }
            of_stream.push_back(Notice {
                event: event.id(),
                session: format!("{}/{session}", event.stream),
                runtime: event.stream.runtime_key(),
                published_at: crate::peers::rfc3339(
                    std::time::UNIX_EPOCH + std::time::Duration::from_secs(event.at),
                ),
                published_lamport: event.lamport,
                subject,
                text,
                bytes,
            });
        }
    }
    let mut all: Vec<Notice> = kept.into_values().flatten().collect();
    crate::order::canonical(&mut all);
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::identity::NodeIdentity;
    use crate::mesh::journal::{Journal, StreamLiveness};
    use crate::mesh::state::fold;
    use std::sync::Arc;

    fn journal() -> Arc<Journal> {
        let node = Arc::new(NodeIdentity::ephemeral().unwrap());
        Arc::new(Journal::open(node, "0000000000000001", "repo".into(), None).unwrap())
    }

    fn notice(subject: &str, text: &str) -> EventBody {
        EventBody::NoticePublished {
            session: "s1".into(),
            subject: subject.into(),
            text: text.into(),
            bytes: None,
        }
    }

    #[test]
    fn the_newest_notices_of_a_stream_are_kept_in_order() {
        let j = journal();
        for n in 0..KEPT_PER_STREAM + 2 {
            j.append_own(notice(&format!("run {n}"), "pruned")).unwrap();
        }
        let kept = read(&j.events());
        assert_eq!(kept.len(), KEPT_PER_STREAM);
        assert_eq!(kept[0].subject, "run 2", "the oldest went");
        assert_eq!(
            kept.last().unwrap().subject,
            format!("run {}", KEPT_PER_STREAM + 1)
        );
    }

    #[test]
    fn a_notice_over_its_bounds_or_without_a_subject_is_refused() {
        let good = notice(&"s".repeat(SUBJECT_MAX), &"t".repeat(TEXT_MAX));
        assert!(good.validate().is_ok());
        assert!(notice(&"s".repeat(SUBJECT_MAX + 1), "t")
            .validate()
            .is_err());
        assert!(notice("s", &"t".repeat(TEXT_MAX + 1)).validate().is_err());
        assert!(notice(" ", "t").validate().is_err());
        assert!(journal().append_own(notice("two\nlines", "t")).is_err());
    }

    /// A runtime that knows the kind and one that does not digest the same events the same.
    #[test]
    fn a_notice_leaves_one_digest_in_a_mesh_of_mixed_versions() {
        let j = journal();
        j.append_own(notice("disk prune", "one run")).unwrap();
        let known = j.events();
        let mut unknown = known.clone();
        unknown[0].body["kind"] = "notice_of_a_later_version".into();
        assert!(
            unknown[0].body().is_none(),
            "not a kind this executable reads"
        );
        let digest = |events: &[MeshEvent]| fold(events, &|_| StreamLiveness::Own).digest;
        assert_eq!(digest(&known), digest(&unknown));
        assert_eq!((read(&known).len(), read(&unknown).len()), (1, 0));
    }
}
