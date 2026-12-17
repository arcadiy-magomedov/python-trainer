import json
import reprlib
import traceback
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path


class SampleOutput(StringIO):
    limit = 8192

    def write(self, text):
        remaining = self.limit - self.tell()
        if remaining >= 0:
            super().write(text[:remaining])
            if len(text) > remaining:
                super().write("\n[output truncated]")
        return len(text)


def check(source, arg, expected):
    scope = {"__name__": "exercise"}
    try:
        exec(compile(source, "exercise.py", "exec"), scope)
        if "solve" not in scope:
            return "Define a function named solve."
        actual = scope["solve"](arg)
        if type(actual) is not type(expected) or actual != expected:
            return f"Expected {reprlib.repr(expected)}, got {reprlib.repr(actual)}"
    except BaseException as error:
        frames = traceback.extract_tb(error.__traceback__)
        frame = next(
            (f for f in reversed(frames) if f.filename == "exercise.py"), None
        )
        line = getattr(error, "lineno", None) or (frame.lineno if frame else "?")
        detail = str(error)
        if isinstance(error, AssertionError) and not detail and frame:
            detail = frame.line
        return f"Line {line}: {type(error).__name__}: {detail}"[:400]
    return None


base = Path.cwd()
source = (base / "exercise.py").read_text(encoding="utf-8")
request = json.loads((base / "request.json").read_text(encoding="utf-8"))
results = []
output = SampleOutput()
for index, (arg, expected) in enumerate(request["cases"]):
    if request["files"]:
        tree = base / f"tree-{index}"
        tree.mkdir()
        for name, contents in arg.items():
            path = tree / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(contents, encoding="utf-8")
        arg = str(tree)
    if request["sample"]:
        with redirect_stdout(output), redirect_stderr(output):
            results.append(check(source, arg, expected))
    else:
        results.append(check(source, arg, expected))
(base / "results.json").write_text(
    json.dumps({"checks": results, "output": output.getvalue()}), encoding="utf-8"
)
