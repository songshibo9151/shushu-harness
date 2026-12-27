//! Reference-only memory. Payload deletion belongs to an external store.
use crate::{Id, Result, require};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Idea,
    Lesson,
    Fact,
    Preference,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Stage {
    Candidate,
    Active,
    Dormant,
    Retired,
    Rejected,
    Forgotten,
    Expired,
}

#[derive(Debug)]
pub struct Memory {
    pub(crate) kind: Kind,
    pub(crate) until: u64,
    pub(crate) stage: Stage,
    source: Option<Id>,
    tags: BTreeSet<Id>,
    acceptance: Option<Id>,
}

fn unique(tags: &[Id]) -> Result<BTreeSet<Id>> {
    let set: BTreeSet<Id> = tags.iter().cloned().collect();
    require(
        (1..=8).contains(&tags.len()) && set.len() == tags.len(),
        "need 1 to 8 unique tags",
    )?;
    Ok(set)
}
impl Memory {
    pub(crate) fn new(
        kind: Kind,
        source: &Id,
        tags: &[Id],
        until: u64,
        acceptance: Option<Id>,
        at: u64,
    ) -> Result<Self> {
        require(until > at, "already expired")?;
        Ok(Self {
            kind,
            source: Some(source.clone()),
            tags: unique(tags)?,
            until,
            stage: Stage::Candidate,
            acceptance,
        })
    }
    pub fn status(&self, at: u64) -> Stage {
        if matches!(
            self.stage,
            Stage::Candidate | Stage::Active | Stage::Dormant
        ) && at >= self.until
        {
            Stage::Expired
        } else {
            self.stage
        }
    }
    pub(crate) fn review(&mut self, at: u64, approve: bool) -> Result<()> {
        require(
            self.status(at) == Stage::Candidate,
            "not a current candidate",
        )?;
        self.stage = if approve {
            Stage::Active
        } else {
            Stage::Rejected
        };
        Ok(())
    }
    pub(crate) fn sleep(&mut self, at: u64) -> Result<()> {
        require(self.status(at) == Stage::Active, "not active")?;
        self.stage = Stage::Dormant;
        Ok(())
    }
    pub(crate) fn wake(&mut self, at: u64) -> Result<()> {
        require(self.status(at) == Stage::Dormant, "not dormant or expired")?;
        self.stage = Stage::Active;
        Ok(())
    }
    pub(crate) fn retire(&mut self) -> Result<()> {
        require(
            matches!(self.stage, Stage::Active | Stage::Dormant),
            "not an approved record",
        )?;
        self.stage = Stage::Retired;
        Ok(())
    }
    pub(crate) fn forget(&mut self) -> Result<()> {
        require(self.stage != Stage::Forgotten, "already forgotten")?;
        self.source = None;
        self.acceptance = None;
        self.tags.clear();
        self.stage = Stage::Forgotten;
        Ok(())
    }
}

#[derive(Debug, Serialize)]
pub struct Hit {
    pub memory: Id,
    pub source: Id,
    pub kind: Kind,
    pub matches: u8,
    pub lead_only: bool,
    pub acceptance: Option<Id>,
}
pub(crate) fn recall(
    rows: &BTreeMap<Id, Memory>,
    at: u64,
    tags: &[Id],
    ideas: bool,
    limit: usize,
    min: u8,
) -> Result<Vec<Hit>> {
    let tags = unique(tags)?;
    let mut result = Vec::new();
    for (key, m) in rows {
        let lead_only = match m.status(at) {
            Stage::Active => false,
            Stage::Dormant if ideas && m.kind == Kind::Idea => true,
            _ => continue,
        };
        let hits = m.tags.intersection(&tags).count() as u8;
        if hits >= min {
            result.push(Hit {
                memory: key.clone(),
                source: m.source.clone().ok_or("lost reference")?,
                kind: m.kind,
                matches: hits,
                lead_only,
                acceptance: m.acceptance.clone(),
            });
        }
    }
    result.sort_by(|a, b| {
        a.lead_only
            .cmp(&b.lead_only)
            .then_with(|| b.matches.cmp(&a.matches))
            .then_with(|| a.memory.cmp(&b.memory))
    });
    result.truncate(limit);
    Ok(result)
}
