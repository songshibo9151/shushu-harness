//! Fit an auditable recall threshold. It never changes access rules.
//! An independent set of labelled examples must improve before activation.
use crate::{Id, Result, require};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Label {
    pub sample: Id,
    pub hits: u8,
    pub useful: bool,
}

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq, Serialize)]
pub struct Errors {
    pub irrelevant: usize,
    pub missed: usize,
}
impl Errors {
    fn total(self) -> usize {
        self.irrelevant + self.missed
    }
    fn dominates(self, old: Self) -> bool {
        self.irrelevant <= old.irrelevant && self.missed <= old.missed && self.total() < old.total()
    }
}

fn score(threshold: u8, labels: &[Label]) -> Errors {
    let mut e = Errors::default();
    for item in labels {
        match (item.hits >= threshold, item.useful) {
            (true, false) => e.irrelevant += 1,
            (false, true) => e.missed += 1,
            _ => (),
        }
    }
    e
}

#[derive(Clone, Debug, Serialize)]
pub struct Comparison {
    pub n: usize,
    pub baseline: Errors,
    pub candidate: Errors,
}
impl Comparison {
    fn new(old: u8, new: u8, labels: &[Label]) -> Self {
        Self {
            n: labels.len(),
            baseline: score(old, labels),
            candidate: score(new, labels),
        }
    }
    fn passed(&self) -> bool {
        self.candidate.dominates(self.baseline)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Proposed,
    NoGain,
    Passed,
    Rejected,
    Adopted,
    RolledBack,
}

#[derive(Clone, Debug, Serialize)]
pub struct Proposal {
    pub generation: u64,
    pub baseline: u8,
    pub candidate: u8,
    pub training: Comparison,
    pub probe: Option<Comparison>,
    pub status: Status,
}

#[derive(Default, Debug)]
pub(crate) struct Learner {
    // The active stack is separate from the immutable experiment history.
    generation: u64,
    used: BTreeSet<Id>,
    stack: Vec<Id>,
    pub trials: BTreeMap<Id, Proposal>,
}
impl Learner {
    pub fn threshold(&self) -> u8 {
        self.stack
            .last()
            .map(|id| self.trials[id].candidate)
            .unwrap_or(1)
    }
    pub fn active(&self) -> Option<&Id> {
        self.stack.last()
    }

    fn validate(&self, labels: &[Label]) -> Result<()> {
        require((4..=256).contains(&labels.len()), "need 4 to 256 labels")?;
        let mut local = BTreeSet::new();
        for label in labels {
            require(label.hits <= 8, "hits above tag limit")?;
            require(
                !self.used.contains(&label.sample) && local.insert(&label.sample),
                "sample reused",
            )?;
        }
        require(
            labels.iter().any(|x| x.useful) && labels.iter().any(|x| !x.useful),
            "both label classes required",
        )
    }

    pub fn fit(&mut self, id: &Id, labels: &[Label]) -> Result<()> {
        self.validate(labels)?;
        let baseline = self.threshold();
        let mut candidate = baseline;
        let old = score(baseline, labels);
        let mut best = old.total();
        for k in 1..=4 {
            let e = score(k, labels);
            if e.dominates(old) && e.total() < best {
                candidate = k;
                best = e.total();
            }
        }
        let training = Comparison::new(baseline, candidate, labels);
        let status = if training.passed() {
            Status::Proposed
        } else {
            Status::NoGain
        };
        self.used.extend(labels.iter().map(|l| l.sample.clone()));
        self.trials.insert(
            id.clone(),
            Proposal {
                generation: self.generation,
                baseline,
                candidate,
                training,
                probe: None,
                status,
            },
        );
        Ok(())
    }

    pub fn probe(&mut self, trial: &Id, labels: &[Label]) -> Result<()> {
        self.validate(labels)?;
        let t = self.trials.get_mut(trial).ok_or("unknown trial")?;
        require(
            t.status == Status::Proposed && t.generation == self.generation,
            "not a current candidate",
        )?;
        let test = Comparison::new(t.baseline, t.candidate, labels);
        t.status = if test.passed() {
            Status::Passed
        } else {
            Status::Rejected
        };
        t.probe = Some(test);
        self.used.extend(labels.iter().map(|l| l.sample.clone()));
        Ok(())
    }

    pub fn adopt(&mut self, trial: &Id) -> Result<()> {
        let t = self.trials.get_mut(trial).ok_or("unknown trial")?;
        require(
            t.generation == self.generation && t.status == Status::Passed,
            "probe missing, failed or stale",
        )?;
        t.status = Status::Adopted;
        self.stack.push(trial.clone());
        self.generation += 1;
        Ok(())
    }

    pub fn revert(&mut self, trial: &Id) -> Result<()> {
        require(self.active() == Some(trial), "not the active policy")?;
        self.trials.get_mut(trial).ok_or("unknown trial")?.status = Status::RolledBack;
        self.stack.pop();
        self.generation += 1;
        Ok(())
    }
}
