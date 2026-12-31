mod board;
mod cli;
mod evidence;
mod experiment;
mod git;
mod project;
mod state;
mod validation;

use clap::Parser;
use cli::{Cli, Commands};
use experiment::{ArtifactInfo, Classification, ClosureInfo, ClosureStatus, ExperimentRecord, HypothesisStatus, Mechanism, RawInfo, ResultInfo, ReviewKind};
use project::Project;
use state::{check_transition, next_command_for, Command as StepCommand};

fn main() {
    let cli = Cli::parse();
    if let Err(e) = run(cli) {
        eprintln!("error: {e}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> anyhow::Result<()> {
    match cli.command {
        Commands::Init => cmd_init(),
        Commands::New { hypothesis } => cmd_new(hypothesis),
        Commands::Abandon { experiment, reason } => cmd_abandon(experiment, reason),
        Commands::Status { json } => cmd_status(json),
        Commands::Next { json, experiment } => cmd_next(json, experiment),
        Commands::Verify { experiment, path, baseline } => cmd_verify(experiment, path, baseline),
        Commands::Result {
            experiment,
            classification,
            mechanism,
            hypothesis_status,
            observation,
            interpretation,
            override_flag,
            override_reason,
        } => cmd_result(
            experiment,
            classification,
            mechanism,
            hypothesis_status,
            observation,
            interpretation,
            override_flag,
            override_reason,
        ),
        Commands::ReviewResult { experiment, reviewer, kind, verdict, notes } => {
            cmd_review_result(experiment, reviewer, kind.kind(), verdict.reject, notes)
        }
        Commands::CommitArtifact { experiment, local } => cmd_commit_artifact(experiment, local),
        Commands::Close {
            experiment,
            status,
            established,
            not_established,
            remaining_questions,
        } => cmd_close(experiment, status, established, not_established, remaining_questions),
        Commands::ReviewClosure { experiment, reviewer, kind, verdict, notes } => {
            cmd_review_closure(experiment, reviewer, kind.kind(), verdict.reject, notes)
        }
        Commands::Gate { experiment, json } => cmd_gate(experiment, json),
    }
}

fn cmd_init() -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    Project::init(&cwd)?;
    println!("initialized evidence-loop project at {}", cwd.display());
    Ok(())
}

fn cmd_new(hypothesis: String) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let open = project.open_experiments()?;
    if !open.is_empty() {
        let list: Vec<String> = open.iter().map(|r| format!("  {} ({}): {}", r.id, r.state, r.hypothesis)).collect();
        let id = &open[0].id;
        anyhow::bail!(
            "cannot start a new experiment while another is open:\n{}\n\nto continue it:  evidence-loop next {id}\nto set it aside: evidence-loop abandon {id} --reason \"<why>\"",
            list.join("\n")
        );
    }
    let id = project.next_experiment_id()?;
    let record = ExperimentRecord::new(id.clone(), hypothesis);
    project.save_experiment(&record)?;
    project.set_current_experiment(&id)?;
    board::write_board(&project, &record)?;
    println!("{id} created, state {}", record.state);
    Ok(())
}

fn cmd_abandon(experiment: String, reason: String) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    if !record.state.is_open() {
        anyhow::bail!("{} is already finished (state {}); there is nothing to abandon", record.id, record.state);
    }
    record.abandon(reason);
    project.save_experiment(&record)?;
    // Setting aside an older experiment must not take the board away from
    // the current one.
    if project.current_experiment_id().as_deref() == Some(record.id.as_str()) {
        board::write_board(&project, &record)?;
    }
    println!("{} abandoned -> state {}", record.id, record.state);
    Ok(())
}

/// The next command as it would be typed, with the experiment filled in and
/// a `<placeholder>` for each thing only the caller can supply.
fn command_line(record: &ExperimentRecord, command: StepCommand) -> String {
    let args = match command {
        StepCommand::Verify => " <path-to-raw-evidence>".to_string(),
        StepCommand::Result => " --classification <CONCLUSIVE|INCONCLUSIVE|DEGENERATE> --mechanism <EXERCISED|UNEXERCISED> --hypothesis-status <SUPPORTED|REFUTED|UNTESTED> --observation \"<what the evidence shows>\" --interpretation \"<what it means>\"".to_string(),
        StepCommand::ReviewResult | StepCommand::ReviewClosure => {
            " --reviewer \"<name>\" <--independent|--self> <--approve|--reject=\"<why>\">".to_string()
        }
        StepCommand::Close => {
            let statuses = record.result.as_ref().map(validation::allowed_closures).unwrap_or(&[]);
            let statuses: Vec<&str> = statuses.iter().map(|s| s.as_str()).collect();
            let status = match statuses.as_slice() {
                [only] => only.to_string(),
                many => format!("<{}>", many.join("|")),
            };
            format!(
                " --status {status} --established \"<what is now known>\" --not-established \"<what is not>\" --remaining-questions \"<what is left to ask>\""
            )
        }
        StepCommand::CommitArtifact | StepCommand::Gate => String::new(),
    };
    format!("evidence-loop {} {}{args}", command.name(), record.id)
}

fn resolve_experiment(project: &Project, explicit: Option<String>) -> anyhow::Result<String> {
    if let Some(id) = explicit {
        return Ok(id);
    }
    project
        .current_experiment_id()
        .ok_or_else(|| anyhow::anyhow!("no current experiment; run `evidence-loop new \"<hypothesis>\"` first"))
}

fn cmd_status(json: bool) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let Some(id) = project.current_experiment_id() else {
        if json {
            println!("{}", serde_json::json!({ "experiment": null }));
        } else {
            println!("no current experiment");
        }
        return Ok(());
    };
    let record = project.load_experiment(&id)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&record)?);
    } else {
        println!("experiment: {}", record.id);
        println!("hypothesis: {}", record.hypothesis);
        println!("state:      {}", record.state);
    }
    Ok(())
}

fn cmd_next(json: bool, explicit: Option<String>) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let id = resolve_experiment(&project, explicit)?;
    let record = project.load_experiment(&id)?;
    let next = next_command_for(record.state);

    if json {
        let value = serde_json::json!({
            "experiment": record.id,
            "state": record.state.as_str(),
            "next_command": next.map(|c| c.name()),
            "command_line": next.map(|c| command_line(&record, c)),
            "allowed": next.is_some(),
            "rejected_because": record.pending_rejection(),
            "required_facts": next.map(|c| c.required_facts()).unwrap_or(&[]),
            "forbidden": next.map(|c| c.forbidden()).unwrap_or(&[]),
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }

    println!("EXPERIMENT\n{}\n", record.id);
    println!("STATE\n{}\n", record.state);
    if let Some(because) = record.pending_rejection() {
        println!("REJECTED IN REVIEW\n{because}\n");
    }
    match next {
        Some(c) => {
            println!("NEXT ACTION\n{}\n", command_line(&record, c));
            println!("REQUIRED");
            for f in c.required_facts() {
                println!("- {f}");
            }
            println!("\nDO NOT");
            for f in c.forbidden() {
                println!("- {f}");
            }
        }
        None => println!("NEXT ACTION\nnone — experiment is at {}; propose a new hypothesis with `evidence-loop new`", record.state),
    }
    Ok(())
}

fn cmd_verify(experiment: String, path: String, baseline: Option<String>) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::Verify)?;

    let full_path = project.root.join(&path);
    if !full_path.exists() {
        anyhow::bail!("artifact not found: {}", full_path.display());
    }
    if evidence::is_blank(&full_path)? {
        anyhow::bail!("artifact is empty: {}; nothing in it can be evidence", full_path.display());
    }
    let (hash, components, rows, terminus) = if full_path.is_dir() {
        let (hash, file_count) = evidence::hash_dir(&full_path)?;
        (hash, file_count, 0, "bundle".to_string())
    } else {
        let bytes = evidence::read_bytes(&full_path)?;
        let hash = evidence::hash_file(&full_path)?;
        let structure = evidence::inspect_structure(&bytes);
        (hash, structure.components, structure.rows, structure.terminus)
    };
    let baseline_commit = baseline.unwrap_or_else(|| git::short_head(&project.root));

    record.raw = Some(RawInfo {
        path: path.clone(),
        baseline_commit,
        hash,
        components,
        rows,
        terminus,
        verified_at: chrono::Utc::now(),
    });
    record.record_transition(StepCommand::Verify);
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;

    let raw = record.raw.as_ref().unwrap();
    println!("RAW VERIFICATION\n");
    println!("Artifact: {}", raw.path);
    println!("Baseline: {}", raw.baseline_commit);
    if raw.terminus == "bundle" {
        println!("Files: {}", raw.components);
    } else {
        println!("Components: {}", raw.components);
        println!("Rows: {}", raw.rows);
    }
    println!("Terminus: {}", raw.terminus);
    println!("\nResult: PASS -> state {}", record.state);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn cmd_result(
    experiment: String,
    classification: Classification,
    mechanism: Mechanism,
    hypothesis_status: HypothesisStatus,
    observation: String,
    interpretation: String,
    override_flag: bool,
    override_reason: Option<String>,
) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::Result)?;


    validation::validate_result(classification, mechanism, hypothesis_status, override_flag, &override_reason)?;

    record.result = Some(ResultInfo {
        classification,
        mechanism,
        hypothesis_status,
        observation,
        interpretation,
        override_applied: override_flag,
        override_reason,
        recorded_at: chrono::Utc::now(),
        reviewed_at: None,
        reviewer: None,
        review_kind: None,
        review_notes: None,
        rejected_because: None,
    });
    record.record_transition(StepCommand::Result);
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;
    println!("{} result recorded -> state {}", record.id, record.state);
    Ok(())
}

fn cmd_review_result(experiment: String, reviewer: String, kind: ReviewKind, reject: Option<String>, notes: Option<String>) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::ReviewResult)?;

    let result = record
        .result
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("no result recorded for {}", record.id))?;
    result.reviewed_at = Some(chrono::Utc::now());
    result.reviewer = Some(reviewer);
    result.review_kind = Some(kind);
    result.review_notes = notes;
    let verdict = if reject.is_some() { "rejected" } else { "approved" };
    match reject {
        Some(because) => record.reject_result(because),
        None => record.record_transition(StepCommand::ReviewResult),
    }
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;
    println!("{} result {verdict} -> state {}", record.id, record.state);
    Ok(())
}

fn cmd_commit_artifact(experiment: String, local: bool) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::CommitArtifact)?;

    let raw = record
        .raw
        .clone()
        .ok_or_else(|| anyhow::anyhow!("no raw artifact recorded for {}", record.id))?;
    let full_path = project.root.join(&raw.path);
    if !full_path.exists() {
        anyhow::bail!("artifact no longer exists at {}", full_path.display());
    }
    let current_hash = if full_path.is_dir() {
        evidence::hash_dir(&full_path)?.0
    } else {
        evidence::hash_file(&full_path)?
    };
    if current_hash != raw.hash {
        anyhow::bail!(
            "artifact at {} has changed since verification (was {}, now {}); this is new evidence, not the verified artifact",
            raw.path,
            raw.hash,
            current_hash
        );
    }

    let commit_sha = if local {
        None
    } else {
        Some(git::commit_artifact(&project.root, &raw.path, &record.id)?)
    };
    record.artifact = Some(ArtifactInfo {
        committed_at: chrono::Utc::now(),
        commit_sha: commit_sha.clone(),
    });
    record.record_transition(StepCommand::CommitArtifact);
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;
    match commit_sha {
        Some(sha) => println!("{} artifact committed ({sha}) -> state {}", record.id, record.state),
        None => println!(
            "{} artifact pinned locally (hash {}, not committed to git) -> state {}",
            record.id, raw.hash, record.state
        ),
    }
    Ok(())
}

fn cmd_close(
    experiment: String,
    status: ClosureStatus,
    established: String,
    not_established: String,
    remaining_questions: String,
) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::Close)?;

    let result = record
        .result
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("no result recorded for {}", record.id))?;
    validation::validate_closure(result, status)?;

    record.closure = Some(ClosureInfo {
        status,
        established,
        not_established,
        remaining_questions,
        recorded_at: chrono::Utc::now(),
        reviewed_at: None,
        reviewer: None,
        review_kind: None,
        review_notes: None,
        rejected_because: None,
    });
    record.record_transition(StepCommand::Close);
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;
    println!("{} closure recorded -> state {}", record.id, record.state);
    Ok(())
}

fn cmd_review_closure(experiment: String, reviewer: String, kind: ReviewKind, reject: Option<String>, notes: Option<String>) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::ReviewClosure)?;

    let closure = record
        .closure
        .as_mut()
        .ok_or_else(|| anyhow::anyhow!("no closure recorded for {}", record.id))?;
    closure.reviewed_at = Some(chrono::Utc::now());
    closure.reviewer = Some(reviewer);
    closure.review_kind = Some(kind);
    closure.review_notes = notes;
    let verdict = if reject.is_some() { "rejected" } else { "approved" };
    match reject {
        Some(because) => record.reject_closure(because),
        None => record.record_transition(StepCommand::ReviewClosure),
    }
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;
    println!("{} closure {verdict} -> state {}", record.id, record.state);
    Ok(())
}

fn cmd_gate(experiment: String, json: bool) -> anyhow::Result<()> {
    let project = Project::discover(&std::env::current_dir()?)?;
    let mut record = project.load_experiment(&experiment)?;
    check_transition(&record.id, record.state, StepCommand::Gate)?;

    let mut problems = validation::gate_problems(&record);
    if let Some(raw) = &record.raw {
        let path = project.root.join(&raw.path);
        if path.exists() && evidence::is_blank(&path)? {
            problems.push(format!("raw artifact is empty: {}", raw.path));
        }
    }
    if !problems.is_empty() {
        anyhow::bail!(
            "gate stays closed for {}:\n- {}\n\nrecorded steps cannot be rewritten; set it aside with `evidence-loop abandon {} --reason \"<why>\"` and run a new experiment",
            record.id,
            problems.join("\n- "),
            record.id
        );
    }

    record.record_transition(StepCommand::Gate);
    project.save_experiment(&record)?;
    board::write_board(&project, &record)?;

    let result_review_kind = record.result.as_ref().and_then(|r| r.review_kind);
    let closure_review_kind = record.closure.as_ref().and_then(|c| c.review_kind);

    if json {
        let value = serde_json::json!({
            "experiment": record.id,
            "state": record.state.as_str(),
            "raw_verified": record.raw.is_some(),
            "result_reviewed": record.result.as_ref().and_then(|r| r.reviewed_at).is_some(),
            "result_review_kind": result_review_kind.map(|k| k.as_str()),
            "artifact_committed": record.artifact.is_some(),
            "closure_reviewed": record.closure.as_ref().and_then(|c| c.reviewed_at).is_some(),
            "closure_review_kind": closure_review_kind.map(|k| k.as_str()),
            "rejected_results": record.rejected_results.len(),
            "rejected_closures": record.rejected_closures.len(),
        });
        println!("{}", serde_json::to_string_pretty(&value)?);
        return Ok(());
    }

    println!("HYPOTHESIS GATE\n");
    println!("Raw artifact verified: YES");
    println!("Result reviewed:       YES -- {}", ReviewKind::describe(result_review_kind));
    println!("Artifact committed:    YES");
    println!("Closure reviewed:      YES -- {}", ReviewKind::describe(closure_review_kind));
    let (results, closures) = (record.rejected_results.len(), record.rejected_closures.len());
    if results + closures > 0 {
        println!("Rejected on the way:   {results} result(s), {closures} closure(s) -- see BOARD.md");
    }
    if let Some(r) = &record.result {
        println!("\nClassification: {}", r.classification);
        println!("Mechanism exercised: {}", if matches!(r.mechanism, Mechanism::Exercised) { "YES" } else { "NO" });
        println!("Hypothesis status: {}", r.hypothesis_status);
    }
    println!("\nDecision: a new hypothesis may now be proposed with `evidence-loop new`.");
    Ok(())
}
