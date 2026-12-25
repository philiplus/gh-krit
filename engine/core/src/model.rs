use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Visibility {
    Public,
    Private,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Effort {
    QuickWin,
    Medium,
    Deep,
}

impl Effort {
    pub fn label(self) -> &'static str {
        match self {
            Effort::QuickWin => "Quick win",
            Effort::Medium => "Medium",
            Effort::Deep => "Deep",
        }
    }
}

/// Which repositories a check counts for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Scope {
    All,
    PublicOnly,
    /// Counts for both, but private repos are judged on the free alternative.
    PrivateAdjusted,
}

impl Scope {
    pub fn label(self) -> &'static str {
        match self {
            Scope::All => "Public & private",
            Scope::PublicOnly => "Public only",
            Scope::PrivateAdjusted => "Private adapted",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Pillar {
    pub id: String,
    pub name: String,
}

/// Pillar id to weight, in a fixed order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Weights(pub BTreeMap<String, f64>);

impl std::ops::Deref for Weights {
    type Target = BTreeMap<String, f64>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Archetype {
    pub id: String,
    pub name: String,
    pub description: String,
    /// They add up to 100.
    pub weights: Weights,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Check {
    pub id: String,
    pub pillar: String,
    pub title: String,
    pub points: f64,
    pub effort: Effort,
    pub scope: Scope,
    pub tip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Capability {
    pub category: String,
    pub name: String,
    pub public: String,
    pub private: String,
    pub workaround: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Pattern {
    pub title: String,
    pub tag: String,
    pub code: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "bindings", derive(uniffi::Enum))]
pub enum Status {
    Pass,
    Partial,
    Fail,
    /// The answer isn't visible to us. Left out of the score.
    Unknown,
    /// The check doesn't count for this repository. Left out of the score.
    NotApplicable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Finding {
    pub check: Check,
    pub status: Status,
    /// Share of the check's points earned, 0 to 1.
    pub ratio: f64,
    /// What was found in this repository.
    pub evidence: String,
    /// What fixing it adds to the total score, after the archetype's weights.
    pub gain: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct PillarScore {
    pub pillar: Pillar,
    /// The archetype's weight, less the share of the pillar we couldn't see.
    pub weight: f64,
    /// 0 to 100; none when no check in the pillar could be judged.
    pub percent: Option<f64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Tally {
    pub pass: u32,
    pub partial: u32,
    pub fail: u32,
    pub unknown: u32,
    pub not_applicable: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "bindings", derive(uniffi::Record))]
pub struct Critique {
    pub name: String,
    pub summary: String,
    pub visibility: Visibility,
    pub archetype: Archetype,
    pub score: f64,
    pub grade: String,
    pub grade_label: String,
    pub tally: Tally,
    pub pillars: Vec<PillarScore>,
    pub findings: Vec<Finding>,
    /// Check ids: quick wins not fully earned, largest gain first.
    pub quick_wins: Vec<String>,
    /// Check ids: fully earned, most points first.
    pub strengths: Vec<String>,
    pub warnings: Vec<String>,
}

impl Critique {
    pub fn finding(&self, check: &str) -> Option<&Finding> {
        self.findings.iter().find(|f| f.check.id == check)
    }
}
