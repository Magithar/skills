use crate::experiment::{Classification, ClosureStatus, HypothesisStatus, Mechanism, ReviewKind};
use clap::{Args, Parser, Subcommand};

/// Every free-text field is a claim someone has to stand behind; an empty
/// string satisfies "required" for clap but says nothing.
fn non_blank(s: &str) -> Result<String, String> {
    if s.trim().is_empty() {
        return Err("must not be blank".into());
    }
    Ok(s.to_string())
}

#[derive(Parser)]
#[command(name = "evidence-loop", version, about = "Deterministic evidence bookkeeping and closure enforcement.")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Create BOARD.md and .evidence-loop/ in the current directory.
    Init,

    /// Register a new experiment and its hypothesis.
    ///
    /// Refused while another experiment is still open: finish it, or set it
    /// aside with `abandon`.
    New {
        #[arg(value_parser = non_blank)]
        hypothesis: String,
    },

    /// Set an unfinished experiment aside, with a reason. It never reaches
    /// the hypothesis gate, and stays on record as abandoned.
    Abandon {
        experiment: String,
        #[arg(long, value_parser = non_blank)]
        reason: String,
    },

    /// Show the current experiment and its state.
    Status {
        #[arg(long)]
        json: bool,
    },

    /// Show the next permitted action for the current experiment.
    Next {
        #[arg(long)]
        json: bool,
        /// Operate on this experiment instead of the current one.
        experiment: Option<String>,
    },

    /// Mechanically verify a raw artifact and record its structure.
    Verify {
        experiment: String,
        /// Path to the raw artifact, relative to the project root.
        path: String,
        #[arg(long)]
        baseline: Option<String>,
    },

    /// Record a result from verified raw evidence.
    Result {
        experiment: String,
        #[arg(long, value_enum, ignore_case = true)]
        classification: Classification,
        #[arg(long, value_enum, ignore_case = true)]
        mechanism: Mechanism,
        #[arg(long = "hypothesis-status", value_enum, ignore_case = true)]
        hypothesis_status: HypothesisStatus,
        #[arg(long, value_parser = non_blank)]
        observation: String,
        #[arg(long, value_parser = non_blank)]
        interpretation: String,
        /// Explicitly override the DEGENERATE-implies-UNTESTED rule.
        #[arg(long)]
        override_flag: bool,
        #[arg(long)]
        override_reason: Option<String>,
    },

    /// Approve a recorded result, or reject it back to be recorded again.
    ReviewResult {
        experiment: String,
        #[arg(long, value_parser = non_blank)]
        reviewer: String,
        #[command(flatten)]
        kind: ReviewKindArgs,
        #[command(flatten)]
        verdict: VerdictArgs,
        #[arg(long)]
        notes: Option<String>,
    },

    /// Commit the raw artifact to git, separately from interpretation.
    CommitArtifact {
        experiment: String,
        /// Pin the artifact's hash for integrity without committing it into
        /// the subject repository's git history. Use when raw evidence
        /// shouldn't become part of that repo's public/shared history.
        #[arg(long)]
        local: bool,
    },

    /// Record experiment closure.
    Close {
        experiment: String,
        #[arg(long, value_enum, ignore_case = true)]
        status: ClosureStatus,
        #[arg(long, value_parser = non_blank)]
        established: String,
        #[arg(long, name = "not-established", value_parser = non_blank)]
        not_established: String,
        #[arg(long, value_parser = non_blank)]
        remaining_questions: String,
    },

    /// Approve a recorded closure, or reject it back to be recorded again.
    ReviewClosure {
        experiment: String,
        #[arg(long, value_parser = non_blank)]
        reviewer: String,
        #[command(flatten)]
        kind: ReviewKindArgs,
        #[command(flatten)]
        verdict: VerdictArgs,
        #[arg(long)]
        notes: Option<String>,
    },

    /// Confirm every prerequisite is met and open the hypothesis gate.
    Gate {
        experiment: String,
        #[arg(long)]
        json: bool,
    },
}

/// There is no default: whoever records a review has to say which kind it
/// was, so an unstated one can never pass as independent.
#[derive(Args)]
#[group(required = true, multiple = false)]
pub struct ReviewKindArgs {
    /// Someone other than the recorder did this review. Recorded as a
    /// claim: evidence-loop cannot check it.
    #[arg(long)]
    pub independent: bool,
    /// The recorder reviewed their own work. Does not block the
    /// transition, but stays visible as a self-review.
    #[arg(long = "self")]
    pub self_reviewed: bool,
}

impl ReviewKindArgs {
    pub fn kind(&self) -> ReviewKind {
        if self.self_reviewed {
            ReviewKind::SelfReviewed
        } else {
            ReviewKind::Independent
        }
    }
}

/// A review has to reach a verdict. Notes alone never stop a wrong result:
/// only a rejection does.
#[derive(Args)]
#[group(required = true, multiple = false)]
pub struct VerdictArgs {
    /// The reviewed record holds up against the evidence.
    #[arg(long)]
    pub approve: bool,
    /// The reviewed record does not hold up, and why. It stays on file as
    /// rejected, and the step before the review has to be done again.
    #[arg(long, value_name = "WHY", value_parser = non_blank)]
    pub reject: Option<String>,
}
