use crate::experiment::{Classification, ClosureStatus, ExperimentRecord, HypothesisStatus, Mechanism, ResultInfo};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ValidationError {
    #[error(
        "mechanism UNEXERCISED requires hypothesis_status UNTESTED, not {0}: a mechanism that never ran cannot support or refute anything"
    )]
    UnexercisedMustBeUntested(HypothesisStatus),
    #[error(
        "classification DEGENERATE with hypothesis_status {0} requires --override-flag plus --override-reason \"<why>\": a degenerate experiment cannot silently become a conclusion"
    )]
    DegenerateRequiresOverride(HypothesisStatus),
    #[error(
        "closure status {status} contradicts the recorded result ({classification}, {hypothesis_status}); allowed here: {allowed}"
    )]
    ClosureContradictsResult {
        status: ClosureStatus,
        classification: Classification,
        hypothesis_status: HypothesisStatus,
        allowed: String,
    },
}

/// Semantic validation for a result. Structural verification (does the raw
/// artifact exist, was it hashed) happens in `evidence.rs`; this only
/// checks that the *combination* of fields is not self-contradictory.
pub fn validate_result(
    classification: Classification,
    mechanism: Mechanism,
    hypothesis_status: HypothesisStatus,
    override_applied: bool,
    override_reason: &Option<String>,
) -> Result<(), ValidationError> {
    if mechanism == Mechanism::Unexercised && hypothesis_status != HypothesisStatus::Untested {
        return Err(ValidationError::UnexercisedMustBeUntested(hypothesis_status));
    }
    if classification == Classification::Degenerate && hypothesis_status != HypothesisStatus::Untested {
        let has_reason = override_reason.as_ref().is_some_and(|s| !s.trim().is_empty());
        if !override_applied || !has_reason {
            return Err(ValidationError::DegenerateRequiresOverride(hypothesis_status));
        }
    }
    Ok(())
}

/// The closure statuses a result permits. INCONCLUSIVE is always among
/// them: closing on less than the result claimed is caution, not a
/// contradiction. A DEGENERATE result only gets past UNTESTED through an
/// explicit override, so it follows its hypothesis status like any other.
pub fn allowed_closures(result: &ResultInfo) -> &'static [ClosureStatus] {
    if result.classification == Classification::Inconclusive {
        return &[ClosureStatus::Inconclusive];
    }
    match result.hypothesis_status {
        HypothesisStatus::Supported => &[ClosureStatus::Confirmed, ClosureStatus::Inconclusive],
        HypothesisStatus::Refuted => &[ClosureStatus::Refuted, ClosureStatus::Inconclusive],
        HypothesisStatus::Untested => &[ClosureStatus::Inconclusive],
    }
}

pub fn validate_closure(result: &ResultInfo, status: ClosureStatus) -> Result<(), ValidationError> {
    let allowed = allowed_closures(result);
    if allowed.contains(&status) {
        return Ok(());
    }
    Err(ValidationError::ClosureContradictsResult {
        status,
        classification: result.classification,
        hypothesis_status: result.hypothesis_status,
        allowed: allowed.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", "),
    })
}

/// Everything recorded so far, checked again at the gate. Each command
/// already refuses bad input, but a sidecar can predate these rules or have
/// been edited by hand, and the gate is what everyone downstream trusts.
/// Returns every problem found; empty means the gate may open.
pub fn gate_problems(record: &ExperimentRecord) -> Vec<String> {
    let mut problems = Vec::new();
    let blank = |s: &str| s.trim().is_empty();
    let named = |reviewer: &Option<String>| reviewer.as_deref().is_some_and(|s| !blank(s));

    if record.raw.is_none() {
        problems.push("no verified raw artifact".into());
    }
    if record.artifact.is_none() {
        problems.push("raw artifact not committed".into());
    }
    match &record.result {
        None => problems.push("no result recorded".into()),
        Some(r) => {
            if let Err(e) =
                validate_result(r.classification, r.mechanism, r.hypothesis_status, r.override_applied, &r.override_reason)
            {
                problems.push(e.to_string());
            }
            for (name, text) in [("observation", &r.observation), ("interpretation", &r.interpretation)] {
                if blank(text) {
                    problems.push(format!("result has a blank {name}"));
                }
            }
            if r.reviewed_at.is_none() || !named(&r.reviewer) {
                problems.push("result has no named reviewer".into());
            }
        }
    }
    match &record.closure {
        None => problems.push("no closure recorded".into()),
        Some(c) => {
            if let Some(Err(e)) = record.result.as_ref().map(|r| validate_closure(r, c.status)) {
                problems.push(e.to_string());
            }
            for (name, text) in [
                ("established", &c.established),
                ("not_established", &c.not_established),
                ("remaining_questions", &c.remaining_questions),
            ] {
                if blank(text) {
                    problems.push(format!("closure has a blank {name}"));
                }
            }
            if c.reviewed_at.is_none() || !named(&c.reviewer) {
                problems.push("closure has no named reviewer".into());
            }
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unexercised_allows_only_untested_even_with_an_override() {
        for classification in [Classification::Conclusive, Classification::Inconclusive, Classification::Degenerate] {
            for status in [HypothesisStatus::Supported, HypothesisStatus::Refuted] {
                let err =
                    validate_result(classification, Mechanism::Unexercised, status, true, &Some("reason".into())).unwrap_err();
                assert!(matches!(err, ValidationError::UnexercisedMustBeUntested(_)));
            }
            validate_result(classification, Mechanism::Unexercised, HypothesisStatus::Untested, false, &None).unwrap();
        }
    }

    #[test]
    fn closure_must_not_claim_more_than_the_result() {
        use Classification::*;
        use ClosureStatus as C;
        use HypothesisStatus as H;
        let cases: &[(Classification, H, &[C])] = &[
            (Conclusive, H::Supported, &[C::Confirmed, C::Inconclusive]),
            (Conclusive, H::Refuted, &[C::Refuted, C::Inconclusive]),
            (Conclusive, H::Untested, &[C::Inconclusive]),
            (Inconclusive, H::Supported, &[C::Inconclusive]),
            (Inconclusive, H::Refuted, &[C::Inconclusive]),
            (Degenerate, H::Untested, &[C::Inconclusive]),
            (Degenerate, H::Supported, &[C::Confirmed, C::Inconclusive]),
        ];
        for (classification, hypothesis_status, allowed) in cases {
            let result = ResultInfo {
                classification: *classification,
                mechanism: Mechanism::Exercised,
                hypothesis_status: *hypothesis_status,
                observation: "o".into(),
                interpretation: "i".into(),
                override_applied: false,
                override_reason: None,
                recorded_at: chrono::Utc::now(),
                reviewed_at: None,
                reviewer: None,
                review_kind: None,
                review_notes: None,
                rejected_because: None,
            };
            for status in [C::Confirmed, C::Refuted, C::Inconclusive] {
                assert_eq!(
                    validate_closure(&result, status).is_ok(),
                    allowed.contains(&status),
                    "{classification} / {hypothesis_status} / {status}"
                );
            }
        }
    }

    #[test]
    fn degenerate_untested_is_accepted() {
        validate_result(
            Classification::Degenerate,
            Mechanism::Unexercised,
            HypothesisStatus::Untested,
            false,
            &None,
        )
        .unwrap();
    }

    #[test]
    fn degenerate_supported_without_override_is_rejected() {
        let err = validate_result(
            Classification::Degenerate,
            Mechanism::Exercised,
            HypothesisStatus::Supported,
            false,
            &None,
        )
        .unwrap_err();
        assert!(matches!(err, ValidationError::DegenerateRequiresOverride(_)));
    }

    #[test]
    fn degenerate_supported_with_override_is_accepted() {
        validate_result(
            Classification::Degenerate,
            Mechanism::Exercised,
            HypothesisStatus::Supported,
            true,
            &Some("reviewed manually, see notes".into()),
        )
        .unwrap();
    }
}
