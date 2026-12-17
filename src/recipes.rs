use crate::catalog::Exercise;
use serde_json::{Value, json};

// The provider chooses only data. Prompt, Python and expected results are built locally.
pub const OFFLINE: [&str; 10] = [
    "reverse", "size", "first", "last", "unique", "index", "odd", "pairs", "repeat", "rank",
];
pub const EXTRA: [&str; 3] = ["tail", "middle", "alternate"];

fn transform(mode: &str) -> (&'static str, &'static str) {
    match mode {
        "reverse" => ("reverse the sequence", "seq[::-1]"),
        "size" => (
            "return a one-element list containing its length",
            "[len(seq)]",
        ),
        "first" => ("keep only the first element, or [] if empty", "seq[:1]"),
        "last" => ("keep only the last element, or [] if empty", "seq[-1:]"),
        "unique" => (
            "drop duplicates, keeping first occurrences",
            "[v for i, v in enumerate(seq) if v not in seq[:i]]",
        ),
        "index" => (
            "produce [zero-based index, value] pairs",
            "[[i, v] for i, v in enumerate(seq)]",
        ),
        "odd" => ("keep only odd zero-based positions", "seq[1::2]"),
        "pairs" => (
            "chunk into pairs, retaining a final singleton",
            "[seq[i:i+2] for i in range(0, len(seq), 2)]",
        ),
        "repeat" => (
            "duplicate each element next to itself",
            "[v for v in seq for _ in range(2)]",
        ),
        "rank" => (
            "produce [remaining count after this element, value] pairs",
            "[[len(seq)-1-i, v] for i, v in enumerate(seq)]",
        ),
        "tail" => ("discard the first element", "seq[1:]"),
        "middle" => ("drop both outer elements", "seq[1:-1]"),
        "alternate" => (
            "keep even positions followed by odd positions (zero-based)",
            "seq[::2] + seq[1::2]",
        ),
        _ => unreachable!("only catalogued transformations are used"),
    }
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
    let (instruction, expr) = transform(mode);
    d.id = format!("{}:{mode}", d.id);
    d.title = format!("{} / {mode}", d.title);
    d.level = match mode {
        "reverse" | "size" | "first" | "tail" => 0,
        "last" | "unique" | "odd" | "middle" => 1,
        _ => 2,
    };
    let (task, solution) = match d.kind() {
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
            (format!("Add GET /report: take sorted keys, {instruction} and return that list."),
             d.solution.replace("    return app",&format!("    @app.get('/report')\n    def report():\n        seq = sorted(items)\n        return {expr}\n\n    return app")))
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
            (
                format!(
                    "Keep the header. For data rows (lists of strings), {instruction}. Write each resulting element as a single CSV field containing compact JSON (no spaces after separators)."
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
            let (prepare, convert) = if dict {
                ("Take the sorted keys of the result", "sorted(result)")
            } else if scalar {
                (
                    "Collect the results for a batch of inputs in order",
                    "[one(x) for x in batch]",
                )
            } else {
                ("Take the resulting list", "result")
            };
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
                d.prompt.push_str(&format!(" Also take sorted relative .log file paths using /, {instruction}. Return [count, transformed paths]."));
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
            let suffix = if dict {
                "Return [dictionary, transformed keys]."
            } else if sdk {
                "Leave None unchanged."
            } else {
                "Return the transformed list."
            };
            let result = if dict {
                format!("[result, {expr}]")
            } else {
                expr.into()
            };
            (
                format!("{prepare}, then {instruction}. {suffix}"),
                format!("{solution}\n    seq = {convert}\n    return {result}"),
            )
        }
    };
    d.prompt = format!("{} {}", d.prompt, task);
    d.solution = solution;
    d.why
        .push_str(" Keep the core operation separate from formatting the final report.");
    item
}
