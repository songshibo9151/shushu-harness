//! A versioned agreement, resumable work and separate delivery receipts.
use crate::{Id, Result, require};
use serde::Serialize;

#[derive(Debug, Copy, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Working,
    Paused,
    Submitted,
    Rework,
    Verified,
    Accepted,
    Reserved,
    Delivered,
    Cancelled,
}
#[derive(Debug, Serialize)]
struct Checkpoint {
    event: Id,
    snapshot: Id,
    next: Id,
}

#[derive(Debug, Serialize)]
struct Submission {
    event: Id,
    artifact: Id,
}
#[derive(Debug, Serialize)]
struct Inspection {
    event: Id,
    evidence: Id,
    goal_ok: bool,
    system_ok: bool,
}
#[derive(Debug, Serialize)]
struct Grant {
    event: Id,
    effect: Id,
    until: u64,
    revoked: bool,
}
#[derive(Debug, Serialize)]
pub struct Task {
    revision: Id,
    goal: Id,
    criterion: Id,
    boundary: Id,
    pub(crate) phase: Phase,
    checkpoint: Option<Checkpoint>,
    submission: Option<Submission>,
    inspection: Option<Inspection>,
    acceptance: Option<Id>,
    grant: Option<Grant>,
    reservation: Option<Id>,
    receipt: Option<Id>,
}

impl Task {
    pub(crate) fn new(id: &Id, goal: &Id, criterion: &Id, boundary: &Id) -> Self {
        Self {
            revision: id.clone(),
            goal: goal.clone(),
            criterion: criterion.clone(),
            boundary: boundary.clone(),
            phase: Phase::Working,
            checkpoint: None,
            submission: None,
            inspection: None,
            acceptance: None,
            grant: None,
            reservation: None,
            receipt: None,
        }
    }
    pub(crate) fn mutable(&self) -> Result<()> {
        require(
            !matches!(
                self.phase,
                Phase::Cancelled | Phase::Accepted | Phase::Reserved | Phase::Delivered
            ),
            "closed agreement",
        )
    }
    fn working(&self, revision: &Id) -> Result<()> {
        require(self.revision == *revision, "stale agreement")?;
        require(
            matches!(self.phase, Phase::Working | Phase::Rework),
            "task is not working",
        )
    }
    pub(crate) fn pause(&mut self, id: &Id, revision: &Id, snapshot: &Id, next: &Id) -> Result<()> {
        self.working(revision)?;
        self.checkpoint = Some(Checkpoint {
            event: id.clone(),
            snapshot: snapshot.clone(),
            next: next.clone(),
        });
        self.phase = Phase::Paused;
        Ok(())
    }
    pub(crate) fn resume(&mut self, pause: &Id) -> Result<()> {
        require(
            self.phase == Phase::Paused
                && self.checkpoint.as_ref().is_some_and(|c| c.event == *pause),
            "stale checkpoint",
        )?;
        self.phase = Phase::Working;
        Ok(())
    }
    pub(crate) fn submit(&mut self, id: &Id, revision: &Id, artifact: &Id) -> Result<()> {
        self.working(revision)?;
        self.submission = Some(Submission {
            event: id.clone(),
            artifact: artifact.clone(),
        });
        self.inspection = None;
        self.phase = Phase::Submitted;
        Ok(())
    }
    pub(crate) fn inspect(
        &mut self,
        id: &Id,
        submission: &Id,
        evidence: &Id,
        goal_ok: bool,
        system_ok: bool,
    ) -> Result<()> {
        require(
            self.phase == Phase::Submitted
                && self
                    .submission
                    .as_ref()
                    .is_some_and(|s| s.event == *submission),
            "stale submission",
        )?;
        self.inspection = Some(Inspection {
            event: id.clone(),
            evidence: evidence.clone(),
            goal_ok,
            system_ok,
        });
        self.phase = if goal_ok && system_ok {
            Phase::Verified
        } else {
            Phase::Rework
        };
        Ok(())
    }
    pub(crate) fn accept(&mut self, id: &Id, inspection: &Id) -> Result<()> {
        require(
            self.phase == Phase::Verified
                && self
                    .inspection
                    .as_ref()
                    .is_some_and(|v| v.event == *inspection),
            "needs current dual evidence",
        )?;
        self.acceptance = Some(id.clone());
        self.phase = Phase::Accepted;
        Ok(())
    }
    pub(crate) fn accepted(&self, id: &Id) -> bool {
        self.acceptance.as_ref() == Some(id)
    }

    pub(crate) fn grant(
        &mut self,
        id: &Id,
        acceptance: &Id,
        effect: &Id,
        until: u64,
    ) -> Result<()> {
        require(
            self.phase == Phase::Accepted && self.accepted(acceptance),
            "missing current acceptance",
        )?;
        // An explicit new grant replaces the older one. No implicit revival.
        self.grant = Some(Grant {
            event: id.clone(),
            effect: effect.clone(),
            until,
            revoked: false,
        });
        self.receipt = None;
        self.reservation = None;
        Ok(())
    }
    pub(crate) fn revoke(&mut self, grant: &Id) -> Result<()> {
        let g = self.grant.as_mut().ok_or("missing grant")?;
        require(g.event == *grant && !g.revoked, "stale grant")?;
        // An in-flight reservation remains uncertain until independently settled.
        g.revoked = true;
        Ok(())
    }
    pub(crate) fn reserve(&mut self, id: &Id, grant: &Id, effect: &Id, at: u64) -> Result<()> {
        require(
            self.phase == Phase::Accepted,
            "already reserved or unavailable",
        )?;
        let g = self.grant.as_ref().ok_or("missing grant")?;
        require(
            g.event == *grant && g.effect == *effect && g.until > at && !g.revoked,
            "invalid authority",
        )?;
        self.reservation = Some(id.clone());
        self.phase = Phase::Reserved;
        Ok(())
    }
    pub(crate) fn settle(&mut self, reservation: &Id, receipt: &Id, delivered: bool) -> Result<()> {
        require(
            self.phase == Phase::Reserved && self.reservation.as_ref() == Some(reservation),
            "stale reservation",
        )?;
        let g = self.grant.as_mut().ok_or("missing grant")?;
        // A terminal failure consumes permission too. Uncertain delivery is not a failure.
        g.revoked = true;
        self.receipt = Some(receipt.clone());
        self.phase = if delivered {
            Phase::Delivered
        } else {
            Phase::Accepted
        };
        Ok(())
    }
}
