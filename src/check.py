import json
import reprlib
import sys
import traceback
from contextlib import redirect_stderr, redirect_stdout
from io import StringIO
from pathlib import Path
from runpy import run_path

run_case = run_path("adapters.py")["run_case"]
Usage = run_path("usage.py")["Usage"]


class SampleOutput(StringIO):
    limit = 8192

    def write(self, text):
        remaining = self.limit - self.tell()
        if remaining >= 0:
            super().write(text[:remaining])
            if len(text) > remaining:
                super().write("\n[output truncated]")
        return len(text)


def check(source, arg, expected, folder):
    scope = {"__name__": "exercise"}
    sys.modules.pop("helpers", None)
    try:
        usage.execute(source, "exercise.py", scope)
        if "solve" not in scope:
            return "Define a function named solve."
        usage.active = True
        try:
            actual = run_case(request["adapter"], scope["solve"], arg, folder, request["exercise"])
        finally:
            usage.active = False
        if type(actual) is not type(expected) or actual != expected:
            return f"Expected {reprlib.repr(expected)}, got {reprlib.repr(actual)}"
    except BaseException as error:
        frames = traceback.extract_tb(error.__traceback__)
        frame = next(
            (f for f in reversed(frames) if Path(f.filename).name in ("exercise.py", "helpers.py")), None
        )
        line = getattr(error, "lineno", None) or (frame.lineno if frame else "?")
        detail = str(error)
        if isinstance(error, AssertionError) and not detail and frame:
            detail = frame.line
        file = getattr(error, "filename", None) or (frame.filename if frame else "")
        label = "helpers.py " if str(file).endswith("helpers.py") else ""
        return f"{label}Line {line}: {type(error).__name__}: {detail}"[:400]
    return None


base = Path.cwd()
sys.path.insert(0, str(base))
source = (base / "exercise.py").read_text(encoding="utf-8")
request = json.loads((base / "request.json").read_text(encoding="utf-8"))
usage = Usage(base, request["targets"])
sys.meta_path.insert(0, usage)
results = []
output = SampleOutput()
for index, (arg, expected) in enumerate(request["cases"]):
    folder = base / f"tree-{index}"
    if request["sample"]:
        with redirect_stdout(output), redirect_stderr(output):
            results.append(check(source, arg, expected, folder))
    else:
        results.append(check(source, arg, expected, folder))
(base / "results.json").write_text(
    json.dumps({"checks": results, "output": output.getvalue(), "used": sorted(usage.used)}),
    encoding="utf-8",
)
