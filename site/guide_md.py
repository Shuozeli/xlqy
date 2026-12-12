"""Small Markdown renderer for the player guide (docs/guide/*.md).

Standard library only, like build.py. It covers the subset the guide uses:
ATX headings, paragraphs, nested bullet / numbered lists, pipe tables,
blockquotes, horizontal rules, `code`, **bold**, [links](target) and the
inline tags in INLINE_TAGS. HTML comments are dropped; any other raw HTML is
escaped, so a guide page can never inject markup.
"""
from __future__ import annotations

import html
import re
from typing import Callable

INLINE_TAGS = ("kbd", "b", "strong", "em", "br", "sup", "sub")
_TAG_RE = re.compile(r"&lt;(/?)(" + "|".join(INLINE_TAGS) + r")\s*/?&gt;")
_LIST_RE = re.compile(r"^( *)([-*+]|\d+[.)]) +(.*)$")
_HEAD_RE = re.compile(r"^(#{1,6}) +(.*?) *#* *$")
_HR_RE = re.compile(r"^ {0,3}([-*_])( *\1){2,} *$")
_TABLE_SEP_RE = re.compile(r"^ *\|? *:?-{3,}:? *(\| *:?-{3,}:? *)*\|? *$")


class Rendered:
    def __init__(self, title: str, body: str, headings: list[tuple[int, str, str]]):
        self.title = title        # text of the first level-1 heading ("" if none)
        self.body = body          # HTML without that heading
        self.headings = headings  # (level, id, plain text) for levels 2 and 3


def _slug(text: str, used: set[str]) -> str:
    base = re.sub(r"[^\w一-鿿]+", "-", text, flags=re.UNICODE).strip("-").lower() or "s"
    slug, n = base, 2
    while slug in used:
        slug, n = f"{base}-{n}", n + 1
    used.add(slug)
    return slug


def _plain(md: str) -> str:
    text = re.sub(r"<[^>]+>", "", md)
    text = re.sub(r"\[([^\]]+)\]\([^)]*\)", r"\1", text)
    return text.replace("**", "").replace("`", "").strip()


def make_inline(link: Callable[[str], str]) -> Callable[[str], str]:
    def inline(text: str) -> str:
        out = []
        for part in re.split(r"(`[^`]+`)", text):
            if len(part) > 1 and part.startswith("`") and part.endswith("`"):
                out.append(f"<code>{html.escape(part[1:-1])}</code>")
                continue
            s = html.escape(part, quote=False)
            s = _TAG_RE.sub(lambda m: f"<{m.group(1)}{m.group(2)}>", s)
            s = re.sub(r"\*\*(.+?)\*\*", r"<strong>\1</strong>", s)
            s = re.sub(
                r"\[([^\]]+)\]\(([^)\s]+)\)",
                lambda m: f'<a href="{html.escape(link(html.unescape(m.group(2))))}">{m.group(1)}</a>',
                s,
            )
            out.append(s)
        return "".join(out)
    return inline


def _cells(line: str) -> list[str]:
    line = line.strip()
    if line.startswith("|"):
        line = line[1:]
    if line.endswith("|") and not line.endswith("\\|"):
        line = line[:-1]
    return [c.strip().replace("\\|", "|") for c in re.split(r"(?<!\\)\|", line)]


def render(md: str, link: Callable[[str], str] = lambda h: h) -> Rendered:
    inline = make_inline(link)
    md = re.sub(r"<!--.*?-->", "", md, flags=re.S)
    lines = md.splitlines()
    out: list[str] = []
    headings: list[tuple[int, str, str]] = []
    used: set[str] = set()
    title = ""
    i = 0

    def starts_block(ln: str) -> bool:
        return bool(_HEAD_RE.match(ln) or _HR_RE.match(ln) or _LIST_RE.match(ln)
                    or ln.lstrip().startswith(">") or ln.lstrip().startswith("|"))

    while i < len(lines):
        line = lines[i]
        if not line.strip():
            i += 1
            continue
        m = _HEAD_RE.match(line)
        if m:
            level, text = len(m.group(1)), m.group(2)
            if level == 1 and not title:
                title = _plain(text)
            else:
                hid = _slug(_plain(text), used)
                if level in (2, 3):
                    headings.append((level, hid, _plain(text)))
                out.append(f'<h{level} id="{hid}">{inline(text)}</h{level}>')
            i += 1
            continue
        if _HR_RE.match(line):
            out.append("<hr>")
            i += 1
            continue
        if line.lstrip().startswith(">"):
            quoted = []
            while i < len(lines) and lines[i].lstrip().startswith(">"):
                quoted.append(re.sub(r"^ *> ?", "", lines[i]))
                i += 1
            out.append(f'<blockquote class="tip">{render(chr(10).join(quoted), link).body}</blockquote>')
            continue
        if line.lstrip().startswith("|") and i + 1 < len(lines) and _TABLE_SEP_RE.match(lines[i + 1]):
            head = _cells(line)
            i += 2
            rows = []
            while i < len(lines) and lines[i].lstrip().startswith("|"):
                rows.append(_cells(lines[i]))
                i += 1
            th = "".join(f"<th>{inline(c)}</th>" for c in head)
            body = "\n".join(
                "<tr>" + "".join(f"<td>{inline(c)}</td>" for c in (r + [""] * (len(head) - len(r)))[: max(len(head), len(r))]) + "</tr>"
                for r in rows
            )
            out.append(f'<div class="table-wrap"><table>\n<thead><tr>{th}</tr></thead>\n<tbody>\n{body}\n</tbody></table></div>')
            continue
        if _LIST_RE.match(line):
            items: list[list] = []  # [indent, tag, start, text]
            while i < len(lines):
                ln = lines[i]
                lm = _LIST_RE.match(ln)
                if lm:
                    marker = lm.group(2)
                    tag = "ul" if marker in "-*+" else "ol"
                    start = int(marker[:-1]) if tag == "ol" else 1
                    items.append([len(lm.group(1)), tag, start, lm.group(3)])
                elif ln.strip() and ln.startswith(" ") and items:
                    items[-1][3] += "\n" + ln.strip()
                elif not ln.strip():
                    # a blank line ends the list unless an indented item/continuation follows
                    nxt = lines[i + 1] if i + 1 < len(lines) else ""
                    if not (_LIST_RE.match(nxt) or nxt.startswith("  ")):
                        break
                else:
                    break
                i += 1
            stack: list[tuple[int, str]] = []
            for indent, tag, start, text in items:
                while stack and indent < stack[-1][0]:
                    out.append(f"</li></{stack.pop()[1]}>")
                if stack and indent == stack[-1][0] and tag != stack[-1][1]:
                    out.append(f"</li></{stack.pop()[1]}>")
                if stack and indent == stack[-1][0]:
                    out.append("</li>")
                else:
                    attr = f' start="{start}"' if tag == "ol" and start != 1 else ""
                    out.append(f"<{tag}{attr}>")
                    stack.append((indent, tag))
                out.append(f"<li>{inline(text)}")
            while stack:
                out.append(f"</li></{stack.pop()[1]}>")
            continue
        para = [line.strip()]
        i += 1
        while i < len(lines) and lines[i].strip() and not starts_block(lines[i]):
            para.append(lines[i].strip())
            i += 1
        out.append(f"<p>{inline(chr(10).join(para))}</p>")
    return Rendered(title, "\n".join(out), headings)
