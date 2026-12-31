use crate::state::State;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[value(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Classification {
    Conclusive,
    Inconclusive,
    Degenerate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[value(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Mechanism {
    Exercised,
    Unexercised,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[value(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum HypothesisStatus {
    Supported,
    Refuted,
    Untested,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
#[value(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ClosureStatus {
    Confirmed,
    Refuted,
    Inconclusive,
}

/// Whether a review was done by someone other than the person who recorded
/// what's being reviewed, or by the same party because no independent
/// reviewer was available. `Independent` is what the caller claimed; the
/// tool has no way to check it, so it is always displayed as a claim. Self-review does not block a transition -- it
/// exists so that limitation stays visible on the board and in the sidecar
/// instead of being indistinguishable from a real independent check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ReviewKind {
    Independent,
    #[serde(rename = "SELF")]
    SelfReviewed,
}

macro_rules! screaming_display {
    ($t:ty, $($variant:ident => $s:literal),+ $(,)?) => {
        impl $t {
            pub fn as_str(&self) -> &'static str {
                match self { $(Self::$variant => $s),+ }
            }
        }
        impl std::fmt::Display for $t {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                write!(f, "{}", self.as_str())
            }
        }
    };
}

screaming_display!(Classification, Conclusive => "CONCLUSIVE", Inconclusive => "INCONCLUSIVE", Degenerate => "DEGENERATE");
screaming_display!(Mechanism, Exercised => "EXERCISED", Unexercised => "UNEXERCISED");
screaming_display!(HypothesisStatus, Supported => "SUPPORTED", Refuted => "REFUTED", Untested => "UNTESTED");
screaming_display!(ClosureStatus, Confirmed => "CONFIRMED", Refuted => "REFUTED", Inconclusive => "INCONCLUSIVE");
screaming_display!(ReviewKind, Independent => "INDEPENDENT", SelfReviewed => "SELF");

impl ReviewKind {
    /// How a review is described to a reader, on the board and at the gate.
    pub fn describe(kind: Option<Self>) -> &'static str {
        match kind {
            Some(Self::Independent) => "INDEPENDENT (claimed, not checked by evidence-loop)",
            Some(Self::SelfReviewed) => "SELF-REVIEWED -- no independent reviewer available",
            None => "UNSPECIFIED",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RawInfo {
    pub path: String,
    pub baseline_commit: String,
    pub hash: String,
    pub components: u64,
    pub rows: u64,
    pub terminus: String,
    pub verified_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultInfo {
    pub classification: Classification,
    pub mechanism: Mechanism,
    pub hypothesis_status: HypothesisStatus,
    pub observation: String,
    pub interpretation: String,
    #[serde(default)]
    pub override_applied: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub override_reason: Option<String>,
    pub recorded_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_kind: Option<ReviewKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_notes: Option<String>,
    /// Why the reviewer rejected this; present only on rejected records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_because: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArtifactInfo {
    pub committed_at: DateTime<Utc>,
    /// None means the artifact was pinned locally (--local) rather than
    /// committed into the subject repository's git history -- its integrity
    /// still rests on raw.hash, just not on a commit anyone else can see.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit_sha: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosureInfo {
    pub status: ClosureStatus,
    pub established: String,
    pub not_established: String,
    pub remaining_questions: String,
    pub recorded_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_kind: Option<ReviewKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review_notes: Option<String>,
    /// Why the reviewer rejected this; present only on rejected records.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rejected_because: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransitionRecord {
    pub from: State,
    pub to: State,
    pub command: String,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentRecord {
    pub id: String,
    pub hypothesis: String,
    pub state: State,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<RawInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<ResultInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<ArtifactInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closure: Option<ClosureInfo>,
    /// Results and closures a reviewer turned down, oldest first. Kept so a
    /// later approval never hides that an earlier version was rejected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected_results: Vec<ResultInfo>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rejected_closures: Vec<ClosureInfo>,
    /// Why this experiment was set aside; present only when ABANDONED.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abandon_reason: Option<String>,
    #[serde(default)]
    pub history: Vec<TransitionRecord>,
}

impl ExperimentRecord {
    pub fn new(id: String, hypothesis: String) -> Self {
        Self {
            id,
            hypothesis,
            state: State::RawPending,
            created_at: Utc::now(),
            raw: None,
            result: None,
            artifact: None,
            closure: None,
            rejected_results: Vec::new(),
            rejected_closures: Vec::new(),
            abandon_reason: None,
            history: Vec::new(),
        }
    }

    pub fn record_transition(&mut self, command: crate::state::Command) {
        self.push_transition(command.produces(), command.name());
    }

    pub fn abandon(&mut self, reason: String) {
        self.push_transition(State::Abandoned, "abandon");
        self.abandon_reason = Some(reason);
    }

    /// Move the reviewed result to the rejected pile and reopen `result`.
    pub fn reject_result(&mut self, because: String) {
        if let Some(mut result) = self.result.take() {
            result.rejected_because = Some(because);
            self.rejected_results.push(result);
        }
        self.push_transition(State::RawVerified, "review-result --reject");
    }

    /// Move the reviewed closure to the rejected pile and reopen `close`.
    pub fn reject_closure(&mut self, because: String) {
        if let Some(mut closure) = self.closure.take() {
            closure.rejected_because = Some(because);
            self.rejected_closures.push(closure);
        }
        self.push_transition(State::ArtifactCommitted, "review-closure --reject");
    }

    /// The rejection the next command has to answer, if the last review of
    /// that step was one.
    pub fn pending_rejection(&self) -> Option<&str> {
        match self.state {
            State::RawVerified => self.rejected_results.last()?.rejected_because.as_deref(),
            State::ArtifactCommitted => self.rejected_closures.last()?.rejected_because.as_deref(),
            _ => None,
        }
    }

    fn push_transition(&mut self, to: State, command: &str) {
        self.history.push(TransitionRecord {
            from: self.state,
            to,
            command: command.to_string(),
            at: Utc::now(),
        });
        self.state = to;
    }

    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let text = fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("cannot read {}: {e}", path.display()))?;
        Ok(serde_yaml::from_str(&text)?)
    }

    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let text = serde_yaml::to_string(self)?;
        fs::write(path, text)?;
        Ok(())
    }
}
