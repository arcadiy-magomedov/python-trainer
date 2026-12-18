from usage import Usage


def test_unexecuted_calls_and_lookalike_methods_do_not_count(tmp_path):
    usage = Usage(tmp_path, ["collections.Counter", "builtins.dict.get", "builtins.str.strip"])
    scope = {}
    usage.execute("""
from collections import Counter
class Lookup:
    def get(self, key):
        return key

def solve(word):
    if False:
        return Counter(word)
    Counter(word)
    # A comment: word.strip()
    return Lookup().get(word)
""", "exercise.py", scope)
    usage.active = True
    assert scope["solve"]("test") == "test"
    assert usage.used == set()


def test_runtime_calls_resolve_aliases_and_user_values(tmp_path):
    targets = ["collections.Counter", "builtins.dict.get", "builtins.str.strip"]
    usage = Usage(tmp_path, targets)
    scope = {}
    usage.execute("""
import collections as c
def solve(word):
    lookup = {'abc': 'ok'}.get
    return c.Counter(lookup(word.strip()))
""", "exercise.py", scope)
    usage.active = True
    assert scope["solve"](" abc ") == {"o": 1, "k": 1}
    assert usage.used == set(targets)
