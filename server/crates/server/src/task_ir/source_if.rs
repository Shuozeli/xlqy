//! Byte-level replay of the Windows `If(...)` scanners for source lines the IR
//! compiler could not reduce to `operand operator operand`.
//!
//! Both interpreters start `nVar1 = nVar2 = 0`, then run
//! `GetIfVar` / `GetIfOpr` / `GetIfVar` over the loaded line and compare with
//! `ParseOpr` (default `eEQ`):
//!
//! * Server `KsScript::DoIf` (GameServer KsScript.cpp:108-121) stops every scan
//!   at the line's NUL. `GetVar` (596-616) skips exactly one `$` and copies
//!   `IsChar` bytes; `GetInt` + `StrToIntDef` (533-550, 618-638) parse digits.
//! * Client `KmScript::DoIf` (blade2 KmScript.cpp:114-150) shares the guarded
//!   `GetIfVar` (626-645, `GetVar` -> `GetTxt` skips any non-`IsChar` bytes
//!   first, `GetInt` uses `atoi`), but `GetIfOpr` (647-661) has no NUL guard.
//!   `KmTxtFile::GotoNextLine` (blade KmTxtFile.cpp:94-115) loads the whole
//!   file into one buffer and only overwrites CR/LF with NUL, so an operator
//!   missing from the line is taken from the next operator run in the file,
//!   and the right operand from what follows that run on its line.
//!
//! The selected scripts are GBK; the IR keeps every non-blank line verbatim
//! (blank lines contribute only NUL bytes), so the stream is rebuilt from the
//! instruction `raw` text re-encoded as GBK.

use super::IrInstruction;
use anyhow::{bail, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum RawIfOperand {
    /// `GetIfVar` found neither a digit nor `$`; the operand keeps its 0.
    Absent,
    Integer(i64),
    Variable(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct RawIf {
    pub left: RawIfOperand,
    /// The exact operator run `GetIfOpr` copied (possibly from a later line).
    pub operator_run: String,
    /// `ParseOpr` result, normalized like the IR (`==`, `!=`, `>=`, ...).
    pub operator: &'static str,
    pub right: RawIfOperand,
}

/// True when the IR left this `If` partially parsed: the compiler marks an
/// operand it could not take from the line as `invalid` (all 36 selected
/// cases, including every one with an empty operator run).
pub(super) fn needs_raw_replay(instruction: &IrInstruction) -> bool {
    instruction.left.kind == "invalid" || instruction.right.kind == "invalid"
}

fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit() || byte == b'+' || byte == b'-'
}

fn is_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || (0xa1..=0xfe).contains(&byte) || b"\\./".contains(&byte)
}

fn is_operator(byte: u8) -> bool {
    b"=><!".contains(&byte)
}

/// `atoi` over the copied digit run (client `KmScript::GetInt`).
fn atoi(run: &[u8]) -> i64 {
    let (negative, digits) = match run.first() {
        Some(b'-') => (true, &run[1..]),
        Some(b'+') => (false, &run[1..]),
        _ => (false, run),
    };
    let value = digits
        .iter()
        .take_while(|byte| byte.is_ascii_digit())
        .fold(0i64, |value, byte| {
            value
                .saturating_mul(10)
                .saturating_add(i64::from(byte - b'0'))
        });
    if negative {
        -value
    } else {
        value
    }
}

/// `StrToIntDef(run, 0)` over at most 20 copied bytes (server `GetInt`).
fn str_to_int_def(run: &[u8]) -> i64 {
    let run = &run[..run.len().min(20)];
    std::str::from_utf8(run)
        .ok()
        .and_then(|text| text.parse::<i64>().ok())
        .filter(|value| i32::try_from(*value).is_ok())
        .unwrap_or(0)
}

fn decode(bytes: &[u8]) -> String {
    encoding_rs::GBK
        .decode_without_bom_handling(bytes)
        .0
        .into_owned()
}

fn get_if_var(buffer: &[u8], mut position: usize, client: bool) -> (RawIfOperand, usize) {
    while buffer[position] != 0 {
        let byte = buffer[position];
        if is_digit(byte) {
            let end = position
                + buffer[position..]
                    .iter()
                    .take_while(|byte| is_digit(**byte))
                    .count();
            let run = &buffer[position..end];
            let value = if client {
                atoi(run)
            } else {
                str_to_int_def(run)
            };
            return (RawIfOperand::Integer(value), end);
        }
        if byte == b'$' {
            let mut start = position + 1;
            if client {
                // GetTxt skips every non-IsChar byte, stopping at NUL.
                while !is_char(buffer[start]) {
                    if buffer[start] == 0 {
                        return (RawIfOperand::Variable(String::new()), start);
                    }
                    start += 1;
                }
            }
            let end = start
                + buffer[start..]
                    .iter()
                    .take_while(|byte| is_char(**byte))
                    .count();
            return (RawIfOperand::Variable(decode(&buffer[start..end])), end);
        }
        position += 1;
    }
    (RawIfOperand::Absent, position)
}

fn parse_operator(run: &[u8]) -> &'static str {
    match run {
        b"!=" => "!=",
        b">=" => ">=",
        b"<=" => "<=",
        b">" | b">>" => ">",
        b"<" | b"<<" => "<",
        // `=`, `==` and every unknown run keep ParseOpr's eEQ default.
        _ => "==",
    }
}

/// Rebuild the loaded buffer from the If line through the end of the script,
/// then replay `DoIf`'s three scans. Returns an error only when the client
/// scan would leave the file buffer (undefined in the original).
pub(super) fn replay(instructions: &[IrInstruction], pc: usize, client: bool) -> Result<RawIf> {
    let if_line = instructions[pc].source_line;
    let mut lines = std::collections::BTreeMap::new();
    for instruction in instructions {
        if instruction.source_line >= if_line {
            lines
                .entry(instruction.source_line)
                .or_insert(instruction.raw.as_str());
        }
    }
    let last_line = lines.keys().next_back().copied().unwrap_or(if_line);
    let mut buffer = Vec::new();
    for line in if_line..=last_line {
        if let Some(raw) = lines.get(&line) {
            let (encoded, _, _) = encoding_rs::GBK.encode(raw.trim_end_matches(['\r', '\n']));
            buffer.extend_from_slice(&encoded);
        }
        // CR and LF become NUL in place.
        buffer.extend_from_slice(&[0, 0]);
    }
    let file_end = buffer.len();
    buffer.push(0);

    // ParseIf stores the line after IgnoreSpace; leading blanks are inert.
    let (left, mut position) = get_if_var(&buffer, 0, client);
    while !is_operator(buffer[position]) {
        if !client && buffer[position] == 0 {
            break;
        }
        position += 1;
        if position >= file_end {
            bail!("If at source line {if_line}: client GetIfOpr would read past the loaded script");
        }
    }
    let operator_start = position;
    while is_operator(buffer[position]) {
        position += 1;
    }
    let run = &buffer[operator_start..position];
    let (right, _) = get_if_var(&buffer, position, client);
    Ok(RawIf {
        left,
        operator_run: decode(run),
        operator: parse_operator(run),
        right,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(source_line: u32, raw: &str) -> IrInstruction {
        serde_json::from_value(serde_json::json!({
            "op": "comment", "source_line": source_line, "raw": raw,
        }))
        .unwrap()
    }

    /// The shape the IR compiler emits for these lines: an empty operator
    /// and an `invalid` right operand.
    fn if_line(source_line: u32, raw: &str) -> IrInstruction {
        serde_json::from_value(serde_json::json!({
            "op": "if", "source_line": source_line, "raw": raw,
            "left": {"kind": "integer"},
            "operator": {"raw": "", "normalized": "=="},
            "right": {"kind": "invalid"},
        }))
        .unwrap()
    }

    /// 华陀.txt lines 19-27 as stored in talk.big (line 25 is blank).
    fn huatuo() -> Vec<IrInstruction> {
        vec![
            if_line(19, "If(ct==2)"),
            line(20, "  Call B"),
            line(21, "Return"),
            line(22, "EndIf"),
            line(23, "EndProc"),
            line(24, "Proc C"),
            line(26, "\tGetLevel($l)"),
            line(27, "\tIf($l<<40)"),
            line(28, "\tReturn"),
        ]
    }

    #[test]
    fn client_if_without_operator_borrows_the_next_operator_run_in_the_file() {
        // Arrange
        let script = huatuo();

        // Act
        let replayed = replay(&script, 0, true).unwrap();

        // Assert: GetIfVar reads the `2` of `ct==2`, GetIfOpr runs on to
        // `If($l<<40)` and the right GetIfVar reads 40: 2 < 40 is taken.
        assert!(needs_raw_replay(&script[0]));
        assert_eq!(
            replayed,
            RawIf {
                left: RawIfOperand::Integer(2),
                operator_run: "<<".into(),
                operator: "<",
                right: RawIfOperand::Integer(40),
            }
        );
    }

    #[test]
    fn server_if_without_operator_stops_at_the_line_end() {
        // Arrange
        let script = huatuo();

        // Act
        let replayed = replay(&script, 0, false).unwrap();

        // Assert: KsScript guards each scan, so the same text is `2 == 0`.
        assert_eq!(replayed.left, RawIfOperand::Integer(2));
        assert_eq!(replayed.operator, "==");
        assert_eq!(replayed.right, RawIfOperand::Absent);
    }

    #[test]
    fn server_get_var_copies_nothing_after_a_bare_dollar() {
        // Arrange: 赏金召唤.txt:282.
        let script = vec![if_line(282, "\t\tIf($>=1)")];

        // Act
        let replayed = replay(&script, 0, false).unwrap();

        // Assert: `$` names the empty variable, then `>=` and 1.
        assert_eq!(replayed.left, RawIfOperand::Variable(String::new()));
        assert_eq!(replayed.operator, ">=");
        assert_eq!(replayed.right, RawIfOperand::Integer(1));
    }

    #[test]
    fn client_unknown_operator_run_defaults_to_equality_with_zero() {
        // Arrange: 西山老妖.txt:20.
        let script = vec![if_line(20, "\tIf($吞金<<!)"), line(21, "Return")];

        // Act
        let replayed = replay(&script, 0, true).unwrap();

        // Assert
        assert_eq!(replayed.left, RawIfOperand::Variable("吞金".into()));
        assert_eq!(
            (replayed.operator_run.as_str(), replayed.operator),
            ("<<!", "==")
        );
        assert_eq!(replayed.right, RawIfOperand::Absent);
    }

    #[test]
    fn client_scan_past_the_last_operator_fails_closed() {
        // Arrange
        let script = vec![if_line(5, "If(ct==2)"), line(6, "Return")];

        // Act
        let replayed = replay(&script, 0, true);

        // Assert
        assert!(replayed.is_err());
    }

    /// Every IR `If` the compiler left partially parsed, with the operands
    /// and `ParseOpr` result an independent byte-level replay of the shipped
    /// raw files (talk.big for client scripts, Usr/GameServer/Task for server
    /// scripts) produced for KmScript / KsScript respectively.
    #[test]
    fn every_partially_parsed_if_in_the_catalogue_matches_the_windows_scan() {
        // Arrange
        use RawIfOperand::{Absent as A, Integer as I};
        #[allow(non_snake_case)]
        fn V(name: &str) -> RawIfOperand {
            RawIfOperand::Variable(name.into())
        }
        let expected = [
            ("talk\\太湖湖底\\华陀.txt", 19, I(2), "<", I(40)),
            ("talk\\杭州城\\王晓丫.txt", 72, V("山妖"), "<", A),
            ("talk\\武夷山秘道\\西山老妖.txt", 20, V("吞金"), "==", A),
            ("task\\主线任务\\爱财如命.txt", 67, I(4), "==", A),
            ("task\\主线任务\\玲珑宝盒的奖励.txt", 22, V(""), "<", I(1)),
            ("task\\删除任务\\商旅瓷瓶.txt", 5, I(2), "==", A),
            ("task\\删除任务\\商旅芙蓉.txt", 6, I(2), "==", A),
            ("task\\删除任务\\商旅虎皮.txt", 5, I(2), "==", A),
            ("task\\删除任务\\慈航普渡.txt", 3, I(1), "==", A),
            ("task\\删除任务\\捉娃娃鱼.txt", 3, I(1), "==", A),
            ("task\\删除任务\\捕捉草精.txt", 3, I(1), "==", A),
            ("task\\杭州城\\钱不是万能的奖励.txt", 7, I(0), "==", A),
            ("task\\江陵府\\清瑶公主.txt", 8, I(1), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 45, V("l"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 50, V("t"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 55, V("r"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 63, V("x"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 89, V("L"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 117, V("cy"), "==", A),
            (
                "task\\活动\\七夕玫瑰活动.txt",
                122,
                V("缘助有情人"),
                "==",
                A,
            ),
            ("task\\活动\\七夕玫瑰活动.txt", 133, V("cy"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 157, V("nm1"), "==", A),
            (
                "task\\活动\\七夕玫瑰活动.txt",
                178,
                V("缘助有情人"),
                "==",
                A,
            ),
            ("task\\活动\\七夕玫瑰活动.txt", 191, V("hsj1"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 196, V("hsj1"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 201, V("cy"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 220, V("cy"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 226, V("nm1"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 231, V("nm1"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 242, V("nm1"), "==", A),
            ("task\\活动\\七夕玫瑰活动.txt", 255, V("cy"), "==", A),
            (
                "task\\活动\\七夕玫瑰活动.txt",
                260,
                V("缘助有情人"),
                "==",
                A,
            ),
            (
                "task\\活动\\删除\\百宝商人的奖励.txt",
                42,
                V(""),
                "==",
                I(7),
            ),
            ("task\\特殊任务\\赏金\\赏金召唤.txt", 282, V(""), ">=", I(1)),
            ("task\\触发\\村中惨案奖励.txt", 27, V("吞金"), "==", A),
        ];
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        // Audits every partially-parsed `If` in the raw source archive (including unreachable lines).
        let catalogue = crate::task_ir::TaskIrCatalogue::load_from_json(&data).unwrap();

        // Act
        let mut replayed = Vec::new();
        for script in catalogue
            .client_scripts
            .iter()
            .chain(&catalogue.server_scripts)
        {
            for (pc, instruction) in script.instructions.iter().enumerate() {
                if instruction.op == "if" && needs_raw_replay(instruction) {
                    let result =
                        replay(&script.instructions, pc, script.runtime == "client").unwrap();
                    replayed.push((
                        script.id.clone(),
                        instruction.source_line,
                        result.left,
                        result.operator,
                        result.right,
                    ));
                }
            }
        }

        // Assert
        let expected = expected
            .into_iter()
            .map(|(id, line, left, operator, right)| (id.to_string(), line, left, operator, right))
            .collect::<Vec<_>>();
        assert_eq!(replayed, expected);
    }
}
