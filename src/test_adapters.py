import json
from pathlib import Path

import pytest

from adapters import api, blobs, csv_report, counterexample, concurrent


def exercise(slug):
    groups = json.loads(Path(__file__).with_name("practical.json").read_text(encoding="utf-8"))
    return next(d for group in groups for d in group["drills"] if d["id"] == slug)


def test_first_page_only_is_not_a_success():
    def first_page(client, prefix):
        pages = client.list_blobs(name_starts_with=prefix).by_page()
        return [item.name for item in next(pages)]

    with pytest.raises(AssertionError, match="all pages"):
        blobs(first_page, exercise("blob-list")["cases"][1][0])


def test_wrong_prefix_never_reaches_a_service():
    with pytest.raises(AssertionError, match="supplied prefix"):
        blobs(lambda client, prefix: list(client.list_blobs()), exercise("blob-list")["cases"][0][0])


def test_hardcoded_response_fails_on_updates_and_deletes():
    from fastapi import FastAPI

    def hardcoded():
        app = FastAPI()

        @app.api_route("/items/{key}", methods=["GET", "PUT", "DELETE"])
        def item(key: str):
            return {"name": "Pen"}

        return app

    first, _, later, *_ = exercise("api-items")["cases"]
    assert api(hardcoded, first[0]) == first[1]
    assert api(hardcoded, later[0]) != later[1]


def test_csv_input_must_survive(tmp_path):
    def destructive(source, target):
        Path(source).write_text("", encoding="utf-8")

    with pytest.raises(AssertionError, match="input file"):
        csv_report(destructive, tmp_path / "case", [["name", "amount"]])


def test_counterexamples_allow_different_witnesses():
    assert counterexample("trap-average", [4, 5], 4)
    assert counterexample("trap-average", [1, 8], 4)
    with pytest.raises(AssertionError, match="exact average"):
        counterexample("trap-average", [2, 6], 4)
    with pytest.raises(AssertionError, match="integer"):
        counterexample("trap-range", True, 1)


def test_duplicate_downloads_fail_even_with_correct_results():
    import asyncio

    def redundant(fetch, keys):
        async def run():
            return await asyncio.gather(*(fetch(k) for k in keys))
        return asyncio.run(run())

    keys = ["a", "b", "a"]
    assert concurrent(redundant, keys, "async-load") == ["row:a", "row:b", "row:a"]
    with pytest.raises(AssertionError, match="distinct key"):
        concurrent(redundant, keys, "fetch-once")
