"""Finds which `act()` verbs the phone's GDScript files really send.

A verb counts as sent only when a string literal reaches the first argument of
`act(...)`: directly, through `"a" if x else "b"`, through a local variable or
through a parameter of a wrapper function. Anything else is reported as a
doubtful call instead of being guessed.
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field
from pathlib import Path

from rust_source import OPEN, SourceError, Token, close_of, is_ident, is_punct, split_top

STRING = re.compile(r"""[r&^]?("{3}|'{3}|"|')""")
IDENT = re.compile(r"[^\W\d]\w*")
NUMBER = re.compile(r"\d[\w.]*")
PUNCT = (":=", "==", "!=", "<=", ">=", "->", "+=", "-=", "&&", "||")


@dataclass
class Call:
    file: str
    line: int
    argument: frozenset[str]  # literal second arguments
    argument_known: bool  # no other second argument is possible


@dataclass
class Scripts:
    calls: dict[str, list[Call]] = field(default_factory=dict)
    doubtful: list[str] = field(default_factory=list)  # "File.gd:12: why"
    doubtful_literals: set[str] = field(default_factory=set)  # strings in those files
    literals: set[str] = field(default_factory=set)


def tokenize(text: str) -> list[Token]:
    """Tokens with `newline` marks outside brackets (they end a statement)."""
    out: list[Token] = []
    i, line, depth = 0, 1, 0
    while i < len(text):
        c = text[i]
        if c == "\n":
            if depth == 0:
                out.append(Token("newline", "\n", line))
            line += 1
            i += 1
        elif c.isspace() or c == "\\":
            i += 1
        elif c == "#":
            end = text.find("\n", i)
            i = len(text) if end < 0 else end
        elif match := STRING.match(text, i):
            quote, j = match.group(1), match.end()
            while not text.startswith(quote, j):
                if j >= len(text):
                    raise SourceError(f"line {line}: unterminated string")
                j += 2 if text[j] == "\\" else 1
            out.append(Token("str", text[match.end() : j], line))
            line += text.count("\n", i, j)
            i = j + len(quote)
        elif match := IDENT.match(text, i):
            out.append(Token("ident", match.group(), line))
            i = match.end()
        elif match := NUMBER.match(text, i):
            out.append(Token("num", match.group(), line))
            i = match.end()
        else:
            mark = next((p for p in PUNCT if text.startswith(p, i)), c)
            if mark in OPEN:
                depth += 1
            elif mark in OPEN.values():
                depth = max(0, depth - 1)
            out.append(Token("punct", mark, line))
            i += len(mark)
    return out


def literal_values(tokens: list[Token]) -> tuple[set[str], bool]:
    """String literals an expression can be, and whether that is all of them."""
    while len(tokens) > 1 and is_punct(tokens, 0, "(") and close_of(tokens, 0) == len(tokens) - 1:
        tokens = tokens[1:-1]
    if len(tokens) == 1 and tokens[0].kind == "str":
        return {tokens[0].text}, True
    depth, at_if, at_else = 0, -1, -1
    for i, token in enumerate(tokens):
        if token.kind == "punct":
            depth += (token.text in OPEN) - (token.text in OPEN.values())
        elif depth == 0 and token.kind == "ident":
            if token.text == "if" and at_if < 0:
                at_if = i
            elif token.text == "else" and at_if >= 0:
                at_else = i
                break
    if at_else > 0:
        yes, yes_all = literal_values(tokens[:at_if])
        no, no_all = literal_values(tokens[at_else + 1 :])
        return yes | no, yes_all and no_all
    return set(), False


class _File:
    def __init__(self, path: Path) -> None:
        self.name = path.name
        try:
            self.tokens = tokenize(path.read_text(encoding="utf-8"))
        except SourceError as error:
            raise SourceError(f"{path}: {error}") from None
        # (index, name, parameters) of every named function
        self.functions: list[tuple[int, str, list[str]]] = []
        for i, token in enumerate(self.tokens):
            if token.text == "func" and token.kind == "ident" and is_punct(self.tokens, i + 2, "("):
                inside = self.tokens[i + 3 : close_of(self.tokens, i + 2)]
                names = [part[0].text for part in split_top(inside, ",") if part]
                self.functions.append((i, self.tokens[i + 1].text, names))

    def function_at(self, index: int) -> tuple[int, str, list[str], int]:
        start, name, params, end = 0, "", [], len(self.tokens)
        for at, found, names in self.functions:
            if at > index:
                end = at
                break
            start, name, params = at, found, names
        return start, name, params, end

    def assigned(self, name: str, index: int) -> tuple[set[str], bool]:
        """Literals assigned to a local variable of the function around `index`."""
        start, _, _, end = self.function_at(index)
        values: set[str] = set()
        complete, found = True, False
        for i in range(start, end):
            if not is_ident(self.tokens, i, name) or is_punct(self.tokens, i - 1, "."):
                continue
            if is_punct(self.tokens, i + 1, ":="):
                begin = i + 2
            elif is_punct(self.tokens, i + 1, "="):
                begin = i + 2
            elif is_punct(self.tokens, i + 1, ":") and is_punct(self.tokens, i + 3, "="):
                begin = i + 4
            else:
                continue
            stop = begin
            while stop < end and self.tokens[stop].kind != "newline":
                stop += 1
            more, all_of_it = literal_values(self.tokens[begin:stop])
            values |= more
            complete, found = complete and all_of_it, True
        return values, complete and found


def scan(paths: list[Path]) -> Scripts:
    files = [_File(path) for path in paths]
    result = Scripts()
    for file in files:
        result.literals |= {t.text for t in file.tokens if t.kind == "str"}

    def doubt(file: _File, line: int, why: str) -> None:
        result.doubtful.append(f"{file.name}:{line}: {why}")
        result.doubtful_literals.update(t.text for t in file.tokens if t.kind == "str")

    # (function that takes a verb, position of the verb, position of the argument)
    pending = [("act", 0, 1)]
    seen = {"act"}
    while pending:
        function, verb_at, arg_at = pending.pop()
        for file in files:
            tokens = file.tokens
            for i, token in enumerate(tokens):
                if token.kind != "ident" or token.text != function or is_ident(tokens, i - 1, "func"):
                    continue
                dotted = is_punct(tokens, i - 1, ".")
                if not is_punct(tokens, i + 1, "("):
                    if dotted and function == "act":
                        doubt(file, token.line, "act is passed on as a value, so its verb cannot be read")
                    continue
                if not dotted and function not in {name for _, name, _ in file.functions}:
                    continue
                args = split_top(tokens[i + 2 : close_of(tokens, i + 1)], ",")
                if len(args) <= verb_at:
                    doubt(file, token.line, f"{function}() has no verb argument")
                    continue
                verbs, complete = literal_values(args[verb_at])
                if not complete and len(args[verb_at]) == 1 and args[verb_at][0].kind == "ident":
                    name = args[verb_at][0].text
                    _, outer, params, _ = file.function_at(i)
                    if name in params:
                        if outer not in seen:
                            seen.add(outer)
                            argument = args[arg_at][0].text if arg_at < len(args) and len(args[arg_at]) == 1 else ""
                            at = params.index(argument) if argument in params else len(params)
                            pending.append((outer, params.index(name), at))
                        continue
                    verbs, complete = file.assigned(name, i)
                if not complete:
                    doubt(file, token.line, f"the verb of {function}() is not a plain string")
                given, known = literal_values(args[arg_at]) if arg_at < len(args) else (set(), True)
                for verb in verbs:
                    call = Call(file.name, token.line, frozenset(given), known)
                    result.calls.setdefault(verb, []).append(call)
    return result
