//! Shushu Harness³. A deterministic reference protocol for one trust domain.
//!
//! An authenticated host selects roles, supplies a monotonic clock and owns
//! evidence, private payloads and side effects. This crate models decisions.
pub mod journal;
pub mod learning;
mod plan;
mod vault;

use learning::{Label, Learner};
pub use plan::{Phase, Task};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
    str::FromStr,
};
pub use vault::{Hit, Kind, Memory, Stage};

pub type Result<T> = std::result::Result<T, &'static str>;
fn require(condition: bool, error: &'static str) -> Result<()> {
    if condition { Ok(()) } else { Err(error) }
}

/// Opaque public handle. Do not put a person's name, content or secrets here.
#[derive(Debug, Clone, Eq, PartialEq, Ord, PartialOrd, Deserialize, Serialize)]
#[serde(try_from = "String")]
pub struct Id(String);
impl TryFrom<String> for Id {
    type Error = &'static str;
    fn try_from(s: String) -> Result<Self> {
        require(
            !s.is_empty()
                && s.chars().count() <= 64
                && s.chars().all(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '一'..='鿿')
                }),
            "expected a short identifier",
        )?;
        Ok(Self(s))
    }
}
impl FromStr for Id {
    type Err = &'static str;
    fn from_str(s: &str) -> Result<Self> {
        Self::try_from(s.to_owned())
    }
}
impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Human,
    Agent,
    Witness,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: Id,
    pub at: u64,
    pub role: Role,
    pub action: Action,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    Open {
        goal: Id,
        criterion: Id,
        boundary: Id,
    },
    Amend {
        task: Id,
        goal: Id,
        criterion: Id,
        boundary: Id,
        reason: Id,
    },
    Pause {
        task: Id,
        revision: Id,
        checkpoint: Id,
        next: Id,
    },
    Resume {
        task: Id,
        pause: Id,
    },
    Submit {
        task: Id,
        revision: Id,
        artifact: Id,
    },
    Inspect {
        task: Id,
        submission: Id,
        evidence: Id,
        goal_ok: bool,
        system_ok: bool,
    },
    Accept {
        task: Id,
        inspection: Id,
    },
    Cancel {
        task: Id,
        reason: Id,
    },
    Grant {
        task: Id,
        acceptance: Id,
        effect: Id,
        until: u64,
    },
    Revoke {
        task: Id,
        grant: Id,
    },
    Reserve {
        task: Id,
        grant: Id,
        effect: Id,
    },
    Settle {
        task: Id,
        reservation: Id,
        receipt: Id,
        delivered: bool,
    },
    Propose {
        kind: Kind,
        source: Id,
        tags: Vec<Id>,
        until: u64,
        acceptance: Option<Id>,
    },
    Review {
        memory: Id,
        approve: bool,
    },
    Sleep {
        memory: Id,
    },
    Wake {
        memory: Id,
    },
    Retire {
        memory: Id,
        reason: Id,
    },
    Forget {
        memory: Id,
    },
    Correct {
        memory: Id,
        replacement: Id,
    },
    Fit {
        labels: Vec<Label>,
    },
    Probe {
        trial: Id,
        labels: Vec<Label>,
    },
    Adopt {
        trial: Id,
    },
    Revert {
        trial: Id,
        reason: Id,
    },
}

impl Action {
    pub fn role(&self) -> Role {
        use Action::*;
        match self {
            Pause { .. } | Resume { .. } | Submit { .. } | Reserve { .. } | Propose { .. } => {
                Role::Agent
            }
            Inspect { .. } | Settle { .. } | Fit { .. } | Probe { .. } => Role::Witness,
            Open { .. }
            | Amend { .. }
            | Accept { .. }
            | Cancel { .. }
            | Grant { .. }
            | Revoke { .. }
            | Review { .. }
            | Sleep { .. }
            | Wake { .. }
            | Retire { .. }
            | Forget { .. }
            | Correct { .. }
            | Adopt { .. }
            | Revert { .. } => Role::Human,
        }
    }
}

/// Rebuild from complete events in log order. A machine is single-project and
/// single-audience. Do not multiplex unrelated principals through it.
#[derive(Default, Debug)]
pub struct Machine {
    at: u64,
    ids: BTreeSet<Id>,
    tasks: BTreeMap<Id, Task>,
    memories: BTreeMap<Id, Memory>,
    learner: Learner,
}
impl Machine {
    /// Reject before mutation. The trusted channel must supply the role.
    pub fn apply(&mut self, via: Role, e: &Event) -> Result<()> {
        require(e.at >= self.at, "clock regression")?;
        require(e.role == via && e.action.role() == via, "role mismatch")?;
        require(!self.ids.contains(&e.id), "duplicate id")?;
        use Action::*;
        let id = &e.id;
        let at = e.at;
        match &e.action {
            Open {
                goal,
                criterion,
                boundary,
            } => {
                self.tasks
                    .insert(id.clone(), Task::new(id, goal, criterion, boundary));
            }
            Amend {
                task,
                goal,
                criterion,
                boundary,
                ..
            } => {
                let t = self.task_mut(task)?;
                t.mutable()?;
                *t = Task::new(id, goal, criterion, boundary);
            }
            Pause {
                task,
                revision,
                checkpoint,
                next,
            } => self.task_mut(task)?.pause(id, revision, checkpoint, next)?,
            Resume { task, pause } => self.task_mut(task)?.resume(pause)?,
            Submit {
                task,
                revision,
                artifact,
            } => self.task_mut(task)?.submit(id, revision, artifact)?,
            Inspect {
                task,
                submission,
                evidence,
                goal_ok,
                system_ok,
            } => {
                self.task_mut(task)?
                    .inspect(id, submission, evidence, *goal_ok, *system_ok)?;
            }
            Accept { task, inspection } => self.task_mut(task)?.accept(id, inspection)?,
            Cancel { task, .. } => {
                let t = self.task_mut(task)?;
                t.mutable()?;
                t.phase = Phase::Cancelled;
            }
            Grant {
                task,
                acceptance,
                effect,
                until,
            } => {
                require(*until > at, "expired grant")?;
                self.task_mut(task)?.grant(id, acceptance, effect, *until)?;
            }
            Revoke { task, grant } => self.task_mut(task)?.revoke(grant)?,
            Reserve {
                task,
                grant,
                effect,
            } => self.task_mut(task)?.reserve(id, grant, effect, at)?,
            Settle {
                task,
                reservation,
                receipt,
                delivered,
            } => {
                self.task_mut(task)?
                    .settle(reservation, receipt, *delivered)?;
            }
            Propose {
                kind,
                source,
                tags,
                until,
                acceptance,
            } => {
                if let Some(accepted) = acceptance {
                    require(
                        self.tasks.values().any(|t| t.accepted(accepted)),
                        "missing task acceptance",
                    )?;
                }
                require(
                    *kind != Kind::Lesson || acceptance.is_some(),
                    "lesson needs acceptance",
                )?;
                let row = Memory::new(*kind, source, tags, *until, acceptance.clone(), at)?;
                self.memories.insert(id.clone(), row);
            }
            Review { memory, approve } => self.entry_mut(memory)?.review(at, *approve)?,
            Sleep { memory } => self.entry_mut(memory)?.sleep(at)?,
            Wake { memory } => self.entry_mut(memory)?.wake(at)?,
            Retire { memory, .. } => self.entry_mut(memory)?.retire()?,
            Forget { memory } => self.entry_mut(memory)?.forget()?,
            Correct {
                memory,
                replacement,
            } => {
                require(memory != replacement, "cannot replace itself")?;
                let old = self.memories.get(memory).ok_or("unknown memory")?;
                let new = self
                    .memories
                    .get(replacement)
                    .ok_or("unknown replacement")?;
                require(
                    new.kind == old.kind && new.stage == Stage::Active && new.until > at,
                    "replacement must be an active peer",
                )?;
                self.entry_mut(memory)?.retire()?;
            }
            Fit { labels } => self.learner.fit(id, labels)?,
            Probe { trial, labels } => self.learner.probe(trial, labels)?,
            Adopt { trial } => self.learner.adopt(trial)?,
            Revert { trial, .. } => self.learner.revert(trial)?,
        }
        self.ids.insert(id.clone());
        self.at = at;
        Ok(())
    }

    fn task_mut(&mut self, id: &Id) -> Result<&mut Task> {
        self.tasks.get_mut(id).ok_or("unknown task")
    }
    fn entry_mut(&mut self, id: &Id) -> Result<&mut Memory> {
        self.memories.get_mut(id).ok_or("unknown memory")
    }

    /// Returns references only. The caller revalidates present-day source access.
    pub fn recall(&self, at: u64, tags: &[Id], ideas: bool, limit: usize) -> Result<Vec<Hit>> {
        require(at >= self.at, "clock regression")?;
        require((1..=20).contains(&limit), "invalid limit")?;
        vault::recall(
            &self.memories,
            at,
            tags,
            ideas,
            limit,
            self.learner.threshold(),
        )
    }

    /// Host-only summary. Reservation state is evidence of a past decision only.
    pub fn view(&self) -> Value {
        let memories: BTreeMap<_, _> = self
            .memories
            .iter()
            .map(|(k, m)| (k, m.status(self.at)))
            .collect();
        json!({"events":self.ids.len(),"as_of":self.at,"tasks":self.tasks,
            "memories":memories,"experiments":self.learner.trials,
            "active_trial":self.learner.active(),"minimum_hits":self.learner.threshold()})
    }
}
