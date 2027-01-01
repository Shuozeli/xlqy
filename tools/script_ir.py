"""Zero-dependency Python reader for compiled `data/tasks/scripts.fbs`.

Returns the exact dict shape formerly provided by `data/tasks/task_ir.json`
(`{"client_scripts": [...], "server_scripts": [...]}`) so offline Python tools
and tests read directly from the FlatBuffers binary without JSON bloat.
"""
from __future__ import annotations

import struct
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPTS_FBS = ROOT / "data/tasks/scripts.fbs"

_OPS = (
    "proc",
    "end_proc",
    "label",
    "comment",
    "let",
    "if",
    "end_if",
    "call",
    "goto",
    "return",
    "dialogue",
    "choice_prompt",
    "read_choice",
    "script_handoff",
    "host_call",
    "unsupported",
)
_OPERAND_KINDS = ("", "variable", "integer", "identifier", "path", "invalid", "raw", "string")
_COMPARE_OPS = ("", "==", "!=", ">=", "<=", ">", "<")
_ARG_KINDS = ("empty", "integer", "string", "variable", "raw", "malformed-string", "bool")
_RUNTIMES = ("client", "server")
_PARSE_STATUS = ("source-vm-parseable", "source-vm-truncated", "other")


class _Buf:
    __slots__ = ("b",)

    def __init__(self, data: bytes) -> None:
        self.b = memoryview(data)

    def u8(self, pos: int) -> int:
        return self.b[pos]

    def u16(self, pos: int) -> int:
        return struct.unpack_from("<H", self.b, pos)[0]

    def i32(self, pos: int) -> int:
        return struct.unpack_from("<i", self.b, pos)[0]

    def u32(self, pos: int) -> int:
        return struct.unpack_from("<I", self.b, pos)[0]

    def i64(self, pos: int) -> int:
        return struct.unpack_from("<q", self.b, pos)[0]

    def field(self, table: int, voffset: int) -> int:
        vtable = table - self.i32(table)
        vlen = self.u16(vtable)
        if voffset >= vlen:
            return 0
        off = self.u16(vtable + voffset)
        return table + off if off else 0

    def indirect(self, pos: int) -> int:
        return pos + self.u32(pos)

    def string(self, pos: int) -> str:
        s = self.indirect(pos)
        n = self.u32(s)
        return bytes(self.b[s + 4 : s + 4 + n]).decode("utf-8")

    def vec_len_data(self, table: int, voffset: int) -> tuple[int, int]:
        f = self.field(table, voffset)
        if not f:
            return 0, 0
        vec = self.indirect(f)
        return self.u32(vec), vec + 4

    def fu32(self, table: int, voffset: int, default: int = 0) -> int:
        f = self.field(table, voffset)
        return self.u32(f) if f else default

    def fu8(self, table: int, voffset: int, default: int = 0) -> int:
        f = self.field(table, voffset)
        return self.u8(f) if f else default

    def fi64(self, table: int, voffset: int, default: int = 0) -> int:
        f = self.field(table, voffset)
        return self.i64(f) if f else default


def _decode_operand(buf: _Buf, pool: list[str], table: int, voffset: int) -> dict:
    f = buf.field(table, voffset)
    if not f:
        return {"kind": "", "name": "", "value": 0, "raw": ""}
    t = buf.indirect(f)
    kind = _OPERAND_KINDS[buf.fu8(t, 4)]
    name = pool[buf.fu32(t, 6)]
    val = buf.fi64(t, 8)
    raw_idx = buf.fu32(t, 10)
    if raw_idx:
        raw = pool[raw_idx]
    elif kind == "integer":
        raw = str(val)
    elif kind == "variable" and name:
        raw = f"${name}"
    elif kind in ("identifier", "path") and name:
        raw = name
    else:
        raw = ""
    return {"kind": kind, "name": name, "value": val, "raw": raw}


def _decode_arg(buf: _Buf, pool: list[str], t: int) -> dict:
    kind = _ARG_KINDS[buf.fu8(t, 4)]
    name = pool[buf.fu32(t, 6)]
    s = pool[buf.fu32(t, 8)]
    iv = buf.fi64(t, 10)
    bv = bool(buf.fu8(t, 12))
    raw_idx = buf.fu32(t, 14)
    if kind == "integer":
        val: object = iv
        raw = pool[raw_idx] if raw_idx else str(iv)
    elif kind == "string":
        val = s
        raw = pool[raw_idx] if raw_idx else f'"{s}"'
    elif kind == "malformed-string":
        val = s
        raw = pool[raw_idx] if raw_idx else ""
    elif kind == "variable":
        val = None
        raw = pool[raw_idx] if raw_idx else f"${name}"
    elif kind == "bool":
        val = bv
        raw = pool[raw_idx] if raw_idx else ("true" if bv else "false")
    else:
        val = None
        raw = pool[raw_idx] if raw_idx else ""
    return {"kind": kind, "name": name, "value": val, "raw": raw}


def _decode_script(buf: _Buf, pool: list[str], t: int) -> dict:
    sid = pool[buf.fu32(t, 4)]
    runtime = _RUNTIMES[buf.fu8(t, 6)]
    vpath = pool[buf.fu32(t, 8)]
    src_f = buf.field(t, 10)
    if src_f:
        st = buf.indirect(src_f)
        source = {"path": pool[buf.fu32(st, 4)], "sha256": pool[buf.fu32(st, 6)]}
    else:
        source = {"path": "", "sha256": ""}
    entry = pool[buf.fu32(t, 12)]
    ps_code = buf.fu8(t, 14)
    parse_status = pool[buf.fu32(t, 16)] if ps_code == 2 else _PARSE_STATUS[ps_code]

    n_procs, p_data = buf.vec_len_data(t, 22)
    procs: dict[str, int] = {}
    for i in range(n_procs):
        nt = buf.indirect(p_data + i * 4)
        procs[pool[buf.fu32(nt, 4)]] = buf.fu32(nt, 6)

    n_labels, l_data = buf.vec_len_data(t, 24)
    labels: dict[str, int] = {}
    for i in range(n_labels):
        nt = buf.indirect(l_data + i * 4)
        labels[pool[buf.fu32(nt, 4)]] = buf.fu32(nt, 6)

    n_ins, i_data = buf.vec_len_data(t, 26)
    instructions = []
    for i in range(n_ins):
        it = buf.indirect(i_data + i * 4)
        op = _OPS[buf.fu8(it, 4)]
        line = buf.fu32(it, 6)
        raw_idx = buf.fu32(it, 10)
        ins_id = pool[buf.fu32(it, 12)]
        host_name = pool[buf.fu32(it, 14)]
        target = _decode_operand(buf, pool, it, 16)
        value = _decode_operand(buf, pool, it, 18)
        left = _decode_operand(buf, pool, it, 20)
        right = _decode_operand(buf, pool, it, 22)
        compare_op = _COMPARE_OPS[buf.fu8(it, 24)]
        n_args, a_data = buf.vec_len_data(it, 26)
        args = [_decode_arg(buf, pool, buf.indirect(a_data + j * 4)) for j in range(n_args)]
        portrait = pool[buf.fu32(it, 28)]
        speaker = pool[buf.fu32(it, 30)]
        text = pool[buf.fu32(it, 32)]
        n_ch, c_data = buf.vec_len_data(it, 34)
        choices = []
        for j in range(n_ch):
            ct = buf.indirect(c_data + j * 4)
            choices.append({
                "id": pool[buf.fu32(ct, 4)],
                "source_ordinal": buf.fi64(ct, 6),
                "label": pool[buf.fu32(ct, 8)],
            })
        target_runtime = pool[buf.fu32(it, 36)]
        normalized_target = pool[buf.fu32(it, 38)]
        resolution = pool[buf.fu32(it, 40)]
        if raw_idx:
            raw = pool[raw_idx]
        elif op == "host_call" and host_name:
            raw = f"{host_name}({','.join(a['raw'] for a in args)})"
        elif op == "if" and compare_op:
            raw = f"If({left['raw']} {compare_op} {right['raw']})"
        else:
            raw = ""
        instructions.append({
            "op": op,
            "source_line": line,
            "raw": raw,
            "source_vm_reachable": True,
            "id": ins_id,
            "host_name": host_name,
            "target": target,
            "value": value,
            "left": left,
            "right": right,
            "operator": {"normalized": compare_op},
            "arguments": args,
            "portrait": portrait,
            "speaker": speaker,
            "text": text,
            "choices": choices,
            "target_runtime": target_runtime,
            "normalized_target": normalized_target,
            "resolution": resolution,
        })

    return {
        "id": sid,
        "runtime": runtime,
        "virtual_path": vpath,
        "source": source,
        "entry_procedure": entry,
        "source_vm_parse_status": parse_status,
        "procedure_indices": procs,
        "label_indices": labels,
        "instructions": instructions,
    }


def load_scripts(path: Path = SCRIPTS_FBS) -> dict:
    """Decode `scripts.fbs` into `{"client_scripts": [...], "server_scripts": [...]}`."""
    raw = path.read_bytes()
    # Skip 4-byte size prefix written by finish_size_prefixed().
    buf = _Buf(raw[4:])
    root = buf.u32(0)
    n_str, s_data = buf.vec_len_data(root, 18)
    pool = [buf.string(s_data + i * 4) for i in range(n_str)]

    n_cli, c_data = buf.vec_len_data(root, 20)
    clients = [_decode_script(buf, pool, buf.indirect(c_data + i * 4)) for i in range(n_cli)]

    n_srv, sv_data = buf.vec_len_data(root, 22)
    servers = [_decode_script(buf, pool, buf.indirect(sv_data + i * 4)) for i in range(n_srv)]

    return {"client_scripts": clients, "server_scripts": servers}
