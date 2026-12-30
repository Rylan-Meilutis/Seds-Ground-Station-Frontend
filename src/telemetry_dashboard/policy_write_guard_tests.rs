//! Source guard: every store of a station action policy keeps ABORT enabled.
//!
//! It scans all of `src/` except test code. A policy reaches a
//! `Signal<ActionPolicyMsg>` only through `set_action_policy` (which calls
//! `keep_emergency_enabled` first). The global `ACTION_POLICY_SIGNAL` is
//! written only by the three known writers. The scan works on code with
//! comments and string contents removed and whitespace normalised, so rustfmt
//! wrapping, other variable names, `with_mut` and `.write()` are all caught.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

/// The known writers of the global, as (file, normalised statement, the code
/// that must run shortly before it in the same block).
const GLOBAL_WRITERS: [(&str, &str, &str); 3] = [
    (
        "telemetry_dashboard/dashboard_component.rs",
        "*ACTION_POLICY_SIGNAL.write()=snapshot;",
        "snapshot.keep_emergency_enabled();",
    ),
    (
        "telemetry_dashboard/boards/board_abort_readiness.rs",
        "*ACTION_POLICY_SIGNAL.write()=policy;",
        ".constrain_launch_policy(&mut policy);",
    ),
    (
        "telemetry_dashboard/mode/mode_live_view.rs",
        "*ACTION_POLICY_SIGNAL.write()=ActionPolicyMsg::default_locked();",
        "",
    ),
];
const HELPER: &str = "fn set_action_policy(signal:&mut Signal<ActionPolicyMsg>,mut next:ActionPolicyMsg){next.keep_emergency_enabled();set_signal_if_changed(signal,next);}";

fn ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Code with comments removed, string and char literal contents emptied and
/// whitespace normalised: one space only between two identifier characters.
fn normalise(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut code = String::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
            code.push(' ');
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            code.push(' ');
        } else if c == 'r'
            && matches!(next, Some('"') | Some('#'))
            && !code.chars().last().is_some_and(ident)
        {
            let mut j = i + 1;
            let mut hashes = 0;
            while chars.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if chars.get(j) != Some(&'"') {
                code.push(c);
                i += 1;
                continue;
            }
            j += 1;
            loop {
                if j >= chars.len() {
                    break;
                }
                if chars[j] == '"' && (0..hashes).all(|h| chars.get(j + 1 + h) == Some(&'#')) {
                    j += 1 + hashes;
                    break;
                }
                j += 1;
            }
            code.push_str("\"\"");
            i = j;
        } else if c == '"' {
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            code.push_str("\"\"");
        } else if c == '\'' && (chars.get(i + 2) == Some(&'\'') || next == Some('\\')) {
            i += 1;
            while i < chars.len() && chars[i] != '\'' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
            code.push_str("' '");
        } else {
            code.push(c);
            i += 1;
        }
    }
    let mut out = String::new();
    let mut gap = false;
    for c in code.chars() {
        if c.is_whitespace() {
            gap = true;
            continue;
        }
        if gap && ident(c) && out.chars().last().is_some_and(ident) {
            out.push(' ');
        }
        gap = false;
        out.push(c);
    }
    out
}

/// The end (exclusive) of the item starting at `from`: past its first `;`
/// or its balanced `{ ... }`, whichever comes first.
fn item_end(code: &str, from: usize) -> usize {
    let bytes = code.as_bytes();
    let mut i = from;
    while i < bytes.len() && bytes[i] != b';' && bytes[i] != b'{' {
        i += 1;
    }
    if i >= bytes.len() || bytes[i] == b';' {
        return (i + 1).min(bytes.len());
    }
    let mut depth = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    bytes.len()
}

/// Removes every item behind `marker` (an attribute or `fn name(`).
fn cut_items(mut code: String, marker: &str) -> String {
    while let Some(at) = code.find(marker) {
        let end = item_end(&code, at + marker.len());
        code.replace_range(at..end, "");
    }
    code
}

/// Production code of one file: test modules and test-only items removed.
fn production(source: &str) -> String {
    let code = normalise(source);
    let code = cut_items(code, "#[cfg(test)]");
    cut_items(code, "#[test]")
}

fn is_test_path(rel: &str) -> bool {
    rel.split('/').any(|part| {
        part == "tests"
            || part.ends_with("_tests")
            || part.ends_with("_tests.rs")
            || part == "tests.rs"
    })
}

fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if is_test_path(&rel) {
                continue;
            }
            if path.is_dir() {
                walk(&path, root, out);
            } else if rel.ends_with(".rs") {
                out.push((rel, fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out
}

/// The identifier that ends right before byte `end`.
fn ident_before(code: &str, end: usize) -> Option<&str> {
    let start = code[..end]
        .char_indices()
        .rev()
        .take_while(|(_, c)| ident(*c))
        .last()
        .map(|(i, _)| i)?;
    Some(&code[start..end])
}

/// Names that hold a `Signal<ActionPolicyMsg>` in this file: annotated
/// bindings, parameters and fields, `let` bindings of a new policy signal,
/// and (conservatively) every identifier containing `action_policy`.
fn policy_signal_names(code: &str) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let mut from = 0;
    while let Some(at) = code[from..].find("ActionPolicyMsg>") {
        let at = from + at;
        from = at + 1;
        let Some(open) = code[..at].rfind("Signal<") else {
            continue;
        };
        if !code[open + 7..at].chars().all(|c| ident(c) || c == ':') {
            continue;
        }
        // A `ReadSignal` / `ReadOnlySignal` cannot write.
        if code[..open].ends_with(ident) {
            continue;
        }
        // Skip a path such as `dioxus::prelude::`.
        let mut end = open;
        while code[..end].ends_with("::") {
            end -= 2;
            end -= ident_before(code, end).map_or(0, str::len);
        }
        let before = code[..end].trim_end_matches(' ');
        let before = before.strip_suffix("&mut").unwrap_or(before);
        let before = before.strip_suffix('&').unwrap_or(before);
        if let Some(colon) = before.strip_suffix(':')
            && let Some(name) = ident_before(colon, colon.len())
        {
            names.insert(name.to_owned());
        }
    }
    for ctor in [
        "=use_signal(",
        "=Signal::new(",
        "=use_signal(||",
        "=use_signal(move||",
    ] {
        let mut from = 0;
        while let Some(at) = code[from..].find(ctor) {
            let at = from + at;
            from = at + 1;
            let rest = &code[at + ctor.len()..];
            if rest
                .trim_start_matches("||")
                .trim_start_matches("move||")
                .starts_with("ActionPolicyMsg")
                && let Some(name) = ident_before(code, at)
            {
                names.insert(name.to_owned());
            }
        }
    }
    let mut word = String::new();
    for c in code.chars().chain([' ']) {
        if ident(c) {
            word.push(c);
        } else {
            if word.contains("action_policy") {
                names.insert(std::mem::take(&mut word));
            }
            word.clear();
        }
    }
    names
}

fn at_boundary(code: &str, at: usize) -> bool {
    !code[..at].chars().last().is_some_and(ident)
}

/// Raw writes of a policy signal in one file's production code, each as the
/// normalised text around it.
fn raw_writes(rel: &str, code: &str) -> Vec<String> {
    let names = policy_signal_names(code);
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = code[from..].find("set_signal_if_changed(") {
        let at = from + at;
        from = at + 1;
        if !at_boundary(code, at) {
            continue;
        }
        let arg_start = at + "set_signal_if_changed(".len();
        let arg_end = code[arg_start..]
            .find([',', ')'])
            .map_or(code.len(), |i| arg_start + i);
        let arg = code[arg_start..arg_end]
            .trim_start_matches("&mut ")
            .trim_start_matches('&')
            .trim();
        let base = arg.rsplit(['.', ':']).next().unwrap_or(arg);
        if names.contains(base) || arg.contains("ACTION_POLICY_SIGNAL") {
            found.push(format!("{rel}: {}", &code[at..arg_end.min(code.len())]));
        }
    }
    for name in names
        .iter()
        .map(String::as_str)
        .chain(["ACTION_POLICY_SIGNAL"])
    {
        for method in [".set(", ".set_", ".write", ".with_mut(", ".signal()"] {
            let needle = format!("{name}{method}");
            let mut from = 0;
            while let Some(at) = code[from..].find(&needle) {
                let at = from + at;
                from = at + 1;
                if !at_boundary(code, at) {
                    continue;
                }
                let end = item_end(code, at);
                let start = if code[..at].ends_with('*') {
                    at - 1
                } else {
                    at
                };
                found.push(format!("{rel}: {}", &code[start..end]));
            }
        }
    }
    found
}

/// The guard over the whole tree: raw writes outside the allowed writers.
fn violations(files: &[(String, String)]) -> (Vec<String>, usize, usize) {
    let mut bad = Vec::new();
    let mut globals = 0;
    let mut helper_calls = 0;
    for (rel, source) in files {
        let mut code = production(source);
        if rel == "telemetry_dashboard/runtime_pump.rs" {
            assert_eq!(
                code.matches(HELPER).count(),
                1,
                "set_action_policy keeps ABORT enabled: {HELPER}"
            );
            code = code.replace(HELPER, "");
            code = cut_items(code, "fn set_signal_if_changed<");
        }
        helper_calls += code.matches("set_action_policy(").count();
        for write in raw_writes(rel, &code) {
            let allowed = GLOBAL_WRITERS.iter().any(|(file, statement, before)| {
                write == format!("{rel}: {statement}")
                    && rel == file
                    && code.find(statement).is_some_and(|at| {
                        // The guard runs in the same block, at most a few
                        // statements before the write.
                        let mut start = at.saturating_sub(300);
                        while !code.is_char_boundary(start) {
                            start -= 1;
                        }
                        code[start..at].contains(before)
                    })
            });
            if allowed {
                globals += 1;
            } else {
                bad.push(write);
            }
        }
    }
    (bad, globals, helper_calls)
}

#[test]
fn every_policy_signal_write_in_src_goes_through_set_action_policy() {
    let files = sources();
    assert!(
        files
            .iter()
            .any(|(rel, _)| rel == "telemetry_dashboard/dashboard_component.rs")
    );
    let (bad, globals, helper_calls) = violations(&files);
    assert!(
        bad.is_empty(),
        "raw writes of a station policy:\n{}",
        bad.join("\n")
    );
    assert_eq!(
        globals,
        GLOBAL_WRITERS.len(),
        "the three known writers of ACTION_POLICY_SIGNAL"
    );
    // 8 writes of a station policy (seed, /ws ActionPolicy and BoardAbort,
    // batched pump, reconnect, mode switch, RRLS poll, post-send resync) and
    // the live-view reset to `default_locked` (mode_live_view.rs).
    assert_eq!(
        helper_calls, 9,
        "8 writes of a station policy and the reset"
    );
    let component = production(
        &files
            .iter()
            .find(|(rel, _)| rel == "telemetry_dashboard/dashboard_component.rs")
            .unwrap()
            .1,
    );
    assert_eq!(
        component
            .matches("set_action_policy(&mut action_policy,policy)")
            .count(),
        2,
        "the RRLS poll and the post-send resync use set_action_policy"
    );
}

#[test]
fn the_guard_catches_raw_writes_however_they_are_written() {
    let rel = "telemetry_dashboard/example.rs";
    let caught = |source: &str| !raw_writes(rel, &production(source)).is_empty();
    for source in [
        // rustfmt-wrapped raw store
        "fn f(mut action_policy: Signal<ActionPolicyMsg>, p: ActionPolicyMsg) {\n    set_signal_if_changed(\n        &mut action_policy,\n        p,\n    );\n}",
        // another name, known by its type
        "fn f(policy_view: &mut Signal<ActionPolicyMsg>, p: ActionPolicyMsg) { set_signal_if_changed(policy_view, p); }",
        "fn f(mut view: Signal<ActionPolicyMsg>, p: ActionPolicyMsg) { view.set(p); }",
        "fn f(mut view: Signal<ActionPolicyMsg>) { view.with_mut(|p| p.controls.clear()); }",
        "fn f(mut view: Signal<ActionPolicyMsg>, p: ActionPolicyMsg) { *view\n    .write() = p; }",
        "fn f() { let mut view = use_signal(ActionPolicyMsg::default_locked); view.set(ActionPolicyMsg::default_locked()); }",
        "fn f() { let mut view = use_signal(|| ActionPolicyMsg::default_locked()); view.set(ActionPolicyMsg::default_locked()); }",
        // the global, with or without a path, wrapped
        "fn f(p: ActionPolicyMsg) { *super::ACTION_POLICY_SIGNAL\n        .write() = p; }",
        "fn f(p: ActionPolicyMsg) { ACTION_POLICY_SIGNAL.with_mut(|x| *x = p); }",
        "fn f() { g(ACTION_POLICY_SIGNAL.signal()); }",
        "fn f(p: ActionPolicyMsg) { set_signal_if_changed(&mut ACTION_POLICY_SIGNAL.signal(), p); }",
    ] {
        assert!(caught(source), "not caught:\n{source}");
    }
    for source in [
        "fn f(mut action_policy: Signal<ActionPolicyMsg>, p: ActionPolicyMsg) { set_action_policy(&mut action_policy, p); }",
        "fn f(action_policy: Signal<ActionPolicyMsg>) -> bool { action_policy.read().key_enabled }",
        "// set_signal_if_changed(&mut action_policy, p);\nfn f() {}",
        "fn f() { let s = \"action_policy.set(p)\"; }",
        "#[cfg(test)]\nmod tests { fn f(mut action_policy: Signal<ActionPolicyMsg>, p: ActionPolicyMsg) { action_policy.set(p); } }",
        "fn f(mut other: Signal<u32>) { other.set(1); }",
    ] {
        assert!(!caught(source), "flagged wrongly:\n{source}");
    }
    // A known global writer moved away from its guard is refused.
    let moved = vec![(
        "telemetry_dashboard/mode/mode_live_view.rs".to_owned(),
        "fn f(p: ActionPolicyMsg) { *ACTION_POLICY_SIGNAL.write() = p; }".to_owned(),
    )];
    assert_eq!(violations(&moved).0.len(), 1);
}
