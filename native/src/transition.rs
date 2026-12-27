//! Deterministic parts of the existing single-writer ledger. There are no paths,
//! credentials, message bodies, recipient IDs, clocks or network access here.
use serde::{Deserialize, Serialize};
use std::{cmp::Ordering, collections::HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Lane {
    Interactive,
    Ambient,
    Any,
}
#[derive(Clone, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Job {
    busy: bool,
    lane: Lane,
    // Dense, per-invocation number. Zero denotes no grouping.
    scope: u64,
    due: f64,
    priority: i32,
    created: f64,
}

pub(crate) fn select(lane: Lane, at: f64, rows: &[Job]) -> Result<Option<usize>, ()> {
    if !at.is_finite()
        || rows.len() > 100_000
        || rows
            .iter()
            .any(|j| j.lane == Lane::Any || !j.due.is_finite() || !j.created.is_finite())
    {
        return Err(());
    }
    let busy: HashSet<_> = rows
        .iter()
        .filter(|j| j.busy && j.scope != 0)
        .map(|j| j.scope)
        .collect();
    let compare = |a: &Job, b: &Job| -> Ordering {
        (a.lane == Lane::Ambient, a.priority)
            .cmp(&(b.lane == Lane::Ambient, b.priority))
            .then_with(|| a.created.partial_cmp(&b.created).expect("finite time"))
    };
    Ok(rows
        .iter()
        .enumerate()
        .filter(|(_, j)| {
            !j.busy
                && j.due <= at
                && (lane == Lane::Any || lane == j.lane)
                && !busy.contains(&j.scope)
        })
        .min_by(|(_, a), (_, b)| compare(a, b))
        .map(|(i, _)| i))
}

pub(crate) fn recover(successor: bool, attempts: u64) -> &'static str {
    if successor {
        "coalesced"
    } else if attempts < 2 {
        "pending"
    } else {
        "failed"
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Purpose {
    Presence,
    Deferred,
    Answer,
    Legacy,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Accepted,
    Unknown,
    Rejected,
    Closed,
}
#[derive(Clone, Copy, Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub(crate) struct Previous {
    same_result: bool,
    // None: old evidence without a cryptographic binding. Never enables a retry.
    same_binding: Option<bool>,
    purpose: Purpose,
    phase: Phase,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Choice {
    Reserve,
    Occupied,
    Mismatch,
    Review,
}

pub(crate) fn reserve(purpose: Purpose, prior: &[Previous]) -> Choice {
    if purpose == Purpose::Legacy || prior.len() > 1024 {
        return Choice::Review;
    }
    let mut decision = Choice::Reserve;
    let mut retried = false;
    for item in prior {
        if item.same_result && (item.same_binding == Some(false) || item.purpose != purpose) {
            return Choice::Mismatch;
        }
        // A successful temporary notice can precede an actual answer. A
        // presence indication can never follow a final answer. Unknown or
        // unclassified receipts are never proof that a retry is safe.
        if !item.same_result
            && ((item.purpose == Purpose::Presence && purpose != Purpose::Presence)
                || (item.purpose == Purpose::Deferred
                    && purpose == Purpose::Answer
                    && item.phase == Phase::Accepted))
        {
            continue;
        }
        if item.phase == Phase::Unknown || item.purpose == Purpose::Legacy {
            decision = Choice::Review;
        } else if item.same_binding == Some(false) && item.purpose == purpose {
            return Choice::Mismatch;
        } else if item.same_result
            && item.same_binding == Some(true)
            && item.phase == Phase::Rejected
            && !retried
        {
            retried = true;
        } else if decision != Choice::Review {
            decision = Choice::Occupied;
        }
    }
    decision
}

#[derive(Deserialize, Copy, Clone, Debug)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Evidence {
    AcceptedWithId,
    AcceptedNoId,
    PreflightRejected,
    ProviderRejected,
    Unknown,
}
pub(crate) fn settle(evidence: Evidence, voice: bool, attempt: u32, ceiling: u32) -> &'static str {
    if attempt == 0 {
        return "uncertain_needs_review";
    }
    match evidence {
        Evidence::AcceptedWithId | Evidence::AcceptedNoId => "sent",
        Evidence::Unknown => "uncertain_needs_review",
        Evidence::ProviderRejected if voice => "uncertain_needs_review",
        _ if voice || attempt >= ceiling => "dead_letter",
        _ => "retry_pending",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Choice::*;
    use Phase::*;
    use Purpose::*;
    fn job(lane: Lane, scope: u64, priority: i32) -> Job {
        Job {
            busy: false,
            lane,
            scope,
            due: 0.,
            priority,
            created: 5.,
        }
    }
    #[test]
    fn lane_priority_time_and_stable_index() {
        let a = job(Lane::Ambient, 1, 0);
        let b = job(Lane::Interactive, 2, 9);
        let mut c = job(Lane::Interactive, 2, 8);
        c.created = 9.;
        let mut d = c.clone();
        d.created = 8.;
        let rows = [a, b, c, d.clone(), d];
        assert_eq!(select(Lane::Any, 1., &rows), Ok(Some(3)));
        assert_eq!(select(Lane::Ambient, 1., &rows), Ok(Some(0)));
        assert_eq!(select(Lane::Interactive, -1., &rows), Ok(None));
    }
    #[test]
    fn busy_cross_lane_and_ungrouped() {
        let mut a = job(Lane::Ambient, 1, 0);
        a.busy = true;
        let b = job(Lane::Interactive, 1, 0);
        let c = job(Lane::Interactive, 0, 2);
        let mut d = c.clone();
        d.busy = true;
        let rows = [a, b, c, d];
        assert_eq!(select(Lane::Any, 5., &rows), Ok(Some(2)));
        assert_eq!(select(Lane::Ambient, 5., &rows), Ok(None));
        assert!(select(Lane::Any, f64::NAN, &rows).is_err());
    }
    #[test]
    fn bounded_recovery() {
        assert_eq!(recover(false, 1), "pending");
        assert_eq!(recover(false, 2), "failed");
        assert_eq!(recover(true, 2), "coalesced");
    }
    fn prev(purpose: Purpose, phase: Phase) -> Previous {
        Previous {
            same_result: false,
            same_binding: None,
            purpose,
            phase,
        }
    }
    #[test]
    fn regenerated_result_cannot_resend() {
        assert_eq!(reserve(Answer, &[]), Reserve);
        assert_eq!(reserve(Answer, &[prev(Answer, Accepted)]), Occupied);
        assert_eq!(reserve(Answer, &[prev(Answer, Unknown)]), Review);
        assert_eq!(reserve(Answer, &[prev(Legacy, Accepted)]), Review);
        assert_eq!(reserve(Answer, &[prev(Answer, Closed)]), Occupied);
        assert_eq!(reserve(Deferred, &[prev(Answer, Accepted)]), Occupied);
    }
    #[test]
    fn mixed_roles_stay_distinct() {
        assert_eq!(
            reserve(
                Answer,
                &[prev(Presence, Accepted), prev(Deferred, Accepted)]
            ),
            Reserve
        );
        assert_eq!(reserve(Answer, &[prev(Deferred, Unknown)]), Review);
        assert_eq!(reserve(Presence, &[prev(Answer, Accepted)]), Occupied);
        assert_eq!(reserve(Presence, &[prev(Presence, Accepted)]), Occupied);
    }
    #[test]
    fn only_rejected_unchanged_result_retries() {
        let mut a = prev(Answer, Rejected);
        assert_eq!(reserve(Answer, &[a]), Occupied);
        a.same_result = true;
        assert_eq!(reserve(Answer, &[a]), Occupied);
        a.same_binding = Some(false);
        assert_eq!(reserve(Answer, &[a]), Mismatch);
        a.same_binding = Some(true);
        assert_eq!(reserve(Answer, &[a]), Reserve);
        assert_eq!(reserve(Answer, &[a, a]), Occupied);
        assert_eq!(reserve(Answer, &[a, prev(Answer, Unknown)]), Review);
    }
    #[test]
    fn receipt_outcomes() {
        use Evidence::*;
        assert_eq!(settle(AcceptedWithId, false, 1, 2), "sent");
        assert_eq!(settle(AcceptedNoId, false, 1, 2), "sent");
        assert_eq!(
            settle(Evidence::Unknown, false, 1, 2),
            "uncertain_needs_review"
        );
        assert_eq!(settle(ProviderRejected, false, 1, 2), "retry_pending");
        assert_eq!(settle(PreflightRejected, false, 2, 2), "dead_letter");
        assert_eq!(
            settle(ProviderRejected, true, 1, 2),
            "uncertain_needs_review"
        );
        assert_eq!(settle(PreflightRejected, true, 1, 2), "dead_letter");
    }
}
