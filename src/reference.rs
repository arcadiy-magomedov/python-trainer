use crate::catalog::Drill;

const PATHS: &str = r#"Path objects | Python standard library
root is a directory path (str), not the dictionary in the example. The trainer creates the files for you. Leave them unchanged.
    from pathlib import Path
    base = Path(root)
    p = base / "sub" / "notes.txt"
The / operator joins paths. Constructing a Path does not create a file.

Find files, including nested folders
    for entry in base.rglob("*"):
        print(entry, entry.is_file())
glob("*") looks one level down. rglob("*") also visits subfolders. Both can yield directories. is_file() excludes them.
    p.name       # 'notes.txt'
    p.suffix     # '.txt' (includes the dot)
    p.suffix == ".txt"  # False for 'notes.TXT'
Compare the suffix directly for case-sensitive matching, even on Windows."#;

const READ_LINES: &str = r#"Read a UTF-8 file one line at a time
    with p.open("r", encoding="utf-8") as f:
        for line in f:
            print(repr(line))
with closes the file automatically. repr shows spaces and the trailing newline, if present.

Test a prefix | str.startswith returns True or False
    "INFO ready\n".startswith("INFO ")  # True
    " INFO ready".startswith("INFO ")   # False
    "INFO".startswith("INFO ")          # False
Spaces count. strip() would remove leading spaces and change the test.

Count matches
    count = 0
    for n in [2, -1, -3]:
        if n < 0:
            count += 1
    # count is 2
For one total across groups, initialize the counter outside the outer loop."#;

const RELATIVE: &str = r#"Relative paths and sorting
    p.relative_to(base)             # Path for sub/notes.txt
    p.relative_to(base).as_posix()  # 'sub/notes.txt'
relative_to drops the base directory. as_posix returns a string with / separators on Windows too.
    sorted(["z", "a"])  # ['a', 'z']
Directory traversal order is not guaranteed."#;

impl Drill {
    pub fn reference(&self) -> String {
        if let Some(card) = &self.reference {
            return card.clone();
        }
        let (base, variant) = self.id.split_once(':').unwrap_or((&self.id, ""));
        let mut sheet = match base {
            "log-errors" => format!("{PATHS}\n\n{READ_LINES}"),
            "text-paths" => format!("{PATHS}\n\n{RELATIVE}"),
            _ => self.api_notes(base).to_owned(),
        };
        if !variant.is_empty() {
            if base == "log-errors" && variant == "size" {
                sheet.push_str("\n\nWorking with sequences | nested counts\nIf one log has three matching lines and another is empty, there are three error lines and two log files. Return [3, [2]].");
                return sheet;
            }
            if base == "log-errors" {
                sheet.push_str(&format!("\n\n{RELATIVE}"));
            }
            sheet.push_str("\n\nWorking with sequences\n");
            if let Some(example) = crate::recipes::operation_example(variant) {
                sheet.push_str(&example);
                sheet.push('\n');
            }
            sheet.push_str("    xs = ['a', 'b', 'c']\n");
            sheet.push_str(match variant {
                "size"=> "    len(xs)  # 3\n    [3]      # a list containing one number",
                "reverse"=> "    xs[::-1]  # ['c', 'b', 'a']; the step is -1",
                "first"|"last"|"tail"|"middle"=> "    xs[:2]   # ['a', 'b']\n    xs[1:]   # ['b', 'c']\n    xs[-2:]  # ['b', 'c']\nSlices return lists even if empty. The stop position is excluded.",
                "odd"|"alternate"=>"    xs[::2]  # ['a', 'c']\n    xs[1::2]  # ['b']\nThe third slice field is the step. Index 0 is even. Use + to join two lists.",
                "pairs"=>"    list(range(0, 5, 2))  # [0, 2, 4]\n    xs[2:4]  # ['c']; slicing past the end is safe",
                "unique"=>"    'a' in xs  # True\n    xs.append('d')  # add at the end\nList membership works for dictionaries and lists too.",
                "repeat"=>"    xs.extend(['d', 'e'])  # append both elements\n    ['x'] * 2  # ['x', 'x']",
                "rank"=>"    list(enumerate(xs))  # [(0, 'a'), (1, 'b'), (2, 'c')]\nAt index 0, two items follow 'a'. At index 2, nothing follows 'c'. Keep this order; do not sort.",
                _=>"    list(enumerate(xs))  # [(0, 'a'), (1, 'b'), (2, 'c')]\nA pair [i, value] is a list, not a tuple.",
            });
            if self.kind() == "csv" {
                sheet.push_str("\n\nCSV output | one JSON value per row\n    import json\n    field = json.dumps(['x', 1], separators=(',', ':'))\n    writer.writerow([field])\nThe header stays separate. Even when the header has two columns, each data row in this variation has just one field.");
            }
        }
        sheet
    }

    fn api_notes(&self, base: &str) -> &str {
        match base {
            "even-squares" | "clean-labels" => {
                r#"Filtering and transforming
    [n + 1 for n in [1, 2, 3] if n > 1]  # [3, 4]
Read from the for clause: take each item, check the condition, then evaluate the first expression.
    7 % 3  # remainder: 1
    3 ** 2  # power: 9
    "  HELLO ".strip().lower()  # 'hello'
An empty string is false in an if condition."#
            }
            "ledger" | "word-counts" => {
                r#"Dictionaries | key to value
    scores = {"a": 2}
    scores.get("b", 0)  # 0; does not insert b
    scores["b"] = 5     # add or replace
    for key, value in scores.items():
        print(key, value)
Unpack a pair with name, amount = ["A", 3].

Counting occurrences
    from collections import Counter
    c = Counter("aba")
    dict(c)  # {'a': 2, 'b': 1}
Counter counts items, not the amounts inside them."#
            }
            "headers" | "domains" => {
                r#"Split once | str.partition
    "a:b:c".partition(":")   # ('a', ':', 'b:c')
    "a:b:c".rpartition(":")  # ('a:b', ':', 'c')
    "a:".partition(":")      # ('a', ':', '')
    "a".partition(":")       # ('a', '', '')
The middle item tells you whether a separator was found. An empty right side alone does not.
    left, sep, right = "A: X".partition(":")
    "  Name ".strip().lower()  # 'name'
String methods return new strings. Assigning the same dictionary key twice replaces its old value."#
            }
            "pair" | "first-repeat" => {
                r#"Membership and positions
    seen = set()
    seen.add(42)
    42 in seen  # True
Use a set when you only need membership, a dictionary when you need a position.
    list(enumerate("ab"))  # [(0, 'a'), (1, 'b')]
    positions = {}
    positions.setdefault("a", 0)
    positions.setdefault("a", 3)  # stays 0
Check key in positions, since index zero is a valid result."#
            }
            "json-lines" | "json-names" => {
                r#"JSON text to Python values
    import json
    obj = json.loads('{"items": [1, 2]}')
    obj.get("items", [])  # [1, 2]
    isinstance(obj, dict)  # True
JSON objects become dicts, arrays become lists and null becomes None. A valid JSON value need not be a dict.
    try:
        value = json.loads("bad")
    except json.JSONDecodeError:
        print("Invalid JSON")
Use isinstance(value, str) to include empty strings."#
            }
            "csv-columns" | "csv-total" => {
                r#"Read CSV | source and target are file path strings
    import csv
    with open(source, newline="", encoding="utf-8") as f:
        for row in csv.DictReader(f):
            print(row["name"])
DictReader uses the header as field names. Fields are strings; int("12") gives 12. csv.reader yields lists and includes the header.

Write CSV
    with open(target, "w", newline="", encoding="utf-8") as f:
        writer = csv.writer(f)
        writer.writerow(["city", "year"])
        writer.writerows([["Oslo", 2024], ["Lima", 2025]])
The writer handles quoting. Opening with "w" replaces the file."#
            }
            "blob-list" => {
                r#"Azure Blob Storage | client is supplied
The trainer provides a ContainerClient with simulated service responses. No credentials or account needed.
    blobs = client.list_blobs(name_starts_with="notes/")
    for blob in blobs:
        print(blob.name)
The pager requests more pages during iteration. A page can be empty without being the last one.

HTTP failures
    from azure.core.exceptions import HttpResponseError
    try:
        blobs = list(client.list_blobs(name_starts_with=prefix))
    except HttpResponseError as err:
        print(err.status_code)
Wrap iteration, not just pager creation. Start with an empty list on retry so you do not duplicate the first page. A bare raise inside except propagates the original error."#
            }
            "api-items" => {
                r#"FastAPI | return an app, do not start a server
    from fastapi import FastAPI, HTTPException
    from pydantic import BaseModel
    app = FastAPI()

    class Note(BaseModel):
        text: str

    @app.put("/notes/{key}")
    def save(key: str, note: Note):
        return {"key": key, "body": note.text}
The URL supplies key. FastAPI validates the JSON body against Note and returns 422 on invalid input.

Routes and state
Use @app.get or @app.delete for other methods. Create storage inside the factory so each app starts empty.
    raise HTTPException(status_code=404)
    data.pop(key)  # remove a key and return its value"#
            }
            "sales" => {
                r#"SQLite | db is an open connection
    sql = 'SELECT city, SUM(qty) AS n FROM orders GROUP BY city'
    for city, total in db.execute(sql):
        print(city, total)
GROUP BY makes one output row per distinct key. Add ORDER BY n DESC, city ASC to sort largest first, then alphabetically. Rows are tuples; list(row) converts one to a list."#
            }
            "async-load" => {
                r#"asyncio | fetch is supplied
    import asyncio
    async def demo():
        a, b = await asyncio.gather(fetch("x"), fetch("y"))
        return [a, b]
    asyncio.run(demo())
Calling fetch creates a coroutine, not the finished result. await waits for a result while other tasks can run. gather starts the calls together and keeps input order. For a list of calls use await asyncio.gather(*calls). Call asyncio.run from the regular solve function."#
            }
            "test-max" => {
                r#"Testing callables
    for index, fn in enumerate(candidates):
        try:
            assert fn([3, 1]) == 3
        except AssertionError:
            print(index)
fn is a function you can call. An assertion raises AssertionError on mismatch. A function can also raise its own error. Catch multiple types with except (AssertionError, IndexError):."#
            }
            "runs" => {
                r#"Consecutive groups
    from itertools import groupby
    for key, values in groupby("aaba"):
        print(key, list(values))
The groups are ['a', 'a'], ['b'] and ['a']. Read each group before moving to the next because they all share the same input iterator."#
            }
            "tasks" => {
                r#"Ordered records
    from dataclasses import dataclass
    @dataclass(order=True)
    class Book:
        year: int
        title: str

    book = Book(*[2024, "Python"])
    book.title  # 'Python'
The star unpacks positional arguments. sorted compares fields in declaration order."#
            }
            "readings" => {
                r#"Converting values
    int(" -5 ")  # -5
    int("1.2")   # ValueError
    int(None)    # TypeError
Handle only the errors you expect:
    try:
        n = int(raw)
    except (TypeError, ValueError):
        print("Not an integer")
Inside a loop, continue skips to the next item."#
            }
            "query" => {
                r#"Parse a URL locally
    from urllib.parse import urlsplit, parse_qs
    urlsplit("https://example.org/?a=1#end").query  # 'a=1'
    parse_qs("a=red+fox&a=", keep_blank_values=True)
    # {'a': ['red fox', '']}
Values are lists, even for one occurrence. Use mapping.get(key, []) for absent keys."#
            }
            "bound" => {
                r#"Search a sorted sequence
    from bisect import bisect_left
    bisect_left([2, 4, 4], 4)  # 1
    bisect_left([2, 4, 4], 9)  # 3
The result is a zero-based insertion position. No item is inserted. The input must already be sorted."#
            }
            "lru" => {
                r#"Keep keys in order
    from collections import OrderedDict
    d = OrderedDict(a=1, b=2)
    d.move_to_end("a")       # order is now b, a
    d.popitem(last=False)    # returns ('b', 2)
New keys go at the end. Reassigning an existing key does not move it. len(d) counts distinct keys."#
            }
            _ => self.hint.as_str(),
        }
    }
}
