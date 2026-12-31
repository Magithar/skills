use std::fs;
use std::path::Path;
use std::process::Command;

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_evidence-loop")
}

fn run(dir: &Path, args: &[&str]) -> (bool, String, String) {
    let out = Command::new(bin()).current_dir(dir).args(args).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

fn setup_project() -> tempfile::TempDir {
    let dir = tempfile::TempDir::new().unwrap();
    Command::new("git").current_dir(dir.path()).args(["init", "-q"]).status().unwrap();
    Command::new("git").current_dir(dir.path()).args(["config", "user.email", "test@example.com"]).status().unwrap();
    Command::new("git").current_dir(dir.path()).args(["config", "user.name", "Test"]).status().unwrap();
    fs::write(dir.path().join("README.md"), "seed\n").unwrap();
    Command::new("git").current_dir(dir.path()).args(["add", "."]).status().unwrap();
    Command::new("git").current_dir(dir.path()).args(["commit", "-q", "-m", "seed"]).status().unwrap();
    dir
}

/// Walks the full H1 evidence lifecycle end to end: a 1-component, 286-row
/// degenerate result that must stay DEGENERATE/UNEXERCISED/UNTESTED all the
/// way to the hypothesis gate, exactly as specced.
#[test]
fn full_h1_lifecycle() {
    let dir = setup_project();
    let root = dir.path();

    let (ok, out, err) = run(root, &["init"]);
    assert!(ok, "init failed: {err}");
    assert!(root.join("BOARD.md").exists());
    assert!(out.contains("initialized"));

    let (ok, out, _) = run(root, &["new", "H1 -- decomposition improves retrieval"]);
    assert!(ok);
    assert!(out.contains("E001"));

    // Illegal transition: cannot record a result before raw is verified.
    let (ok, _, err) = run(
        root,
        &[
            "result", "E001",
            "--classification", "DEGENERATE",
            "--mechanism", "UNEXERCISED",
            "--hypothesis-status", "UNTESTED",
            "--observation", "n/a",
            "--interpretation", "n/a",
        ],
    );
    assert!(!ok);
    assert!(err.contains("illegal transition"), "expected illegal transition, got: {err}");

    // Produce the raw artifact: 1 component, 286 rows.
    let evidence_dir = root.join("evidence/E001/raw");
    fs::create_dir_all(&evidence_dir).unwrap();
    let rows: Vec<serde_json::Value> = (0..286).map(|i| serde_json::json!({ "row": i })).collect();
    fs::write(evidence_dir.join("result.json"), serde_json::to_vec(&rows).unwrap()).unwrap();

    let (ok, out, err) = run(root, &["verify", "E001", "evidence/E001/raw/result.json"]);
    assert!(ok, "verify failed: {err}");
    assert!(out.contains("Components: 1"));
    assert!(out.contains("Rows: 286"));
    assert!(out.contains("RAW_VERIFIED"));

    // Reject the false-refutation combination outright.
    let (ok, _, err) = run(
        root,
        &[
            "result", "E001",
            "--classification", "DEGENERATE",
            "--mechanism", "UNEXERCISED",
            "--hypothesis-status", "REFUTED",
            "--observation", "n/a",
            "--interpretation", "n/a",
        ],
    );
    assert!(!ok);
    assert!(err.contains("REFUTED"), "expected mechanism/refuted conflict, got: {err}");

    // The correct, honest classification for a degenerate/unexercised run.
    let (ok, out, err) = run(
        root,
        &[
            "result", "E001",
            "--classification", "DEGENERATE",
            "--mechanism", "UNEXERCISED",
            "--hypothesis-status", "UNTESTED",
            "--observation", "1 component x 286 rows, no decomposition branch taken",
            "--interpretation", "mechanism never exercised; no conclusion about H1 is possible",
        ],
    );
    assert!(ok, "result failed: {err}");
    assert!(out.contains("RESULT_RECORDED"));

    let (ok, out, err) = run(root, &["review-result", "E001", "--reviewer", "reviewer@example.com", "--independent", "--approve"]);
    assert!(ok, "review-result failed: {err}");
    assert!(out.contains("RESULT_REVIEWED"));

    let (ok, out, err) = run(root, &["commit-artifact", "E001"]);
    assert!(ok, "commit-artifact failed: {err}");
    assert!(out.contains("ARTIFACT_COMMITTED"));

    // The artifact really is committed to git, separately from the sidecar/board.
    let (ok, log, _) = run(root, &["--version"]); // sanity: binary still runs
    assert!(ok);
    let git_log = Command::new("git")
        .current_dir(root)
        .args(["log", "--oneline"])
        .output()
        .unwrap();
    let git_log = String::from_utf8_lossy(&git_log.stdout);
    assert!(git_log.contains("evidence(E001): commit raw artifact"), "git log: {git_log}, --version output: {log}");

    let (ok, out, err) = run(
        root,
        &[
            "close", "E001",
            "--status", "INCONCLUSIVE",
            "--established", "the pipeline runs end to end",
            "--not-established", "whether decomposition improves retrieval",
            "--remaining-questions", "needs a run where the decomposition branch actually fires",
        ],
    );
    assert!(ok, "close failed: {err}");
    assert!(out.contains("CLOSURE_RECORDED"));

    let (ok, out, err) = run(root, &["review-closure", "E001", "--reviewer", "reviewer@example.com", "--independent", "--approve"]);
    assert!(ok, "review-closure failed: {err}");
    assert!(out.contains("CLOSURE_REVIEWED"));

    let (ok, out, err) = run(root, &["gate", "E001"]);
    assert!(ok, "gate failed: {err}");
    assert!(out.contains("HYPOTHESIS_GATE") || out.contains("Decision"));

    // status --json reflects the final, honest state.
    let (ok, out, err) = run(root, &["status", "--json"]);
    assert!(ok, "status failed: {err}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["state"], "HYPOTHESIS_GATE");
    assert_eq!(value["result"]["classification"], "DEGENERATE");
    assert_eq!(value["result"]["mechanism"], "UNEXERCISED");
    assert_eq!(value["result"]["hypothesis_status"], "UNTESTED");

    // BOARD.md reflects the same, human-readably.
    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    assert!(board.contains("HYPOTHESIS_GATE"));
    assert!(board.contains("DEGENERATE"));
    assert!(board.contains("UNTESTED"));
}

#[test]
fn cannot_skip_states() {
    let dir = setup_project();
    let root = dir.path();
    run(root, &["init"]);
    run(root, &["new", "H2"]);

    let evidence_dir = root.join("evidence/E001/raw");
    fs::create_dir_all(&evidence_dir).unwrap();
    fs::write(evidence_dir.join("data.json"), b"[]").unwrap();
    let (ok, _, _) = run(root, &["verify", "E001", "evidence/E001/raw/data.json"]);
    assert!(ok);

    // Cannot jump straight from RAW_VERIFIED to close.
    let (ok, _, err) = run(
        root,
        &[
            "close", "E001",
            "--status", "INCONCLUSIVE",
            "--established", "x",
            "--not-established", "y",
            "--remaining-questions", "z",
        ],
    );
    assert!(!ok);
    assert!(err.contains("illegal transition"));
}

#[test]
fn artifact_hash_immutability_blocks_commit_after_edit() {
    let dir = setup_project();
    let root = dir.path();
    run(root, &["init"]);
    run(root, &["new", "H3"]);

    let evidence_dir = root.join("evidence/E001/raw");
    fs::create_dir_all(&evidence_dir).unwrap();
    let path = evidence_dir.join("data.json");
    fs::write(&path, b"[1,2,3]").unwrap();
    run(root, &["verify", "E001", "evidence/E001/raw/data.json"]);
    run(
        root,
        &[
            "result", "E001",
            "--classification", "CONCLUSIVE",
            "--mechanism", "EXERCISED",
            "--hypothesis-status", "SUPPORTED",
            "--observation", "ok",
            "--interpretation", "ok",
        ],
    );
    run(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);

    // Someone edits the artifact after review but before commit.
    fs::write(&path, b"[1,2,3,4]").unwrap();

    let (ok, _, err) = run(root, &["commit-artifact", "E001"]);
    assert!(!ok);
    assert!(err.contains("changed since verification"), "expected hash mismatch error, got: {err}");
}

/// A self-review must be distinguishable from an independent one, on the
/// board and in the sidecar, but must not block the transition.
#[test]
fn self_review_is_recorded_distinctly_from_independent_review() {
    let dir = setup_project();
    let root = dir.path();
    run(root, &["init"]);
    run(root, &["new", "H4"]);

    let evidence_dir = root.join("evidence/E001/raw");
    fs::create_dir_all(&evidence_dir).unwrap();
    fs::write(evidence_dir.join("data.json"), b"[1,2,3]").unwrap();
    run(root, &["verify", "E001", "evidence/E001/raw/data.json"]);
    run(
        root,
        &[
            "result", "E001",
            "--classification", "CONCLUSIVE",
            "--mechanism", "EXERCISED",
            "--hypothesis-status", "SUPPORTED",
            "--observation", "ok",
            "--interpretation", "ok",
        ],
    );

    let (ok, out, err) = run(root, &["review-result", "E001", "--reviewer", "me@example.com", "--self", "--approve"]);
    assert!(ok, "review-result --self failed: {err}");
    assert!(out.contains("RESULT_REVIEWED"));

    let (ok, out, err) = run(root, &["status", "--json"]);
    assert!(ok, "status failed: {err}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["result"]["review_kind"], "SELF");

    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    assert!(board.contains("SELF-REVIEWED"), "board should surface self-review distinctly:\n{board}");

    // With --independent, the same command records an independent review.
    run(root, &["commit-artifact", "E001"]);
    run(
        root,
        &[
            "close", "E001",
            "--status", "CONFIRMED",
            "--established", "x",
            "--not-established", "y",
            "--remaining-questions", "z",
        ],
    );
    let (ok, out, err) = run(root, &["review-closure", "E001", "--reviewer", "someone-else@example.com", "--independent", "--approve"]);
    assert!(ok, "review-closure failed: {err}");
    assert!(out.contains("CLOSURE_REVIEWED"));

    let (ok, out, err) = run(root, &["status", "--json"]);
    assert!(ok, "status failed: {err}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["closure"]["review_kind"], "INDEPENDENT");

    let (ok, out, err) = run(root, &["gate", "E001", "--json"]);
    assert!(ok, "gate failed: {err}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["result_review_kind"], "SELF");
    assert_eq!(value["closure_review_kind"], "INDEPENDENT");
}

/// --notes must land in its own field/board section, not get appended into
/// interpretation or remaining_questions prose.
#[test]
fn review_notes_get_their_own_section_not_appended_to_prose() {
    let dir = setup_project();
    let root = dir.path();
    run(root, &["init"]);
    run(root, &["new", "H5"]);

    let evidence_dir = root.join("evidence/E001/raw");
    fs::create_dir_all(&evidence_dir).unwrap();
    fs::write(evidence_dir.join("data.json"), b"[1,2,3]").unwrap();
    run(root, &["verify", "E001", "evidence/E001/raw/data.json"]);
    run(
        root,
        &[
            "result", "E001",
            "--classification", "CONCLUSIVE",
            "--mechanism", "EXERCISED",
            "--hypothesis-status", "SUPPORTED",
            "--observation", "obs-marker",
            "--interpretation", "interp-marker",
        ],
    );
    run(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--notes", "NOTES-MARKER", "--approve"]);

    let (ok, out, err) = run(root, &["status", "--json"]);
    assert!(ok, "status failed: {err}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(value["result"]["review_notes"], "NOTES-MARKER");
    assert_eq!(value["result"]["interpretation"], "interp-marker", "notes must not be appended to interpretation");

    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    assert!(board.contains("### Review Notes"), "board should have a dedicated notes section:\n{board}");
    assert!(board.contains("NOTES-MARKER"));
    // The interpretation section itself must be exactly the marker, with no
    // "Review notes:" text appended after it.
    let interp_start = board.find("### Interpretation\n\n").unwrap() + "### Interpretation\n\n".len();
    let interp_section = &board[interp_start..];
    let interp_end = interp_section.find("\n\n").unwrap_or(interp_section.len());
    assert_eq!(&interp_section[..interp_end], "interp-marker");
}

/// verify/commit-artifact accept a directory of related raw files as one
/// evidence bundle, hashing the whole set for immutability.
#[test]
fn verify_accepts_a_directory_as_an_evidence_bundle() {
    let dir = setup_project();
    let root = dir.path();
    run(root, &["init"]);
    run(root, &["new", "H6"]);

    let bundle = root.join("evidence/E001/raw");
    fs::create_dir_all(&bundle).unwrap();
    fs::write(bundle.join("a.txt"), b"aaa").unwrap();
    fs::write(bundle.join("b.txt"), b"bbb").unwrap();

    let (ok, out, err) = run(root, &["verify", "E001", "evidence/E001/raw"]);
    assert!(ok, "verify on a directory failed: {err}");
    assert!(out.contains("Files: 2"), "expected file count in bundle output:\n{out}");
    assert!(out.contains("bundle"), "expected terminus=bundle:\n{out}");

    run(
        root,
        &[
            "result", "E001",
            "--classification", "CONCLUSIVE",
            "--mechanism", "EXERCISED",
            "--hypothesis-status", "SUPPORTED",
            "--observation", "ok",
            "--interpretation", "ok",
        ],
    );
    run(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);

    let (ok, out, err) = run(root, &["commit-artifact", "E001"]);
    assert!(ok, "commit-artifact on a bundle failed: {err}");
    assert!(out.contains("ARTIFACT_COMMITTED"));

    let git_log = Command::new("git").current_dir(root).args(["show", "--stat", "HEAD"]).output().unwrap();
    let git_log = String::from_utf8_lossy(&git_log.stdout);
    assert!(git_log.contains("a.txt") && git_log.contains("b.txt"), "expected both bundle files in the commit:\n{git_log}");

    // Changing any one file in the bundle must be caught, same as a single artifact.
    let dir2 = setup_project();
    let root2 = dir2.path();
    run(root2, &["init"]);
    run(root2, &["new", "H7"]);
    let bundle2 = root2.join("evidence/E001/raw");
    fs::create_dir_all(&bundle2).unwrap();
    fs::write(bundle2.join("a.txt"), b"aaa").unwrap();
    run(root2, &["verify", "E001", "evidence/E001/raw"]);
    run(
        root2,
        &[
            "result", "E001",
            "--classification", "CONCLUSIVE",
            "--mechanism", "EXERCISED",
            "--hypothesis-status", "SUPPORTED",
            "--observation", "ok",
            "--interpretation", "ok",
        ],
    );
    run(root2, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);
    fs::write(bundle2.join("a.txt"), b"tampered").unwrap();
    let (ok, _, err) = run(root2, &["commit-artifact", "E001"]);
    assert!(!ok, "commit-artifact should reject a tampered bundle file");
    assert!(err.contains("changed since verification"));
}

/// --local pins the artifact's hash without writing it into the subject
/// repo's git history.
#[test]
fn commit_artifact_local_does_not_touch_git_history() {
    let dir = setup_project();
    let root = dir.path();
    run(root, &["init"]);
    run(root, &["new", "H8"]);

    let evidence_dir = root.join("evidence/E001/raw");
    fs::create_dir_all(&evidence_dir).unwrap();
    fs::write(evidence_dir.join("data.json"), b"[1,2,3]").unwrap();
    run(root, &["verify", "E001", "evidence/E001/raw/data.json"]);
    run(
        root,
        &[
            "result", "E001",
            "--classification", "CONCLUSIVE",
            "--mechanism", "EXERCISED",
            "--hypothesis-status", "SUPPORTED",
            "--observation", "ok",
            "--interpretation", "ok",
        ],
    );
    run(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);

    let before = Command::new("git").current_dir(root).args(["rev-parse", "HEAD"]).output().unwrap();
    let before = String::from_utf8_lossy(&before.stdout).trim().to_string();

    let (ok, out, err) = run(root, &["commit-artifact", "E001", "--local"]);
    assert!(ok, "commit-artifact --local failed: {err}");
    assert!(out.contains("ARTIFACT_COMMITTED"));
    assert!(out.contains("not committed to git"), "expected explicit local-only message:\n{out}");

    let after = Command::new("git").current_dir(root).args(["rev-parse", "HEAD"]).output().unwrap();
    let after = String::from_utf8_lossy(&after.stdout).trim().to_string();
    assert_eq!(before, after, "HEAD must not move on --local commit-artifact");

    let (ok, out, err) = run(root, &["status", "--json"]);
    assert!(ok, "status failed: {err}");
    let value: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(value["artifact"]["commit_sha"].is_null(), "commit_sha should be absent/null for a local artifact");

    // The rest of the lifecycle proceeds normally from here.
    let (ok, _, err) = run(
        root,
        &[
            "close", "E001",
            "--status", "CONFIRMED",
            "--established", "x",
            "--not-established", "y",
            "--remaining-questions", "z",
        ],
    );
    assert!(ok, "close after --local commit failed: {err}");
}

const RESULT_OK: &[&str] = &[
    "result", "E001",
    "--classification", "CONCLUSIVE",
    "--mechanism", "EXERCISED",
    "--hypothesis-status", "SUPPORTED",
    "--observation", "p95 fell from 210ms to 90ms",
    "--interpretation", "the cache is what changed",
];

/// `args` with the value after `flag` replaced.
fn with<'a>(args: &[&'a str], flag: &str, value: &'a str) -> Vec<&'a str> {
    let mut args = args.to_vec();
    let i = args.iter().position(|a| *a == flag).unwrap();
    args[i + 1] = value;
    args
}

fn ok(dir: &Path, args: &[&str]) -> String {
    let (ok, out, err) = run(dir, args);
    assert!(ok, "{args:?} should succeed, got: {err}");
    out
}

fn refused(dir: &Path, args: &[&str]) -> String {
    let before = snapshot(dir);
    let (ok, out, err) = run(dir, args);
    assert!(!ok, "{args:?} should be refused, got: {out}");
    assert_eq!(before, snapshot(dir), "a refused command must not change any record");
    err
}

fn snapshot(dir: &Path) -> Vec<(std::path::PathBuf, String)> {
    let mut files = vec![dir.join("BOARD.md"), dir.join(".evidence-loop/current")];
    if let Ok(entries) = fs::read_dir(dir.join(".evidence-loop/experiments")) {
        files.extend(entries.map(|e| e.unwrap().path()));
    }
    files.sort();
    files.into_iter().map(|p| (p.clone(), fs::read_to_string(p).unwrap_or_default())).collect()
}

/// A project with E001 open and one real artifact verified.
fn verified_project() -> tempfile::TempDir {
    let dir = setup_project();
    fs::write(dir.path().join("raw.json"), b"[1,2,3]").unwrap();
    ok(dir.path(), &["init"]);
    ok(dir.path(), &["new", "caching makes the API faster"]);
    ok(dir.path(), &["verify", "E001", "raw.json"]);
    dir
}

const CLOSE_OK: &[&str] = &[
    "close", "E001",
    "--status", "CONFIRMED",
    "--established", "x",
    "--not-established", "y",
    "--remaining-questions", "z",
];

fn walk_to_gate(root: &Path) {
    ok(root, RESULT_OK);
    ok(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);
    ok(root, &["commit-artifact", "E001"]);
    ok(root, CLOSE_OK);
    ok(root, &["review-closure", "E001", "--reviewer", "r", "--self", "--approve"]);
}

#[test]
fn verify_refuses_empty_evidence() {
    let dir = setup_project();
    let root = dir.path();
    ok(root, &["init"]);
    ok(root, &["new", "H"]);

    fs::write(root.join("empty.txt"), b"").unwrap();
    fs::write(root.join("blank.txt"), b" \n\t\n").unwrap();
    fs::create_dir(root.join("bundle")).unwrap();
    for path in ["empty.txt", "blank.txt", "bundle"] {
        let err = refused(root, &["verify", "E001", path]);
        assert!(err.contains("artifact is empty"), "{path}: {err}");
    }
    fs::write(root.join("bundle/stderr.log"), b"").unwrap();
    refused(root, &["verify", "E001", "bundle"]);

    // An empty log next to real output is legitimate evidence.
    fs::write(root.join("bundle/stdout.log"), b"200 OK").unwrap();
    ok(root, &["verify", "E001", "bundle"]);
}

#[test]
fn blank_text_and_unnamed_reviewers_are_refused() {
    let dir = setup_project();
    ok(dir.path(), &["init"]);
    assert!(refused(dir.path(), &["new", " "]).contains("must not be blank"));

    let dir = verified_project();
    let root = dir.path();
    for flag in ["--observation", "--interpretation"] {
        assert!(refused(root, &with(RESULT_OK, flag, "  ")).contains("must not be blank"));
    }
    ok(root, RESULT_OK);
    assert!(refused(root, &["review-result", "E001", "--reviewer", "", "--independent", "--approve"]).contains("must not be blank"));
    ok(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);
    ok(root, &["commit-artifact", "E001"]);
    for flag in ["--established", "--not-established", "--remaining-questions"] {
        assert!(refused(root, &with(CLOSE_OK, flag, "")).contains("must not be blank"));
    }
    ok(root, CLOSE_OK);
    refused(root, &["review-closure", "E001", "--reviewer", " ", "--self", "--approve"]);
}

#[test]
fn a_mechanism_that_never_ran_cannot_support_a_hypothesis() {
    let dir = verified_project();
    let root = dir.path();
    let args = with(RESULT_OK, "--mechanism", "UNEXERCISED");
    assert!(refused(root, &args).contains("requires hypothesis_status UNTESTED"));

    // The degenerate override does not reach this rule.
    let mut args = with(&args, "--classification", "DEGENERATE");
    args.extend(["--override-flag", "--override-reason", "because"]);
    assert!(refused(root, &args).contains("requires hypothesis_status UNTESTED"));
}

#[test]
fn closure_cannot_contradict_the_result() {
    let dir = verified_project();
    let root = dir.path();
    ok(root, RESULT_OK);
    ok(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);
    ok(root, &["commit-artifact", "E001"]);

    let err = refused(root, &with(CLOSE_OK, "--status", "REFUTED"));
    assert!(err.contains("contradicts the recorded result"), "{err}");
    assert!(err.contains("CONFIRMED, INCONCLUSIVE"), "should list what is allowed: {err}");
    ok(root, &with(CLOSE_OK, "--status", "INCONCLUSIVE"));
}

/// Records written by an older version never met today's rules. The gate has
/// to catch them itself instead of printing YES because the state got there.
#[test]
fn gate_rechecks_records_it_did_not_validate() {
    let dir = verified_project();
    let root = dir.path();
    walk_to_gate(root);

    let path = root.join(".evidence-loop/experiments/E001.yml");
    let good = fs::read_to_string(&path).unwrap();
    for (from, to, expected) in [
        ("mechanism: EXERCISED", "mechanism: UNEXERCISED", "requires hypothesis_status UNTESTED"),
        ("observation: p95 fell from 210ms to 90ms", "observation: ''", "blank observation"),
        ("status: CONFIRMED", "status: REFUTED", "contradicts the recorded result"),
        ("reviewer: r", "reviewer: ''", "no named reviewer"),
    ] {
        assert!(good.contains(from), "fixture drifted: {from}");
        fs::write(&path, good.replace(from, to)).unwrap();
        let err = refused(root, &["gate", "E001"]);
        assert!(err.contains(expected), "{to}: {err}");
        assert!(err.contains("evidence-loop abandon E001"), "must offer a way out: {err}");
    }

    fs::write(&path, &good).unwrap();
    fs::write(root.join("raw.json"), b"").unwrap();
    assert!(refused(root, &["gate", "E001"]).contains("raw artifact is empty"));

    fs::write(root.join("raw.json"), b"[1,2,3]").unwrap();
    ok(root, &["gate", "E001"]);
}

#[test]
fn a_review_must_say_which_kind_it_is() {
    let dir = verified_project();
    let root = dir.path();
    ok(root, RESULT_OK);
    let err = refused(root, &["review-result", "E001", "--reviewer", "r", "--approve"]);
    assert!(err.contains("--independent") && err.contains("--self"), "{err}");
    refused(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--self", "--approve"]);

    ok(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);
    ok(root, &["commit-artifact", "E001"]);
    ok(root, CLOSE_OK);
    refused(root, &["review-closure", "E001", "--reviewer", "r", "--approve"]);
    ok(root, &["review-closure", "E001", "--reviewer", "r", "--self", "--approve"]);

    // Independence is shown as a claim, on the board and at the gate.
    let gate = ok(root, &["gate", "E001"]);
    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    for text in [&gate, &board] {
        assert!(text.contains("INDEPENDENT (claimed, not checked by evidence-loop)"), "{text}");
        assert!(text.contains("SELF-REVIEWED"), "{text}");
    }
}

#[test]
fn new_is_refused_while_an_experiment_is_open() {
    let dir = verified_project();
    let root = dir.path();
    let err = refused(root, &["new", "something shinier"]);
    assert!(err.contains("E001 (RAW_VERIFIED): caching makes the API faster"), "{err}");
    assert!(err.contains("evidence-loop next E001") && err.contains("evidence-loop abandon E001"), "{err}");

    walk_to_gate(root);
    refused(root, &["new", "still one step short"]);
    ok(root, &["gate", "E001"]);
    assert!(ok(root, &["new", "next question"]).contains("E002"));
}

#[test]
fn abandon_sets_an_experiment_aside_on_the_record() {
    let dir = verified_project();
    let root = dir.path();
    refused(root, &["abandon", "E001"]);
    refused(root, &["abandon", "E001", "--reason", " "]);
    ok(root, &["abandon", "E001", "--reason", "staging was down"]);

    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    assert!(board.contains("Experiment abandoned: staging was down"), "{board}");
    assert!(board.contains("RAW_VERIFIED -> ABANDONED (`abandon`)"), "{board}");
    let next: serde_json::Value = serde_json::from_str(&ok(root, &["next", "--json"])).unwrap();
    assert_eq!(next["state"], "ABANDONED");
    assert!(next["next_command"].is_null() && next["command_line"].is_null());

    // Terminal: no way back in, no way to the gate.
    refused(root, RESULT_OK);
    refused(root, &["gate", "E001"]);
    refused(root, &["abandon", "E001", "--reason", "again"]);
    assert!(ok(root, &["new", "try again"]).contains("E002"));
}

/// Older versions let several experiments pile up. All of them are named,
/// and clearing an old one leaves the board on the current one.
#[test]
fn leftover_open_experiments_are_all_reported() {
    let dir = verified_project();
    let root = dir.path();
    let experiments = root.join(".evidence-loop/experiments");
    let e1 = fs::read_to_string(experiments.join("E001.yml")).unwrap();
    fs::write(experiments.join("E002.yml"), e1.replace("id: E001", "id: E002")).unwrap();

    let err = refused(root, &["new", "H"]);
    assert!(err.contains("E001 (") && err.contains("E002 ("), "{err}");

    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    ok(root, &["abandon", "E002", "--reason", "leftover"]);
    assert_eq!(board, fs::read_to_string(root.join("BOARD.md")).unwrap());
    let err = refused(root, &["new", "H"]);
    assert!(!err.contains("E002"), "{err}");
}

#[test]
fn errors_and_help_say_what_would_work() {
    let dir = verified_project();
    let root = dir.path();
    let help = ok(root, &["result", "--help"]);
    for value in ["DEGENERATE", "UNEXERCISED", "UNTESTED"] {
        assert!(help.contains(value), "help should list {value}:\n{help}");
    }
    assert!(ok(root, &["close", "--help"]).contains("INCONCLUSIVE"));
    let err = refused(root, &with(RESULT_OK, "--classification", "great"));
    assert!(err.contains("CONCLUSIVE, INCONCLUSIVE, DEGENERATE"), "{err}");

    // Follow the override error to the letter: the flags it names must work.
    let mut args = with(RESULT_OK, "--classification", "DEGENERATE");
    let err = refused(root, &args);
    assert!(err.contains("--override-flag plus --override-reason"), "{err}");
    args.extend(["--override-flag", "--override-reason", "checked by hand"]);
    // Values stay case-insensitive, as before.
    ok(root, &with(&args, "--mechanism", "exercised"));
}

/// Walks the whole lifecycle by running exactly what `next` prints, with
/// only the placeholders filled in.
#[test]
fn next_prints_a_command_that_runs() {
    let dir = setup_project();
    let root = dir.path();
    fs::write(root.join("raw.json"), b"[1]").unwrap();
    ok(root, &["init"]);
    ok(root, &["new", "H"]);

    for _ in 0..7 {
        let next: serde_json::Value = serde_json::from_str(&ok(root, &["next", "--json"])).unwrap();
        let line = next["command_line"].as_str().unwrap().to_string();
        assert!(ok(root, &["next"]).contains(&line), "text and JSON output must agree");
        let mut args = Vec::new();
        let mut rest = line.strip_prefix("evidence-loop ").unwrap();
        while !rest.is_empty() {
            let (word, tail) = match rest.strip_prefix('"') {
                Some(quoted) => quoted.split_once('"').unwrap(),
                None => rest.split_once(' ').unwrap_or((rest, "")),
            };
            args.push(match word {
                "<path-to-raw-evidence>" => "raw.json",
                // Of a choice, take the first; anything else is free text.
                w if w.starts_with('<') && w.contains('|') => w[1..].split('|').next().unwrap(),
                w => w,
            });
            rest = tail.trim_start();
        }
        ok(root, &args);
    }
    assert!(ok(root, &["next"]).contains("HYPOTHESIS_GATE"));
}

/// The case that motivated rejection: the evidence says one thing, the
/// result says the opposite, and the reviewer notices.
#[test]
fn a_rejected_result_goes_back_and_stays_on_record() {
    let dir = verified_project();
    let root = dir.path();
    ok(root, &with(RESULT_OK, "--hypothesis-status", "REFUTED"));
    let why = "p95 fell,\n## so this supports it";
    let out = ok(root, &["review-result", "E001", "--reviewer", "bob", "--independent", "--reject", why]);
    assert!(out.contains("rejected -> state RAW_VERIFIED"), "{out}");

    // Whoever picks this up next is told what to fix.
    let next: serde_json::Value = serde_json::from_str(&ok(root, &["next", "--json"])).unwrap();
    assert_eq!(next["next_command"], "result");
    assert_eq!(next["rejected_because"], why);
    assert!(ok(root, &["next"]).contains("REJECTED IN REVIEW"));

    // A rejected result cannot be carried forward.
    refused(root, &["commit-artifact", "E001"]);

    walk_to_gate(root);
    let gate = ok(root, &["gate", "E001"]);
    assert!(gate.contains("1 result(s), 0 closure(s)"), "{gate}");

    let status: serde_json::Value = serde_json::from_str(&ok(root, &["status", "--json"])).unwrap();
    assert_eq!(status["result"]["hypothesis_status"], "SUPPORTED");
    assert_eq!(status["rejected_results"][0]["hypothesis_status"], "REFUTED");
    assert_eq!(status["rejected_results"][0]["reviewer"], "bob");
    let board = fs::read_to_string(root.join("BOARD.md")).unwrap();
    assert!(board.contains("- REFUTED (CONCLUSIVE), rejected by INDEPENDENT"), "{board}");
    assert!(board.contains("bob: p95 fell, ## so this supports it\n"), "reason must stay on one line: {board}");
    assert!(board.contains("RESULT_RECORDED -> RAW_VERIFIED (`review-result --reject`)"), "{board}");
}

#[test]
fn a_rejected_closure_reopens_only_the_closure() {
    let dir = verified_project();
    let root = dir.path();
    ok(root, RESULT_OK);
    ok(root, &["review-result", "E001", "--reviewer", "r", "--independent", "--approve"]);
    ok(root, &["commit-artifact", "E001"]);
    for why in ["overclaims", "still overclaims"] {
        ok(root, CLOSE_OK);
        let out = ok(root, &["review-closure", "E001", "--reviewer", "r", "--self", "--reject", why]);
        assert!(out.contains("rejected -> state ARTIFACT_COMMITTED"), "{out}");
        let next: serde_json::Value = serde_json::from_str(&ok(root, &["next", "--json"])).unwrap();
        assert_eq!(next["next_command"], "close");
        assert_eq!(next["rejected_because"], why);
    }
    ok(root, &with(CLOSE_OK, "--status", "INCONCLUSIVE"));
    ok(root, &["review-closure", "E001", "--reviewer", "r", "--self", "--approve"]);

    let next: serde_json::Value = serde_json::from_str(&ok(root, &["next", "--json"])).unwrap();
    assert!(next["rejected_because"].is_null(), "an approval settles earlier rejections");
    let gate: serde_json::Value = serde_json::from_str(&ok(root, &["gate", "E001", "--json"])).unwrap();
    assert_eq!(gate["rejected_results"], 0);
    assert_eq!(gate["rejected_closures"], 2);
}

#[test]
fn a_review_must_reach_a_verdict() {
    let dir = verified_project();
    let root = dir.path();
    ok(root, RESULT_OK);
    let review = ["review-result", "E001", "--reviewer", "r", "--independent"];
    let err = refused(root, &review);
    assert!(err.contains("--approve") && err.contains("--reject"), "{err}");
    refused(root, &[&review[..], &["--notes", "WRONG, reject this"]].concat());
    refused(root, &[&review[..], &["--approve", "--reject", "why"]].concat());
    refused(root, &[&review[..], &["--reject"]].concat());
    refused(root, &[&review[..], &["--reject", " "]].concat());

    ok(root, &[&review[..], &["--approve"]].concat());
    ok(root, &["commit-artifact", "E001"]);
    ok(root, CLOSE_OK);
    refused(root, &["review-closure", "E001", "--reviewer", "r", "--self"]);
}
