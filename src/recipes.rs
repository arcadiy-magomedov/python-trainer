use crate::catalog::Exercise;
use serde_json::{Value, json};

// The provider chooses only data. Prompt, Python and expected results are built locally.
pub const OFFLINE: [&str; 10] = [
    "reverse", "size", "first", "last", "unique", "index", "odd", "pairs", "repeat", "rank",
];
pub const EXTRA: [&str; 3] = ["tail", "middle", "alternate"];

// Each rule describes a new list, never an additional return from solve().
fn transform(mode: &str) -> (&'static str, &'static str, &'static str) {
    match mode {
        "reverse" => (
            "Reverse order",
            "Reverse the order of the list.",
            "seq[::-1]",
        ),
        "size" => (
            "Count items",
            "Replace the list with [n], where n is its length. An empty list becomes [0].",
            "[len(seq)]",
        ),
        "first" => (
            "First item only",
            "Keep the first item in a one-item list. If the list is empty, use [].",
            "seq[:1]",
        ),
        "last" => (
            "Last item only",
            "Keep the last item in a one-item list. If the list is empty, use [].",
            "seq[-1:]",
        ),
        "unique" => (
            "Remove duplicates",
            "Keep the first occurrence of each item and discard later copies. Preserve the original order.",
            "[v for i, v in enumerate(seq) if v not in seq[:i]]",
        ),
        "index" => (
            "Add indices",
            "Replace each item with [index, item]. Start at index 0 and keep the same order.",
            "[[i, v] for i, v in enumerate(seq)]",
        ),
        "odd" => (
            "Odd indices only",
            "Keep every other item starting with the second (indices 1, 3, 5, ...).",
            "seq[1::2]",
        ),
        "pairs" => (
            "Group in twos",
            "Group consecutive items into two-item lists. If one is left over, put it in a one-item list.",
            "[seq[i:i+2] for i in range(0, len(seq), 2)]",
        ),
        "repeat" => (
            "Two copies of each item",
            "Write each item twice in succession. For example, [1, 2] becomes [1, 1, 2, 2].",
            "[v for v in seq for _ in range(2)]",
        ),
        "rank" => (
            "Count items remaining",
            "Replace each item with [number of items after it, item]. Keep the order. The last item's count is 0.",
            "[[len(seq)-1-i, v] for i, v in enumerate(seq)]",
        ),
        "tail" => (
            "Skip the first item",
            "Remove the first item. With fewer than two items the result is [].",
            "seq[1:]",
        ),
        "middle" => (
            "Skip the first and last items",
            "Remove the first and last items. With fewer than three items the result is [].",
            "seq[1:-1]",
        ),
        "alternate" => (
            "Even indices first",
            "In one list, put items at even indices first, then items at odd indices. Start counting at 0 and keep the order within each group.",
            "seq[::2] + seq[1::2]",
        ),
        _ => unreachable!("only catalogued transformations are used"),
    }
}

pub fn operation_example(mode: &str) -> Option<String> {
    if !OFFLINE.contains(&mode) && !EXTRA.contains(&mode) {
        return None;
    }
    let input = [json!("a"), json!("b"), json!("a"), json!("c"), json!("d")];
    let result = expected(&input, mode);
    Some(format!("    {} -> {result}", json!(input)))
}

fn expected(seq: &[Value], mode: &str) -> Value {
    let n = seq.len();
    match mode {
        "reverse" => seq.iter().rev().cloned().collect(),
        "size" => json!([n]),
        "first" => seq.iter().take(1).cloned().collect(),
        "last" => seq.iter().rev().take(1).cloned().collect(),
        "unique" => seq
            .iter()
            .enumerate()
            .filter(|(i, v)| !seq[..*i].contains(v))
            .map(|(_, v)| v.clone())
            .collect(),
        "index" => seq.iter().enumerate().map(|(i, v)| json!([i, v])).collect(),
        "odd" => seq.iter().skip(1).step_by(2).cloned().collect(),
        "pairs" => seq.chunks(2).map(|chunk| json!(chunk)).collect(),
        "repeat" => seq.iter().flat_map(|x| [x.clone(), x.clone()]).collect(),
        "rank" => seq
            .iter()
            .enumerate()
            .map(|(i, v)| json!([n - 1 - i, v]))
            .collect(),
        "tail" => seq.iter().skip(1).cloned().collect(),
        "middle" => seq
            .iter()
            .skip(1)
            .take(n.saturating_sub(2))
            .cloned()
            .collect(),
        "alternate" => seq
            .iter()
            .step_by(2)
            .chain(seq.iter().skip(1).step_by(2))
            .cloned()
            .collect(),
        _ => unreachable!(),
    }
}

pub fn variant(base: &Exercise, mode: &str) -> Exercise {
    let mut item = base.clone();
    let d = &mut item.drill;
    let (label, instruction, expr) = transform(mode);
    d.id = format!("{}:{mode}", d.id);
    d.title = format!("{}: {label}", d.title);
    d.level = match mode {
        "reverse" | "size" | "first" | "tail" => 0,
        "last" | "unique" | "odd" | "middle" => 1,
        _ => 2,
    };
    let (output, solution) = match d.kind() {
        "api" => {
            for (requests, results) in &mut d.cases {
                let mut keys = std::collections::BTreeSet::new();
                for (req, res) in requests
                    .as_array()
                    .unwrap()
                    .iter()
                    .zip(results.as_array().unwrap())
                {
                    let key = req[1].as_str().unwrap().trim_start_matches("/items/");
                    if res[0] == 200 {
                        if req[0] == "PUT" {
                            keys.insert(key.to_string());
                        }
                        if req[0] == "DELETE" {
                            keys.remove(key);
                        }
                    }
                }
                let seq: Vec<_> = keys.into_iter().map(Value::String).collect();
                requests
                    .as_array_mut()
                    .unwrap()
                    .push(json!(["GET", "/report"]));
                results
                    .as_array_mut()
                    .unwrap()
                    .push(json!([200, expected(&seq, mode)]));
            }
            (
                format!("Add GET /report. Start with the list of keys currently in the store, sorted alphabetically. {instruction} Respond with 200 and the resulting JSON list.\n{}",d.output),
                d.solution.replace("    return app",&format!("    @app.get('/report')\n    def report():\n        seq = sorted(items)\n        return {expr}\n\n    return app"))
            )
        }
        "csv" => {
            for (_, out) in &mut d.cases {
                let rows = out.as_array_mut().unwrap();
                let result = expected(&rows[1..], mode);
                rows.truncate(1);
                rows.extend(
                    result
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| json!([v.to_string()])),
                );
            }
            let header = d.cases[0].1[0]
                .as_array()
                .unwrap()
                .iter()
                .map(|field| field.as_str().unwrap())
                .collect::<Vec<_>>()
                .join(",");
            (
                format!(
                    "Work on the list of data rows only. {instruction}\nWrite a UTF-8 CSV to target. Use the header {header}. Each item in the final list becomes one row with ONE field: the item encoded as compact JSON (no spaces after commas or colons)."
                ),
                format!(
                    "import json\n{}\n    with open(target, newline='', encoding='utf-8') as f:\n        header, *seq = csv.reader(f)\n    with open(target, 'w', newline='', encoding='utf-8') as f:\n        out = csv.writer(f)\n        out.writerow(header)\n        for value in {expr}:\n            out.writerow([json.dumps(value, separators=(',', ':'), ensure_ascii=False)])",
                    d.solution
                ),
            )
        }
        _ => {
            let dict = d.cases[0].1.is_object();
            let scalar = !dict && !d.cases[0].1.is_array();
            let sdk = d.adapter == "sdk";
            let mut solution = d.solution.replacen("def solve(", "def one(", 1);
            if scalar && !d.files {
                let cases = d.cases.clone();
                d.cases.clear();
                for i in 0..cases.len() {
                    let inputs: Vec<_> = cases
                        .iter()
                        .cycle()
                        .skip(i)
                        .take(i + 1)
                        .map(|p| p.0.clone())
                        .collect();
                    let outputs: Vec<_> = cases
                        .iter()
                        .cycle()
                        .skip(i)
                        .take(i + 1)
                        .map(|p| p.1.clone())
                        .collect();
                    d.cases.push((json!(inputs), expected(&outputs, mode)));
                }
                d.arg = "batch".into();
                d.prompt = "batch is a list of integer lists. For each inner list, scan left to right and take the first number you encounter twice, or None if nothing repeats. Collect one result per inner list, in order. Keep the None entries.".into();
                d.hint="Start with a new set for each inner list. Check whether a number is in that set before adding it.".into();
                solution.push_str("\n\ndef solve(batch):");
            } else if scalar {
                for (fixture, out) in &mut d.cases {
                    let mut paths: Vec<_> = fixture
                        .as_object()
                        .unwrap()
                        .keys()
                        .filter(|k| k.ends_with(".log"))
                        .map(|k| json!(k))
                        .collect();
                    paths.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
                    *out = json!([out, expected(&paths, mode)]);
                }
                if mode == "size" {
                    d.title = "Count error lines and log files".into();
                    d.prompt.push_str(" Count all .log files too, including empty files and files with no errors.");
                    d.output="Return [error_lines, [log_files]]. For three errors in one file plus one empty log, return [3, [2]].".into();
                    d.hint = "Count each matching file once before reading its lines. Count matching lines separately.".into();
                    d.solution = r#"from pathlib import Path

def solve(root):
    error_lines = log_files = 0
    for path in Path(root).rglob('*'):
        if not path.is_file() or path.suffix != '.log':
            continue
        log_files += 1
        with path.open(encoding='utf-8') as lines:
            error_lines += sum(line.startswith('ERROR ') for line in lines)
    return [error_lines, [log_files]]"#
                        .into();
                    d.why = "Count files in the outer loop and lines in the inner loop. The number of files does not depend on their contents, so no sorting or second traversal is needed.".into();
                    return item;
                }
                d.prompt.push_str(" Also list every .log file, including those with no errors. Sort the relative paths alphabetically and use '/' between folders.");
                d.output = format!(
                    "Apply this rule only to the paths: {instruction}\nReturn [total_error_lines, path_list]. The line count covers every .log file."
                );
                d.solution = format!(
                    "{solution}\n\ndef solve(root):\n    seq = sorted(p.relative_to(root).as_posix() for p in Path(root).rglob('*') if p.is_file() and p.suffix == '.log')\n    return [one(root), {expr}]"
                );
                return item;
            } else {
                for (_, out) in &mut d.cases {
                    if out.is_null() {
                        continue;
                    }
                    if dict {
                        let mut keys: Vec<_> =
                            out.as_object().unwrap().keys().map(|k| json!(k)).collect();
                        keys.sort_by(|a, b| a.as_str().cmp(&b.as_str()));
                        *out = json!([out, expected(&keys, mode)]);
                    } else {
                        *out = expected(out.as_array().unwrap(), mode);
                    }
                }
                solution.push_str(&format!(
                    "\n\ndef solve({}):\n    result = one({})",
                    d.arg, d.arg
                ));
                if sdk {
                    solution.push_str("\n    if result is None:\n        return None");
                }
            }
            let output = if dict && mode == "size" {
                "Return [dictionary, [number_of_keys]]. Count distinct keys in the final dictionary, not input records.".into()
            } else if dict {
                format!(
                    "Make a separate list of the dictionary's keys in alphabetical order. {instruction}\nReturn [dictionary, key_list]. Keep the dictionary unchanged."
                )
            } else if sdk {
                format!(
                    "On success, use the list of blob names. {instruction} Return the resulting list. If the retry also gets HTTP 503, return None instead."
                )
            } else {
                format!("{instruction} Return the resulting list.")
            };
            let convert = if dict {
                "sorted(result)"
            } else if scalar {
                "[one(x) for x in batch]"
            } else {
                "result"
            };
            let result = if dict {
                format!("[result, {expr}]")
            } else {
                expr.into()
            };
            (
                output,
                format!("{solution}\n    seq = {convert}\n    return {result}"),
            )
        }
    };
    d.output = output;
    d.solution = solution;
    item
}
