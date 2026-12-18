"""Local fixtures. A separate instance is built for every graded case."""

import csv
from pathlib import Path
from xml.etree import ElementTree as ET


def csv_report(solve, folder, rows):
    folder.mkdir()
    source, target = folder / "in.csv", folder / "out.csv"
    with source.open("w", newline="", encoding="utf-8") as stream:
        csv.writer(stream).writerows(rows)
    original = source.read_bytes()
    solve(str(source), str(target))
    if original != source.read_bytes():
        raise AssertionError("Do not change the input file")
    with target.open(newline="", encoding="utf-8") as stream:
        return list(csv.reader(stream))


def api(solve, requests):
    from fastapi.testclient import TestClient

    results = []
    with TestClient(solve()) as client:
        for method, url, *payload in requests:
            response = client.request(method, url, json=payload[0] if payload else None)
            body = response.json() if response.status_code == 200 else None
            results.append([response.status_code, body])
    return results


def blobs(solve, fixture):
    from azure.core.pipeline.transport import HttpResponse, HttpTransport
    from azure.core.utils import CaseInsensitiveDict
    from azure.storage.blob import ContainerClient
    from urllib.parse import parse_qs, urlparse

    class Response(HttpResponse):
        def __init__(self, request, data, status):
            super().__init__(request, None)
            self.data = data
            self.status_code = status
            self.reason = "Service Unavailable" if status == 503 else "OK"
            self.headers = CaseInsensitiveDict({"Content-Type": "application/xml"})
            self.content_type = "application/xml"

        def body(self):
            return self.data

    class Replay(HttpTransport):
        page = 0
        retries = 0

        def open(self):
            pass

        def close(self):
            pass

        def __exit__(self, *args):
            self.close()

        def sleep(self, duration):
            pass

        def send(self, request, **kwargs):
            query = parse_qs(urlparse(request.url).query)
            if "marker" not in query and self.page == 1 and self.retries:
                self.page = 0
            marker = [f"page_{self.page}_opaque"] if self.page else []
            if (request.method != "GET" or query.get("comp") != ["list"]
                    or query.get("marker", []) != marker
                    or query.get("prefix") != [fixture["prefix"]]):
                raise AssertionError("Expected a list request with the supplied prefix and continuation token")
            if self.page == 1 and self.retries < fixture.get("failures", 0):
                self.retries += 1
                return Response(request, b"<Error><Code>ServerBusy</Code><Message>Busy</Message></Error>", 503)
            root = ET.Element("EnumerationResults")
            ET.SubElement(root, "Prefix").text = fixture["prefix"]
            items = ET.SubElement(root, "Blobs")
            for name in fixture["pages"][self.page]:
                item = ET.SubElement(items, "Blob")
                ET.SubElement(item, "Name").text = name
                properties = ET.SubElement(item, "Properties")
                ET.SubElement(properties, "BlobType").text = "BlockBlob"
            self.page += 1
            if self.page < len(fixture["pages"]):
                ET.SubElement(root, "NextMarker").text = f"page_{self.page}_opaque"
            return Response(request, ET.tostring(root), 200)

    transport = Replay()
    with ContainerClient("https://practice.blob.core.windows.net", "exercise",
                         transport=transport, retry_total=0) as client:
        actual = solve(client, fixture["prefix"])
    if transport.retries != min(fixture.get("failures", 0), 2):
        raise AssertionError("Retry a 503 exactly once, then stop")
    if transport.retries < 2 and transport.page != len(fixture["pages"]):
        raise AssertionError("Read all pages, including empty intermediate pages")
    return actual


def concurrent(solve, keys, exercise):
    import asyncio
    from collections import Counter

    started = []
    required = list(dict.fromkeys(keys)) if exercise == "fetch-once" else keys
    ready = asyncio.Event()

    async def fetch(key):
        started.append(key)
        if len(started) == len(required):
            ready.set()
        try:
            await asyncio.wait_for(ready.wait(), timeout=0.25)
        except TimeoutError as exc:
            raise AssertionError("Start all fetches before waiting for a result") from exc
        if exercise == "async-errors" and key.startswith("!"):
            raise TimeoutError(key)
        return "row:" + key

    result = solve(fetch, keys)
    if Counter(started) != Counter(required):
        unit = "distinct key" if exercise == "fetch-once" else "input position"
        raise AssertionError(f"Call fetch exactly once per {unit}")
    return result


def candidates(solve, ids):
    functions = [
        max, min, lambda xs: xs[0], lambda xs: max([0, *xs]),
        lambda xs: max(xs) if len(xs) > 1 else xs[1],
        lambda xs: xs[-1],
    ]
    visited = set()

    def wrap(i, fn):
        def candidate(values):
            visited.add(i)
            return fn(values)
        return candidate

    result = solve([wrap(i, functions[key]) for i, key in enumerate(ids)])
    if len(visited) != len(ids):
        raise AssertionError("Exercise every candidate")
    return result


def counterexample(exercise, witness, target):
    if exercise == "trap-range":
        if type(witness) is not int or not 0 <= witness <= target:
            raise AssertionError("The buggy validator must accept your integer")
        if witness < target:
            raise AssertionError("Your integer is also valid under the correct rule")
    elif exercise == "trap-average":
        if (not isinstance(witness, list) or len(witness) != 2
                or any(type(n) is not int or n < 0 for n in witness)):
            raise AssertionError("Supply two nonnegative integers in a list")
        if sum(witness) // 2 != target:
            raise AssertionError("The buggy average must equal the target")
        if sum(witness) == target * 2:
            raise AssertionError("The exact average also equals the target")
    else:
        raise ValueError(f"Unknown counterexample challenge: {exercise}")
    return True


def run_case(kind, solve, arg, folder: Path, exercise):
    if kind == "counterexample":
        return counterexample(exercise, solve(arg), arg)
    if kind == "sqlite":
        import sqlite3
        from contextlib import closing

        with closing(sqlite3.connect(":memory:")) as db:
            db.execute("CREATE TABLE sales(region TEXT, amount INTEGER)")
            db.executemany("INSERT INTO sales VALUES (?,?)", arg)
            db.execute("PRAGMA query_only = ON")
            return solve(db)
    if kind == "async":
        return concurrent(solve, arg, exercise)
    if kind == "testing":
        return candidates(solve, arg)
    if kind == "csv":
        return csv_report(solve, folder, arg)
    if kind == "sdk":
        return blobs(solve, arg)
    if kind == "api":
        return api(solve, arg)
    if kind == "files":
        folder.mkdir()
        for name, contents in arg.items():
            path = folder / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(contents, encoding="utf-8")
        result = solve(str(folder))
        remaining = {p.relative_to(folder).as_posix(): p.read_text(encoding="utf-8")
                     for p in folder.rglob("*") if p.is_file()}
        if remaining != arg:
            raise AssertionError("Do not modify the fixture files")
        return result
    return solve(arg)
