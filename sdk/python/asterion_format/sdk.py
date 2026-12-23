# SPDX-FileCopyrightText: 2026 Azrazieliz
# SPDX-License-Identifier: MIT

"""Read-only subset of the Asterion session protocol for application hosts."""
from contextlib import ExitStack, contextmanager
from copy import deepcopy

from .engine import Environment
from .store import Fault, Package, require


class Session:
    """Bind the root and dependencies to revisions at construction time."""

    def __init__(self, root, packages=(), *, revision=None):
        self.env = Environment(root, packages, revision=revision)

    @classmethod
    @contextmanager
    def open(cls, root, *dependencies, revision=None):
        """Own all SQLite handles, including when dependency resolution fails."""
        with ExitStack() as stack:
            source = stack.enter_context(Package(root))
            imports = [stack.enter_context(Package(p)) for p in dependencies]
            yield cls(source, imports, revision=revision)

    def request(self, request):
        require(isinstance(request, dict), "E_TYPE", "Expected a request object")
        method = request.get("method")
        params = request.get("params", {})
        require(isinstance(params, dict), "E_TYPE", "Expected named parameters")
        env = self.env
        if method == "capabilities":
            return {"protocol": "asterion.session/2", "numeric": "safe-int-v1",
                    "grants": [], "edit": False, "root": env.root,
                    "gaps": [list(k) for k in sorted(env.gaps)],
                    "methods": ["capabilities", "packages", "inspect", "query", "run", "preview"]}
        if method == "packages":
            return {k: {"revision": s.revision, "manifest": deepcopy(s.manifest)}
                    for k, s in env.active.items()}
        if method == "query":
            require(set(params) <= {"type", "relation", "target"}, "E_TYPE", "Unknown query filter")
            return env.query(**params)
        if method == "inspect":
            require(isinstance(params.get("address"), str), "E_TYPE", "Expected object address")
            return env.inspect(params["address"])
        if method in ("run", "preview"):
            require(isinstance(params.get("entry"), str), "E_TYPE", "Expected entrypoint")
            require(set(params) <= {"entry", "inputs", "seed"}, "E_TYPE", "Unknown run parameter")
            return env.run(params["entry"], deepcopy(params.get("inputs")), seed=params.get("seed", 0))
        raise Fault("E_CAPABILITY", "Unknown session method")
