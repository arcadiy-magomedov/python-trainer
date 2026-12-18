use crate::catalog::Drill;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub struct Api {
    pub name: &'static str,
    drills: &'static [&'static str],
    pub example: &'static str,
}

macro_rules! api {
    ($name:literal, [$($drill:literal),+], $example:literal) => {
        Api { name: $name, drills: &[$($drill),+], example: $example }
    };
}

pub const APIS: &[Api] = &[
    api!(
        "collections.Counter",
        [
            "word-counts",
            "anagram",
            "isogram",
            "scrabble-score",
            "vote"
        ],
        "Count hashable values in one pass.\n    from collections import Counter\n    Counter('aba')  # Counter({'a': 2, 'b': 1})"
    ),
    api!(
        "collections.defaultdict",
        ["ledger", "word-counts", "csv-total", "gate", "anagram"],
        "Create missing values on first lookup.\n    from collections import defaultdict\n    visits = defaultdict(int)\n    visits['home'] += 1  # starts at zero"
    ),
    api!(
        "builtins.dict.get",
        [
            "ledger",
            "word-counts",
            "json-names",
            "csv-total",
            "vault",
            "fuel",
            "scrabble-score"
        ],
        "Supply a default without inserting the key.\n    {'x': 3}.get('y', 0)  # 0"
    ),
    api!(
        "builtins.str.partition",
        ["headers", "radio", "incident", "airtime"],
        "Split once and retain the separator.\n    'x=y=z'.partition('=')  # ('x', '=', 'y=z')"
    ),
    api!(
        "builtins.str.rpartition",
        ["domains", "airtime", "backups", "fragments"],
        "Split at the last separator.\n    'a.b.c'.rpartition('.')  # ('a.b', '.', 'c')"
    ),
    api!(
        "builtins.str.strip",
        ["clean-labels", "headers", "radio", "backstage", "vote"],
        "Remove outer whitespace without changing internal spaces.\n    ' a b '.strip()  # 'a b'"
    ),
    api!(
        "builtins.str.lower",
        [
            "clean-labels",
            "vote",
            "headers",
            "domains",
            "backstage",
            "anagram",
            "isogram",
            "pangram",
            "etl"
        ],
        "Return a lowercase copy.\n    'API'.lower()  # 'api'"
    ),
    api!(
        "builtins.dict.setdefault",
        ["pair", "crew", "incident"],
        "Insert only if a key is missing.\n    d = {'x': 1}\n    d.setdefault('x', 2)  # 1; d is unchanged"
    ),
    api!(
        "builtins.enumerate",
        ["pair", "test-max", "signal-gap", "isbn-verifier"],
        "Get positions and values together.\n    list(enumerate('ab'))  # [(0, 'a'), (1, 'b')]"
    ),
    api!(
        "builtins.set",
        [
            "first-repeat",
            "loop-route",
            "clones",
            "relay",
            "tickets",
            "isogram",
            "pangram",
            "sum-of-multiples",
            "manifests"
        ],
        "Keep distinct values for fast membership tests.\n    seen = set()\n    seen.add(3)\n    3 in seen  # True"
    ),
    api!(
        "json.loads",
        ["json-lines", "json-names", "patches", "vault"],
        "Decode a JSON string into a Python object.\n    import json\n    json.loads('[1, null]')  # [1, None]"
    ),
    api!(
        "pathlib.Path.rglob",
        ["text-paths", "log-errors", "clones", "beacon", "fragments"],
        "Find paths recursively, including directories.\n    from pathlib import Path\n    for p in Path('.').rglob('*.md'):\n        print(p.name)"
    ),
    api!(
        "pathlib.Path.open",
        ["log-errors", "clones", "fragments"],
        "Stream text from a path. The with block closes the file.\n    from pathlib import Path\n    with Path('notes.txt').open(encoding='utf-8') as f:\n        print(f.readline())"
    ),
    api!(
        "builtins.str.startswith",
        ["log-errors", "backstage"],
        "Test the exact prefix, including spaces.\n    'INFO ok'.startswith('INFO ')  # True"
    ),
    api!(
        "builtins.sorted",
        [
            "text-paths",
            "tasks",
            "csv-total",
            "crew",
            "relay",
            "fragments",
            "manifests"
        ],
        "Return a new list in sorted order.\n    sorted([4, 2, 3])  # [2, 3, 4]"
    ),
    api!(
        "csv.DictReader",
        ["csv-columns", "csv-total", "relay", "podium"],
        "Read CSV rows by header name.\n    import csv\n    rows = csv.DictReader(['city,year', 'Lima,2025'])\n    next(rows)['city']  # 'Lima'"
    ),
    api!(
        "csv.writer",
        ["csv-columns", "csv-total", "relay", "podium"],
        "Write a row with correct quoting.\n    import csv\n    with open('notes.csv', 'w', newline='') as f:\n        csv.writer(f).writerow(['a,b', 'c'])"
    ),
    api!(
        "itertools.groupby",
        ["runs", "frames", "streak"],
        "Group adjacent equal values. Consume each group in the loop.\n    from itertools import groupby\n    for key, group in groupby('aab'):\n        print(key, list(group))"
    ),
    api!(
        "urllib.parse.urlsplit",
        ["query", "origin", "signature"],
        "Extract URL components without a network call.\n    from urllib.parse import urlsplit\n    urlsplit('https://example.org/?x=1').query  # 'x=1'"
    ),
    api!(
        "urllib.parse.parse_qs",
        ["query", "signature"],
        "Decode query fields as lists.\n    from urllib.parse import parse_qs\n    parse_qs('x=1&x=2')  # {'x': ['1', '2']}"
    ),
    api!(
        "bisect.bisect_left",
        ["bound", "closest", "radar", "binary-search"],
        "Find the insertion position before equal elements.\n    from bisect import bisect_left\n    bisect_left([1, 3, 3], 3)  # 1"
    ),
    api!(
        "collections.OrderedDict",
        ["lru", "tabs"],
        "Maintain explicit key order.\n    from collections import OrderedDict\n    d = OrderedDict(a=1, b=2)\n    d.move_to_end('a')  # b, a"
    ),
    api!(
        "asyncio.gather",
        ["async-load", "fetch-once", "async-errors"],
        "Schedule awaitables together and preserve input order.\n    import asyncio\n    # inside an async function:\n    values = await asyncio.gather(*calls)"
    ),
    api!(
        "sqlite3.Connection.execute",
        ["sales", "refunds", "runner-up"],
        "Run a query against the supplied connection.\n    for row in db.execute('SELECT 1'):\n        print(row)  # (1,)"
    ),
    api!(
        "azure.storage.blob.ContainerClient.list_blobs",
        ["blob-list", "backups", "manifests"],
        "Iterate lazily through blob pages using the provided client.\n    for blob in client.list_blobs(name_starts_with='notes/'):\n        print(blob.name)"
    ),
    api!(
        "fastapi.FastAPI",
        ["api-items", "tickets", "fuel"],
        "Create an application and register endpoints.\n    from fastapi import FastAPI\n    app = FastAPI()\n    @app.get('/status')\n    def status():\n        return {'ok': True}"
    ),
    api!(
        "builtins.filter",
        ["even-squares", "clean-labels", "rescue", "backstage"],
        "Keep elements for which the predicate is true. filter returns an iterator.\n    list(filter(lambda x: x > 0, [-1, 2]))  # [2]"
    ),
    api!(
        "builtins.int",
        [
            "readings",
            "ratios",
            "airtime",
            "podium",
            "armstrong-numbers",
            "etl",
            "isbn-verifier"
        ],
        "Convert a numeric string to an integer.\n    int(' -12 ')  # -12\nCatch ValueError for malformed text and TypeError for None."
    ),
];

impl Api {
    pub fn label(&self) -> &'static str {
        self.name.strip_prefix("builtins.").unwrap_or(self.name)
    }

    pub fn fits(&self, drill: &Drill) -> bool {
        let (base, mode) = drill.id.split_once(':').unwrap_or((&drill.id, ""));
        self.drills.contains(&base)
            || (self.name == "builtins.enumerate" && matches!(mode, "index" | "rank"))
    }

    fn complements(&self, other: &Api) -> bool {
        let aggregation = [
            "collections.Counter",
            "collections.defaultdict",
            "builtins.dict.get",
        ];
        self.name != other.name
            && !(aggregation.contains(&self.name) && aggregation.contains(&other.name))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    #[default]
    Free,
    Discover,
    Recall,
    Combine,
    Transfer,
    Rewrite,
}

impl Mode {
    pub fn rotation(turn: i64) -> Self {
        use Mode::*;
        // 8 discovery, 5 recall, 4 combined and 3 unprompted turns.
        [
            Discover, Recall, Discover, Combine, Free, Discover, Recall, Discover, Combine, Recall,
            Discover, Free, Combine, Discover, Recall, Discover, Free, Recall, Combine, Discover,
        ][turn.rem_euclid(20) as usize]
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Goal {
    pub mode: Mode,
    pub names: Vec<String>,
}

impl Goal {
    pub fn new(mode: Mode, apis: &[&Api]) -> Self {
        Self {
            mode,
            names: apis.iter().map(|a| a.name.to_owned()).collect(),
        }
    }

    pub fn required(&self) -> bool {
        !matches!(self.mode, Mode::Free | Mode::Transfer)
    }

    pub fn label(&self) -> String {
        self.names
            .iter()
            .map(|n| n.strip_prefix("builtins.").unwrap_or(n))
            .collect::<Vec<_>>()
            .join(" + ")
    }

    pub fn lesson(&self) -> String {
        APIS.iter()
            .filter(|a| self.names.iter().any(|n| n == a.name))
            .map(|a| format!("{}\n{}", a.label(), a.example))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub fn met(&self, used: &[String]) -> bool {
        self.names.iter().all(|n| used.contains(n))
    }
}

#[derive(Default)]
pub struct Entry {
    pub observed: usize,
    pub passes: usize,
    pub recalled: bool,
    pub combined: bool,
    pub transferred: bool,
    pub last: i64,
}

impl Entry {
    pub fn status(&self) -> &'static str {
        if self.transferred {
            "Transferred"
        } else if self.combined {
            "Combined"
        } else if self.recalled {
            "Recalled"
        } else if self.passes > 0 {
            "Practiced"
        } else if self.observed > 0 {
            "Observed"
        } else {
            "Not yet observed"
        }
    }
}

#[derive(Default)]
pub struct Vocabulary(HashMap<String, Entry>);

impl Vocabulary {
    pub fn plan(&self, drill: &Drill, preferred: Mode) -> Goal {
        let candidates = APIS.iter().filter(|a| a.fits(drill));
        let oldest = |api: &&Api| self.get(api).map_or(0, |e| e.last);
        let new = candidates
            .clone()
            .filter(|a| self.get(a).is_none_or(|e| e.passes == 0))
            .min_by_key(oldest);
        let recall = candidates
            .clone()
            .filter(|a| self.get(a).is_some_and(|e| e.passes > 0 && !e.recalled))
            .min_by_key(oldest);
        let transfer = candidates
            .clone()
            .filter(|a| self.get(a).is_some_and(|e| e.combined && !e.transferred))
            .min_by_key(oldest);
        let mut learned: Vec<_> = candidates
            .filter(|a| self.get(a).is_some_and(|e| e.recalled))
            .collect();
        learned.sort_by_key(|a| (self.get(a).is_some_and(|e| e.combined), oldest(a)));
        let pair = learned.first().and_then(|&a| {
            learned
                .iter()
                .copied()
                .find(|b| a.complements(b))
                .map(|b| [a, b])
        });
        if preferred == Mode::Free {
            return transfer
                .map(|api| Goal::new(Mode::Transfer, &[api]))
                .unwrap_or_default();
        }
        if preferred == Mode::Combine
            && let Some(pair) = pair
        {
            return Goal::new(Mode::Combine, &pair);
        }
        if preferred == Mode::Discover
            && let Some(api) = new
        {
            return Goal::new(Mode::Discover, &[api]);
        }
        if let Some(api) = recall {
            return Goal::new(Mode::Recall, &[api]);
        }
        if let Some(api) = new {
            return Goal::new(Mode::Discover, &[api]);
        }
        if let Some(api) = transfer {
            return Goal::new(Mode::Transfer, &[api]);
        }
        if let Some(pair) = pair
            && pair
                .iter()
                .any(|a| self.get(a).is_some_and(|e| !e.combined))
        {
            return Goal::new(Mode::Combine, &pair);
        }
        if let Some(api) = learned.into_iter().min_by_key(oldest) {
            return Goal::new(Mode::Recall, &[api]);
        }
        Goal::default()
    }

    pub fn get(&self, api: &Api) -> Option<&Entry> {
        self.0.get(api.name)
    }

    pub fn record(
        &mut self,
        id: i64,
        goal: &Goal,
        used: &[String],
        passed: bool,
        independent: bool,
    ) {
        for name in used {
            let entry = self.0.entry(name.clone()).or_default();
            entry.observed += 1;
            entry.last = id;
            if !passed {
                continue;
            }
            entry.passes += 1;
            if independent && !matches!(goal.mode, Mode::Discover | Mode::Rewrite) {
                if !goal.required() && entry.combined {
                    entry.transferred = true;
                }
                if goal.mode == Mode::Combine && goal.names.contains(name) && goal.met(used) {
                    entry.combined = true;
                }
                entry.recalled = true;
            }
        }
    }

    pub fn alternative(&self, d: &Drill, used: &[String]) -> Option<Goal> {
        APIS.iter()
            .filter(|a| a.fits(d) && !used.iter().any(|n| n == a.name))
            .filter(|a| self.get(a).is_none_or(|e| !e.recalled))
            .min_by_key(|a| self.get(a).map_or(0, |e| e.passes))
            .map(|api| Goal::new(Mode::Rewrite, &[api]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;

    #[test]
    fn combine_requires_both_then_transfer_hides_the_api() {
        let items = catalog::seeds().unwrap();
        let drill = &items
            .iter()
            .find(|e| e.drill.id == "headers")
            .unwrap()
            .drill;
        let mut vocab = Vocabulary::default();
        let names = vec![
            "builtins.str.partition".to_string(),
            "builtins.str.strip".to_string(),
        ];
        vocab.record(1, &Goal::default(), &names, true, true);
        let goal = vocab.plan(drill, Mode::Combine);
        assert_eq!(goal.mode, Mode::Combine);
        assert_eq!(goal.names, names);
        vocab.record(2, &goal, &names[..1], true, true);
        assert!(!vocab.0[&names[0]].combined);
        vocab.record(3, &goal, &names, true, true);
        let transfer = vocab.plan(drill, Mode::Free);
        assert_eq!(transfer.mode, Mode::Transfer);
        assert!(!transfer.required());
        vocab.record(4, &transfer, &names, true, false);
        assert!(!vocab.0[&names[0]].transferred);
        vocab.record(5, &transfer, &names, true, true);
        assert!(vocab.0[&names[0]].transferred);
    }

    #[test]
    fn do_not_require_competing_counting_approaches_together() {
        let items = catalog::seeds().unwrap();
        let drill = &items
            .iter()
            .find(|e| e.drill.id == "word-counts")
            .unwrap()
            .drill;
        let mut vocab = Vocabulary::default();
        let names = vec![
            "collections.Counter".into(),
            "collections.defaultdict".into(),
            "builtins.dict.get".into(),
        ];
        vocab.record(1, &Goal::default(), &names, true, true);
        assert_ne!(vocab.plan(drill, Mode::Combine).mode, Mode::Combine);
    }
}
