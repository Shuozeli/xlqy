#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.11"
# ///
"""Check the feature list of the desktop and phone clients against the code.

    uv run tools/client_features/check.py                read-only; fails on any problem
    uv run tools/client_features/check.py --accept       rewrite accepted.toml from the list
    uv run tools/client_features/check.py --write-doc    rewrite docs/client-features.md
    uv run tools/client_features/check.py --code-report  what the code alone says (never fails)

See README.md beside this file for the format and the working rule.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

sys.dont_write_bytecode = True  # a check leaves nothing behind
sys.path.insert(0, str(Path(__file__).resolve().parent))

import answers  # noqa: E402
import code_facts  # noqa: E402
import code_report  # noqa: E402
import feature_list as fl  # noqa: E402
from rust_source import SourceError  # noqa: E402

REPO = Path(__file__).resolve().parents[2]


def check(root: Path) -> tuple[list[str], list[str]]:
    """(errors, warnings) of the list, the code, the accepted ids and the document."""
    listing = fl.load(root)
    internal, errors = fl.load_internal(root)
    errors = listing.errors + errors + fl.entry_errors(listing.features, root)
    facts = code_facts.collect(root, set(internal["choices"]))
    found, warnings = fl.code_errors(listing.features, facts, internal)
    errors += found + answers.answer_errors(listing.features, facts, root)
    errors += fl.accepted_errors(listing.features, root) + fl.document_errors(listing, root)
    untested = sum(f.status == "same" and not f.tests for f in listing.features)
    if untested:
        warnings.append(f"Features marked same that name no phone test: {untested}.")
    return errors, warnings


def write(root: Path, target: str, render) -> int:
    listing = fl.load(root)
    if listing.errors or not listing.features:
        print("\n".join(listing.errors or ["The list is empty."]))
        print(f"{target} was not written: fix the list first.")
        return 1
    (root / target).write_text(render(listing), encoding="utf-8")
    print(f"Wrote {target}. Review the diff before you commit it.")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--accept", action="store_true", help="rewrite accepted.toml from the list")
    parser.add_argument("--write-doc", action="store_true", help="rewrite docs/client-features.md")
    parser.add_argument("--code-report", action="store_true", help="print what the code alone says")
    parser.add_argument("--root", type=Path, default=REPO, help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    try:
        if args.accept or args.write_doc:
            failed = 0
            if args.accept:
                failed |= write(args.root, fl.ACCEPTED, lambda listing: fl.render_accepted(listing.features))
            if args.write_doc:
                failed |= write(args.root, fl.DOCUMENT, fl.render_document)
            return failed
        if args.code_report:
            internal, _ = fl.load_internal(args.root)
            print(code_report.render(args.root, code_facts.collect(args.root, set(internal["choices"]))))
            return 0
        errors, warnings = check(args.root)
    except SourceError as error:
        print(f"The source could not be read: {error}")
        return 1
    for line in errors:
        print(line)
    for line in warnings:
        print(f"Note: {line}")
    print(f"{len(errors)} problems." if errors else "The feature list matches the code.")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
