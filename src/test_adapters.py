import json
from pathlib import Path

import pytest

from adapters import api, blobs, csv_report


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
