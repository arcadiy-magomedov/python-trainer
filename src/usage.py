"""Record calls made by learner code, not by the fixtures or standard library."""

import ast
import sys
from importlib.abc import MetaPathFinder
from importlib.machinery import SourceFileLoader
from importlib.util import spec_from_loader
from types import BuiltinFunctionType, MethodType


class Calls(ast.NodeTransformer):
    def visit_Expr(self, node):
        # A discarded Counter(words) or sorted(xs) is not a solution technique.
        # Calls with useful side effects (e.g. setdefault) still count.
        if isinstance(node.value, ast.Call):
            node.value.discarded = True
        return self.generic_visit(node)

    def visit_Call(self, node):
        self.generic_visit(node)
        # Observe the callable and return it unchanged; don't introduce a wrapper
        # frame around calls such as locals() and zero-argument super().
        node.func = ast.copy_location(
            ast.Call(ast.Name("_pytrain_observe", ast.Load()),
                     [node.func, ast.Constant(getattr(node, "discarded", False))], []),
            node.func,
        )
        return node


class Usage(MetaPathFinder, SourceFileLoader):
    def __init__(self, folder, targets):
        SourceFileLoader.__init__(self, "helpers", str(folder / "helpers.py"))
        self.targets = {}
        for name in targets:
            module, _, member = name.rpartition(".")
            prefix, _, owner = module.rpartition(".")
            if prefix == "builtins" or owner[:1].isupper():
                self.targets[name] = (prefix, owner, member)
            else:
                self.targets[name] = (module, member, None)
        self.used = set()
        self.active = False

    def observe(self, fn, discarded):
        if self.active:
            for name, (module, owner, method) in self.targets.items():
                if name in self.used or (discarded and method not in ("setdefault", "execute")):
                    continue
                obj = sys.modules.get(module)
                if obj is None:
                    continue
                cls = vars(obj).get(owner)
                if cls is None:
                    continue
                if not method:
                    match = fn is cls
                elif not isinstance(cls, type):
                    continue
                elif isinstance(fn, MethodType):
                    match = isinstance(fn.__self__, cls) and fn.__func__ is getattr(cls, method, None)
                elif isinstance(fn, BuiltinFunctionType) and fn.__self__ is not None:
                    match = fn.__name__ == method and isinstance(fn.__self__, cls)
                else:
                    match = fn is getattr(cls, method, None)
                if match:
                    self.used.add(name)
        return fn

    def execute(self, source, filename, scope):
        tree = ast.parse(source, filename)
        code = compile(ast.fix_missing_locations(Calls().visit(tree)), filename, "exec")
        scope["_pytrain_observe"] = self.observe
        exec(code, scope)

    def find_spec(self, fullname, path, target=None):
        if fullname == "helpers":
            return spec_from_loader(fullname, self)
        return None

    def exec_module(self, module):
        self.execute(self.get_source("helpers"), self.path, vars(module))
