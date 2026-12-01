"""Field slots of FlatBuffers tables and structs, read from the .fbs schema.

FlatBuffers gives every table field the vtable slot of its declaration order
(fields are append-only in this repository), so the writer and readers here
never hard-code slot numbers: they ask the schema. Only the subset of the
grammar the repository's schemas use is understood (tables, structs, enums,
scalar/string/vector/struct/table fields, `= default` and `(attributes)`).
"""
from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path

SCALARS = {
    "bool": ("?", 1), "byte": ("b", 1), "ubyte": ("B", 1), "int8": ("b", 1), "uint8": ("B", 1),
    "short": ("h", 2), "ushort": ("H", 2), "int16": ("h", 2), "uint16": ("H", 2),
    "int": ("i", 4), "uint": ("I", 4), "int32": ("i", 4), "uint32": ("I", 4), "float": ("f", 4),
    "long": ("q", 8), "ulong": ("Q", 8), "int64": ("q", 8), "uint64": ("Q", 8), "double": ("d", 8),
}


@dataclass(frozen=True)
class Field:
    name: str
    type: str
    slot: int

    @property
    def vtable_offset(self) -> int:
        return 4 + 2 * self.slot


@dataclass(frozen=True)
class Decl:
    kind: str  # "table" | "struct"
    name: str
    fields: tuple[Field, ...]

    def field(self, name: str) -> Field:
        for f in self.fields:
            if f.name == name:
                return f
        raise KeyError(f"{self.name}.{name} is not declared in the schema")


def _strip_comments(text: str) -> str:
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    return re.sub(r"//[^\n]*", "", text)


def parse(path: str | Path) -> dict[str, Decl]:
    text = _strip_comments(Path(path).read_text(encoding="utf-8"))
    decls: dict[str, Decl] = {}
    enums: dict[str, str] = {}
    for m in re.finditer(r"\benum\s+(\w+)\s*:\s*(\w+)\s*\{", text):
        enums[m.group(1)] = m.group(2)
    unions = set(re.findall(r"\bunion\s+(\w+)\s*\{", text))
    for m in re.finditer(r"\b(table|struct)\s+(\w+)\s*\{([^}]*)\}", text):
        kind, name, body = m.group(1), m.group(2), m.group(3)
        fields = []
        slot = 0
        for line in (s.strip() for s in body.split(";") if s.strip()):
            fm = re.match(r"(\w+)\s*:\s*([\w\[\]\.]+)", line)
            if not fm:
                raise ValueError(f"cannot parse field {line!r} in {name}")
            ftype = fm.group(2)
            if ftype in unions:
                # A union field is two slots: `<name>_type` (ubyte), then the value.
                fields.append(Field(fm.group(1) + "_type", "ubyte", slot))
                slot += 1
            ftype = enums.get(ftype, ftype)
            fields.append(Field(fm.group(1), ftype, slot))
            slot += 1
        decls[name] = Decl(kind, name, tuple(fields))
    return decls


def struct_layout(decls: dict[str, Decl], name: str) -> tuple[str, int, int]:
    """struct.pack format (little-endian, padded), size and alignment of a struct of scalars."""
    decl = decls[name]
    fmt, offset, align = "<", 0, 1
    for f in decl.fields:
        code, size = SCALARS[f.type]
        pad = (-offset) % size
        fmt += "x" * pad + code
        offset += pad + size
        align = max(align, size)
    pad = (-offset) % align
    return fmt + "x" * pad, offset + pad, align
