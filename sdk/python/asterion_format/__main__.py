# SPDX-FileCopyrightText: 2026 Azrazieliz
# SPDX-License-Identifier: MIT
"""Command-line bridge between v0.1 files and indexed snapshots."""
import argparse
import json
import sqlite3
import sys

from . import Fault, Package, Session, migrate


def main():
    parser = argparse.ArgumentParser(prog="python -m asterion_format")
    commands = parser.add_subparsers(dest="action", required=True)
    convert = commands.add_parser("migrate", help="convert a complete v0.1 graph")
    convert.add_argument("destination")
    convert.add_argument("files", nargs="+")
    check = commands.add_parser("verify", help="verify an indexed package and its history")
    check.add_argument("root")
    for action in ("query", "run"):
        command = commands.add_parser(action)
        command.add_argument("root")
        if action == "run":
            command.add_argument("entry")
            command.add_argument("inputs", type=json.loads)
            command.add_argument("--seed", type=int, default=0)
        command.add_argument("dependencies", nargs="*")
    args = parser.parse_args()
    try:
        if args.action == "migrate":
            result = migrate(args.files, args.destination)
        elif args.action == "verify":
            with Package(args.root) as package:
                head = package.head()
                result = {"revision": head, "snapshots": package.verify(head)}
        else:
            with Session.open(args.root, *args.dependencies) as session:
                params = {}
                if args.action == "run":
                    params = {"entry": args.entry, "inputs": args.inputs, "seed": args.seed}
                result = session.request({"method": args.action, "params": params})
    except (Fault, OSError, sqlite3.Error, KeyError, ValueError, TypeError) as error:
        print(json.dumps({"code": getattr(error, "code", "E_INPUT"),
                          "message": str(error)}), file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
