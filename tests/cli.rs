//! CLI-level tests: run the built binary so the argument plumbing in main.rs —
//! which the library tests cannot reach — is covered too.
//!
//! Author: David M. Anderson
//! Built with AI assistance (Claude, Anthropic)

use std::io::{Read, Write};
use std::process::{Command, Stdio};

const TABLE: &str = "id,name,qty\n007,Ann,5\n008,Bob,3\n";

fn run(args: &[&str]) -> (String, String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_xshape"))
        .args(args)
        .output()
        .expect("failed to run xshape");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn run_piped(args: &[&str], input: &str) -> (String, String, i32) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_xshape"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to run xshape");
    // A command that fails argument validation exits without reading stdin.
    if let Err(e) = child
        .stdin
        .take()
        .expect("no stdin")
        .write_all(input.as_bytes())
    {
        if e.kind() != std::io::ErrorKind::BrokenPipe {
            panic!("failed to write to xshape's stdin: {e}");
        }
    }
    let out = child.wait_with_output().expect("failed to wait for xshape");
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
        out.status.code().unwrap_or(-1),
    )
}

fn temp_file(name: &str, content: &[u8]) -> String {
    let path = format!("{}/{name}", env!("CARGO_TARGET_TMPDIR"));
    std::fs::write(&path, content).unwrap();
    path
}

#[test]
fn a_dash_reads_the_same_table_as_an_omitted_file() {
    let (dash, _, dash_code) = run_piped(&["transpose", "-"], TABLE);
    let (bare, _, bare_code) = run_piped(&["transpose"], TABLE);
    assert_eq!(dash_code, 0, "explicit `-` should succeed");
    assert_eq!(bare_code, 0);
    assert_eq!(dash, bare, "`-` and an omitted file must read alike");
    assert!(dash.starts_with("id,007,008"), "unexpected output: {dash}");
}

#[test]
fn in_place_over_stdin_is_refused_however_stdin_was_spelled() {
    for args in [vec!["transpose", "-", "-i"], vec!["transpose", "-i"]] {
        let (_, stderr, code) = run_piped(&args, TABLE);
        assert_eq!(code, 1, "{args:?} should fail");
        assert!(
            stderr.contains("needs a file argument"),
            "{args:?} gave: {stderr}"
        );
    }
}

#[test]
fn a_missing_file_is_bad_input_not_a_bad_invocation() {
    let (_, stderr, code) = run(&["transpose", "no/such/file.csv"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("no/such/file.csv"), "{stderr}");
}

#[test]
fn an_unknown_flag_is_a_bad_invocation() {
    let (_, _, code) = run(&["transpose", "--nope"]);
    assert_eq!(code, 2);
}

#[test]
fn help_states_the_exit_code_contract() {
    let (stdout, _, code) = run(&["--help"]);
    assert_eq!(code, 0);
    assert!(stdout.contains("Exit codes:"), "{stdout}");
}

/// The destination group is required and exclusive, and both failures are invocation errors
/// (exit 2) rather than input errors — clap rejects them before a file is ever opened.
#[test]
fn reorder_demands_exactly_one_destination() {
    let (_, stderr, code) = run_piped(&["reorder", "--cols", "[qty]"], TABLE);
    assert_eq!(code, 2);
    assert!(stderr.contains("required arguments"), "{stderr}");

    let (_, stderr, code) = run_piped(&["reorder", "--cols", "[qty]", "--first", "--last"], TABLE);
    assert_eq!(code, 2);
    assert!(stderr.contains("cannot be used with"), "{stderr}");
}

#[test]
fn reorder_moves_a_column_relative_to_another() {
    let (stdout, _, code) = run_piped(&["reorder", "--cols", "[qty]", "--before", "[name]"], TABLE);
    assert_eq!(code, 0);
    assert_eq!(stdout, "id,qty,name\n007,5,Ann\n008,3,Bob\n");
}

const TSV: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/tags.tsv");

#[test]
fn a_tsv_file_is_read_and_written_with_tabs() {
    let (stdout, stderr, code) = run(&["explode", "--col", "[tags]", "--sep", ";", TSV]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        stdout,
        "id\tname\ttags\n007\tAnn\ta\n007\tAnn\tb\n008\tBob\t\n"
    );
}

/// Piped input has no extension to detect a tab from, so it takes `-d '\t'`.
#[test]
fn piped_tsv_needs_the_tab_delimiter_named() {
    let tsv = std::fs::read_to_string(TSV).unwrap();
    let (_, stderr, code) = run_piped(&["explode", "--col", "[tags]", "--sep", ";"], &tsv);
    assert_eq!(code, 1);
    assert!(stderr.contains("pass -d '\\t'"), "{stderr}");

    let (stdout, _, code) = run_piped(
        &["explode", "-d", "\\t", "--col", "[tags]", "--sep", ";"],
        &tsv,
    );
    assert_eq!(code, 0);
    assert!(
        stdout.starts_with("id\tname\ttags\n007\tAnn\ta\n"),
        "{stdout}"
    );
}

#[test]
fn no_header_addresses_by_letter_and_emits_no_header() {
    let input = "007,Ann,a;b\n008,Bob,c\n";
    let (stdout, _, code) = run_piped(
        &["explode", "--no-header", "--col", "C", "--sep", ";"],
        input,
    );
    assert_eq!(code, 0);
    assert_eq!(stdout, "007,Ann,a\n007,Ann,b\n008,Bob,c\n");

    let (_, stderr, code) = run_piped(
        &["explode", "--no-header", "--col", "[tags]", "--sep", ";"],
        input,
    );
    assert_eq!(code, 1);
    assert!(stderr.contains("needs a header row"), "{stderr}");
}

#[test]
fn unpivot_without_a_header_is_refused() {
    let (_, stderr, code) = run_piped(
        &["unpivot", "--no-header", "--cols", "B:C", "--into", "k,v"],
        "007,Ann,a\n",
    );
    assert_eq!(code, 1);
    assert!(stderr.contains("unpivot needs a header row"), "{stderr}");
}

#[test]
fn in_place_rewrites_the_file_and_keeps_a_backup() {
    let path = temp_file("in_place.csv", TABLE.as_bytes());
    let (_, stderr, code) = run(&["reorder", "--cols", "[qty]", "--first", "-i.bak", &path]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "qty,id,name\n5,007,Ann\n3,008,Bob\n"
    );
    assert_eq!(
        std::fs::read_to_string(format!("{path}.bak")).unwrap(),
        TABLE
    );
    assert!(!std::path::Path::new(&format!("{path}.xshape-tmp")).exists());
}

/// Every refusal is raised before the first row is written, so a pipeline never receives half a
/// table and an in-place edit never touches the file.
#[test]
fn a_refusal_writes_nothing() {
    let input = "id,tags\n1,a\n2,a;b\n";
    let (stdout, stderr, code) = run_piped(
        &["split", "--col", "[tags]", "--sep", ";", "--into", "t"],
        input,
    );
    assert_eq!(code, 1);
    assert!(stderr.contains("row 3 splits into 2 pieces"), "{stderr}");
    assert_eq!(stdout, "");

    let path = temp_file("refused.csv", input.as_bytes());
    let (_, _, code) = run(&[
        "split", "--col", "[tags]", "--sep", ";", "--into", "t", "-i", &path,
    ]);
    assert_eq!(code, 1);
    assert_eq!(std::fs::read_to_string(&path).unwrap(), input);
}

/// The backup lands under a path that cannot exist, so the edit fails after the temporary file
/// has been written.
#[test]
fn a_failed_in_place_edit_keeps_the_file_and_removes_the_temporary() {
    let path = temp_file("failed_in_place.csv", TABLE.as_bytes());
    let (_, stderr, code) = run(&["transpose", "-i=/missing/backup", &path]);
    assert_eq!(code, 1);
    assert!(
        stderr.starts_with(&format!("xshape: {path}/missing/backup: ")),
        "{stderr}"
    );
    assert_eq!(std::fs::read_to_string(&path).unwrap(), TABLE);
    assert!(!std::path::Path::new(&format!("{path}.xshape-tmp")).exists());
}

#[test]
fn unpivot_then_pivot_restores_the_table() {
    let wide = "id,q1,q2\n007,5,6\n008,3,4\n";
    let (long, stderr, code) = run_piped(&["unpivot", "--cols", "B:C", "--into", "q,n"], wide);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(long, "id,q,n\n007,q1,5\n007,q2,6\n008,q1,3\n008,q2,4\n");

    let (stdout, stderr, code) = run_piped(
        &["pivot", "--names-from", "[q]", "--values-from", "[n]"],
        &long,
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, wide);
}

#[test]
fn merge_then_split_restores_the_table() {
    let (merged, stderr, code) = run_piped(
        &["merge", "--cols", "A:B", "--sep", "-", "--into", "key"],
        TABLE,
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(merged, "key,qty\n007-Ann,5\n008-Bob,3\n");

    let (stdout, stderr, code) = run_piped(
        &["split", "--col", "[key]", "--sep", "-", "--into", "id,name"],
        &merged,
    );
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, TABLE);
}

#[test]
fn reorder_moves_a_column_after_another_or_to_the_end() {
    let (stdout, _, code) = run_piped(&["reorder", "--cols", "[id]", "--after", "[name]"], TABLE);
    assert_eq!(code, 0);
    assert_eq!(stdout, "name,id,qty\nAnn,007,5\nBob,008,3\n");

    let (stdout, _, code) = run_piped(&["reorder", "--cols", "[id]", "--last"], TABLE);
    assert_eq!(code, 0);
    assert_eq!(stdout, "name,qty,id\nAnn,5,007\nBob,3,008\n");
}

#[test]
fn a_file_that_is_not_utf8_is_refused_with_a_conversion_hint() {
    let utf16: Vec<u8> = std::iter::once(0xFEFF)
        .chain(TABLE.encode_utf16())
        .flat_map(u16::to_le_bytes)
        .collect();
    let cases = [
        ("utf16.csv", utf16, "UTF-16", "iconv -f UTF-16LE"),
        (
            "latin1.csv",
            b"id,name\n1,Jos\xe9\n".to_vec(),
            "is not valid UTF-8",
            "iconv -f WINDOWS-1252",
        ),
    ];
    for (name, content, warning, hint) in cases {
        let path = temp_file(name, &content);
        let (stdout, stderr, code) = run(&["transpose", &path]);
        assert_eq!(code, 1, "{name}: {stderr}");
        assert_eq!(stdout, "", "{name}");
        assert!(stderr.contains(warning), "{name}: {stderr}");
        assert!(stderr.contains(hint), "{name}: {stderr}");
    }
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_first_column_name() {
    let path = temp_file("bom.csv", format!("\u{FEFF}{TABLE}").as_bytes());
    let (stdout, stderr, code) = run(&["reorder", "--cols", "[id]", "--last", &path]);
    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "name,qty,id\nAnn,5,007\nBob,3,008\n");
}

/// The table is far larger than a pipe buffer, so xshape is still writing when the reader leaves.
#[test]
fn a_reader_that_stops_early_is_not_an_error() {
    let table = format!("id,name,qty\n{}", "007,Ann,5\n".repeat(200_000));
    let path = temp_file("closed_pipe.csv", table.as_bytes());
    let mut child = Command::new(env!("CARGO_BIN_EXE_xshape"))
        .args(["reorder", "--cols", "[qty]", "--first", &path])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to run xshape");
    let mut start = [0; 11];
    let mut stdout = child.stdout.take().expect("no stdout");
    stdout.read_exact(&mut start).unwrap();
    drop(stdout);

    let out = child.wait_with_output().expect("failed to wait for xshape");
    assert_eq!(&start, b"qty,id,name");
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stderr), "");
}

#[test]
fn unpivot_into_takes_two_names() {
    for into in ["key", "key,", ",value"] {
        let (stdout, stderr, code) =
            run_piped(&["unpivot", "--cols", "B:C", "--into", into], TABLE);
        assert_eq!(code, 1, "{into:?}");
        assert_eq!(stdout, "", "{into:?}");
        assert!(
            stderr.contains("--into takes two comma-separated names"),
            "{into:?} gave: {stderr}"
        );
    }
}

#[test]
fn merge_of_a_single_column_is_refused() {
    let (stdout, stderr, code) = run_piped(
        &["merge", "--cols", "[id]", "--sep", "-", "--into", "key"],
        TABLE,
    );
    assert_eq!(code, 1);
    assert_eq!(stdout, "");
    assert!(
        stderr.contains("merge needs at least two columns"),
        "{stderr}"
    );
}

#[test]
fn pivot_needs_different_columns_for_names_and_values() {
    let (stdout, stderr, code) = run_piped(
        &["pivot", "--names-from", "[qty]", "--values-from", "C"],
        TABLE,
    );
    assert_eq!(code, 1);
    assert_eq!(stdout, "");
    assert!(stderr.contains("must be different columns"), "{stderr}");
}
