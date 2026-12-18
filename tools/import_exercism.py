"""Refresh the bundled data, not executable code. Not used at runtime."""

import json
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import urlopen
from uuid import UUID

REVISION = "2d081737e4914003f1b4c83781652c4b3fa0e3f5"
BASE = f"https://raw.githubusercontent.com/exercism/problem-specifications/{REVISION}"
DEST = Path(__file__).resolve().parents[1] / "src" / "exercism"

# Exercise name -> the arguments to pack, followed by the public example index.
FIELDS = {
    "isogram": (["phrase"], 2),
    "pangram": (["sentence"], 2),
    "hamming": (["strand1", "strand2"], 4),
    "rna-transcription": (["dna"], 5),
    "leap": (["year"], 4),
    "raindrops": (["number"], 9),
    "armstrong-numbers": (["number"], 3),
    "matching-brackets": (["value"], 7),
    "resistor-color-duo": (["colors"], 0),
    "scrabble-score": (["word"], 5),
    "darts": (["x", "y"], 0),
    "etl": (["legacy"], 1),
    "sum-of-multiples": (["factors", "limit"], 3),
    "flatten-array": (["array"], 3),
    "collatz-conjecture": (["number"], 2),
    "roman-numerals": (["number"], 3),
    "isbn-verifier": (["isbn"], 0),
    "binary-search": (["array", "value"], 1),
}


def fetch(path):
    with urlopen(f"{BASE}/{path}", timeout=30) as response:
        return response.read().decode("utf-8")


def leaves(entries):
    for case in entries:
        if "cases" in case:
            yield from leaves(case["cases"])
        else:
            yield case


def extract(slug):
    data = json.loads(fetch(f"exercises/{slug}/canonical-data.json"))
    fields, sample = FIELDS[slug]
    if data["exercise"] != slug:
        raise ValueError(f"Wrong exercise: {slug}")
    cases = []
    for case in leaves(data["cases"]):
        UUID(case["uuid"])
        expected = case["expected"]
        if isinstance(expected, dict) and "error" in expected:
            continue  # This adapter accepts only ordinary return values.
        if set(fields) != set(case["input"]):
            raise ValueError(f"Unexpected arguments: {slug}")
        args = [case["input"][name] for name in fields]
        if any(type(x) is int and not -(2**63) <= x < 2**63 for x in args):
            continue  # Avoid lossy conversion through serde_json::Number.
        cases.append([args[0] if len(args) == 1 else args, expected])
    cases.insert(0, cases.pop(sample))
    return slug, cases


def main():
    license_text = fetch("LICENSE")
    if "The MIT License" not in license_text:
        raise ValueError("Check the upstream license before importing")
    with ThreadPoolExecutor(max_workers=5) as pool:
        datasets = dict(pool.map(extract, FIELDS))
    DEST.mkdir(exist_ok=True)
    (DEST / "LICENSE").write_text(license_text, encoding="utf-8")
    (DEST / "cases.json").write_text(
        "{\n" + ",\n".join(
            f'  "{slug}": [\n    ' + ",\n    ".join(json.dumps(case, ensure_ascii=False) for case in cases) + "\n  ]"
            for slug, cases in datasets.items()
        ) + "\n}\n", encoding="utf-8"
    )
    print(f"{len(datasets)} problems, {sum(map(len, datasets.values()))} cases")


if __name__ == "__main__":
    main()
