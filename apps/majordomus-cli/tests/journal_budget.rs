//! The journal a hub holds in memory has a byte budget (I4934): many events whose total is
//! more than the budget arrive, and the journal never holds more bytes than it; what it
//! refuses is refused by a named reason, counted, and stays with the peer that still holds
//! it, so that compaction of the dead makes room and it arrives after all. Everything runs in
//! process; no socket, no shared service.

use std::sync::Arc;
use std::time::Duration;

use majordomus_cli::mesh::identity::NodeIdentity;
use majordomus_cli::mesh::journal::{
    byte_budget_for, EventBody, Journal, Rejection, SessionInfo, MAX_EVENT_BYTES,
};

fn journal(runtime: &str, budget: Option<usize>) -> Journal {
    let identity = Arc::new(NodeIdentity::ephemeral().unwrap());
    match budget {
        None => Journal::open(identity, runtime, "repo".into(), None).unwrap(),
        Some(budget) => {
            Journal::open_budgeted(identity, runtime, "repo".into(), None, &|_| Ok(()), budget)
                .unwrap()
        }
    }
}

#[test]
fn journal_byte_budget() {
    // The hosted hub's declaration, 256 MiB, gives a quarter of it to the journal.
    assert_eq!(byte_budget_for(Some(256 << 20)), 64 << 20);

    let budget = 64 * 1024;
    let hub = journal("00000000000000a0", Some(budget));
    let writer = journal("00000000000000a1", None);
    let gone = journal("00000000000000a2", None);

    // A runtime that then goes quiet fills part of the hub with events nobody needs.
    let filler = "x".repeat(500);
    for i in 0..10 {
        let mut info = SessionInfo::named(&format!("gone-{i}"), "cli");
        info.intent = Some(filler.clone());
        gone.append_own(EventBody::SessionOpened { info }).unwrap();
    }
    let report = hub.ingest(&gone.missing_for(&hub.marks(), usize::MAX), &|_| Ok(()));
    assert_eq!(report.accepted, 10);

    // A live writer then sends far more than the budget holds, in rounds as a link does.
    let mut written = 0usize;
    for i in 0..400 {
        let mut info = SessionInfo::named(&format!("live-{i}"), "cli");
        info.intent = Some(filler.clone());
        let event = writer
            .append_own(EventBody::SessionOpened { info })
            .unwrap();
        written += serde_json::to_vec(&event).unwrap().len();
    }
    assert!(written > budget * 4, "the events total {written} bytes");
    let mut refused = 0u64;
    for _ in 0..8 {
        let round = writer.missing_for(&hub.marks(), 16 * 1024);
        let report = hub.ingest(&round, &|_| Ok(()));
        refused += report
            .rejected
            .get(&Rejection::Capacity)
            .copied()
            .unwrap_or(0);
        assert_eq!(
            report.rejected_total(),
            report
                .rejected
                .get(&Rejection::Capacity)
                .copied()
                .unwrap_or(0),
            "the budget refuses for capacity and for nothing else"
        );
        assert!(hub.tallies().held_bytes <= budget);
    }
    let tallies = hub.tallies();
    assert!(refused > 0, "{tallies:?}");
    assert_eq!(tallies.byte_budget, budget);
    assert!(
        tallies.over_budget >= refused,
        "every budget refusal is counted"
    );
    assert!(
        tallies.held_bytes > budget / 4 * 3 && tallies.held_bytes <= budget,
        "{tallies:?}"
    );
    let behind = writer.missing_for(&hub.marks(), usize::MAX).len();
    assert!(
        behind > 0,
        "what was refused is still offered by its writer"
    );

    // Over three quarters of its budget, the hub's compaction is due without being forced,
    // and frees the stream silent past its expiry — the live writer's stays.
    let expiry = Duration::from_millis(300);
    std::thread::sleep(expiry * 2);
    writer.beat_own();
    hub.merge_marks(&writer.marks(), &|_| true, expiry);
    let freed = hub.compact(expiry, Duration::ZERO, Duration::ZERO, false);
    assert_eq!(freed, 10, "the quiet runtime's events, and only them");
    let report = hub.ingest(&writer.missing_for(&hub.marks(), usize::MAX), &|_| Ok(()));
    assert!(
        report.accepted > 0,
        "the room made is taken by what was refused"
    );
    let after = hub.tallies();
    assert!(after.held_bytes <= budget, "{after:?}");
    assert!(after.events > tallies.events - 10);

    // An event is never larger than a budget can hold one of.
    assert!(MAX_EVENT_BYTES < budget);
}
