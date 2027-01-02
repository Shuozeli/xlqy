use super::*;

pub(super) fn apply_task_item_profile(item: &mut xlqy3_shared::models::ItemSlot, profile: &TaskItemProfile) {
    // AddSpcItem/AddSpcTaskItem copy the server's current cash-shop flag and
    // expiry date before loading item data. Pet initialization then clears
    // only the date; it retains the provenance flag.
    item.cash_shop = profile.cash_shop;
    item.expires_at_day = if item.kind == 8 {
        0
    } else {
        profile.expires_at_day
    };
}

pub(super) fn argument_name_or_string(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    argument
        .string()
        .or_else(|| argument.variable())
        .or_else(|| source_quoted_text(&argument.raw))
        .ok_or_else(|| anyhow!("{} argument {} is not a name", instruction.host_name, index))
}

/// `KsScript::GetParamStr` looks for the next quote and does not mind what
/// stands before it: `GetItem(("尸骨",7,$sg)`, `AddTaskLog($"寻找皇宇飞")`.
pub(super) fn source_quoted_text(raw: &str) -> Option<&str> {
    let (_, text) = raw.split_once('"')?;
    let (text, _) = text.split_once('"')?;
    (!text.is_empty()).then_some(text)
}

#[cfg(test)]
pub(super) fn argument_source_variable_name(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    argument
        .variable()
        .or_else(|| source_raw_variable_name(&argument.raw))
        .ok_or_else(|| {
            anyhow!(
                "{} argument {} does not contain a source variable",
                instruction.host_name,
                index
            )
        })
}

pub(super) fn argument_task_log_name(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    argument
        .string()
        .or_else(|| argument.variable())
        .or_else(|| source_raw_variable_name(&argument.raw))
        .ok_or_else(|| {
            anyhow!(
                "{} argument {} does not contain a task-log name",
                instruction.host_name,
                index
            )
        })
}

/// Match the selected `KsScript::GetVar` boundary for a raw IR argument. The
/// source scans to `$`, then stops at ASCII syntax/whitespace. Non-ASCII task
/// names (including the selected full-width brackets) remain one token.
pub(super) fn source_raw_variable_name(raw: &str) -> Option<&str> {
    let tail = raw.split_once('$')?.1;
    let end = tail
        .char_indices()
        .find_map(|(index, character)| {
            (character.is_ascii_whitespace()
                || matches!(character, '=' | '!' | '<' | '>' | ',' | '(' | ')'))
            .then_some(index)
        })
        .unwrap_or(tail.len());
    (end > 0).then_some(&tail[..end])
}

/// Shown when a script reaches the removed 知识问答 / 知识竞赛 quiz.
pub(crate) const QUIZ_REMOVED_NOTICE: &str = xlqy3_shared::tr!("知识问答活动已取消");

/// Shown when a player reaches any legacy NPC script that synthesizes/exchanges
/// 神器碎片, 仙器装备, or 神器装备 (藏仙, 多宝道人, 杭州城守将, 武曲星, 唐天极).
pub(crate) const V3_DIVINE_EXCHANGE_REMOVED_NOTICE: &str =
    xlqy3_shared::tr!("旧版碎片与神器兑换已关闭，高阶装备与神器仅通过野外打怪与首领掉落获得");

pub(super) const REMOVED_V3_DIVINE_EXCHANGE_SCRIPTS: [&str; 36] = [
    // 藏仙 (杭州城 & 江陵府): 60/70 级神器碎片合成神器 & 60→70 级神器提升
    xlqy3_shared::tr!(r"task\宝洞\头盔奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\戒指奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\护手奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\武器奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\衣服奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\鞋子奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\饰品奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70头盔奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70戒指奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70护手奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70武器奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70衣服奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70鞋子奖励.txt"),
    xlqy3_shared::tr!(r"task\宝洞\70饰品奖励.txt"),
    xlqy3_shared::tr!(r"task\活动\提升神器装备.txt"),
    xlqy3_shared::tr!(r"task\活动\提升神器启缘钻戒.txt"),
    xlqy3_shared::tr!(r"task\活动\提升神器完美钻戒.txt"),
    // 多宝道人 (杭州城): 元神+钱合成神器/仙器碎片 & 70 级仙器碎片换 70 级仙器
    xlqy3_shared::tr!(r"task\活动\兑换神器碎片.txt"),
    xlqy3_shared::tr!(r"task\活动\兑换70级神器碎片.txt"),
    xlqy3_shared::tr!(r"task\活动\兑换70级仙器碎片.txt"),
    xlqy3_shared::tr!(r"task\活动\删除\兑换仙器.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙头盔.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙戒指.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙护手.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙武器.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙衣服.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙鞋子.txt"),
    xlqy3_shared::tr!(r"task\活动\70仙饰品.txt"),
    // 杭州城守将: 邪灵元魄换 100 级神器
    xlqy3_shared::tr!(r"task\活动\100神头盔.txt"),
    xlqy3_shared::tr!(r"task\活动\100神戒指.txt"),
    xlqy3_shared::tr!(r"task\活动\100神护手.txt"),
    xlqy3_shared::tr!(r"task\活动\100神武器.txt"),
    xlqy3_shared::tr!(r"task\活动\100神衣服.txt"),
    xlqy3_shared::tr!(r"task\活动\100神鞋子.txt"),
    xlqy3_shared::tr!(r"task\活动\100神饰品.txt"),
    // 武曲星 (90→100 级神器提升)
    xlqy3_shared::tr!(r"task\活动\100级提升.txt"),
];

pub(crate) fn is_removed_v3_divine_exchange_script_id(id: &str) -> bool {
    let norm = id.trim_start_matches('\\');
    REMOVED_V3_DIVINE_EXCHANGE_SCRIPTS
        .iter()
        .any(|blocked| norm.eq_ignore_ascii_case(blocked))
        || norm.eq_ignore_ascii_case(xlqy3_shared::tr!(r"task\活动\去除绑定.txt"))
}

pub(crate) fn is_removed_v3_divine_exchange_script(script: &IrScript) -> bool {
    is_removed_v3_divine_exchange_script_id(&script.id)
}

/// Source hosts that only the removed quiz used (`m_QuestNum`, `m_RightNum`,
/// `m_QuestGame`, the quiz fee/rewards and question issue). Their host
/// implementations were deleted with the quiz.
pub(super) const REMOVED_QUIZ_HOSTS: [&str; 14] = [
    "SendQuestion",
    "SendQuestionToAll",
    "GetQuestNum",
    "AddQuestNum",
    "SetQuestNum",
    "GetRightNum",
    "SetRightNum",
    "GetQuestGame",
    "SetQuestGame",
    "CheckQuestGold",
    "TakeQuestGold",
    "GiveQuestExp",
    "GiveQuestNumen",
    "GiveQuestGold",
];

/// A server task of the removed quiz: the round, contest round and reward
/// scripts all call at least one quiz-only host. They stay in the selected
/// task IR as source data but are never run.
pub(super) fn is_removed_quiz_script(script: &IrScript) -> bool {
    script
        .instructions
        .iter()
        .any(|instruction| REMOVED_QUIZ_HOSTS.contains(&instruction.host_name.as_str()))
}

/// Durable 文采 (`m_QuestPoint`), still earned and spent outside the removed
/// quiz (e.g. 文曲星's 文采 exchange and the 元宵灯谜 答题纸).
pub(super) fn adjust_quest_points(player: &mut PlayerState, delta: i32) -> String {
    player.quest_points = player.quest_points.wrapping_add(delta).clamp(0, 1_000);
    if delta > 0 {
        xlqy3_shared::tr!("增加{}文采，目前总文采：{}", delta, player.quest_points)
    } else if delta < 0 {
        xlqy3_shared::tr!(
            "减少{}文采，目前总文采：{}",
            delta.wrapping_neg(),
            player.quest_points
        )
    } else {
        xlqy3_shared::tr!("目前总文采：{}", player.quest_points)
    }
}

pub(super) fn argument_variable(instruction: &IrInstruction, index: usize) -> Result<&str> {
    instruction
        .arguments
        .get(index)
        .and_then(IrArgument::variable)
        .ok_or_else(|| {
            anyhow!(
                "{} argument {} is not a variable",
                instruction.host_name,
                index
            )
        })
}

pub(super) fn argument_integer(
    instruction: &IrInstruction,
    index: usize,
    variables: &HashMap<String, i64>,
) -> Result<i64> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    if let Some(value) = argument.integer() {
        return Ok(value);
    }
    if let Some(variable) = argument.variable() {
        return Ok(*variables.get(variable).unwrap_or(&0));
    }
    bail!(
        "{} argument {} is not numeric",
        instruction.host_name,
        index
    )
}

pub(super) fn argument_integer_or(
    instruction: &IrInstruction,
    index: usize,
    variables: &HashMap<String, i64>,
    default: i64,
) -> Result<i64> {
    if instruction.arguments.get(index).is_none() {
        return Ok(default);
    }
    argument_integer(instruction, index, variables)
}

/// `GmFuncSetTaskVar` / `GmFuncSetTaskLog` (GameFunc.cpp:1407-1459) read
/// `GetParamVar` then `GetParamInt` from one cursor: the variable name ends
/// at the first non-`IsChar` byte and the integer scan skips to the next
/// digit. The selected `SetTaskVar($爱财如命==7)` (爱财如命一.txt:10-11)
/// therefore writes 7, which the IR keeps as a single raw argument.
pub(super) fn source_task_value_arguments(
    instruction: &IrInstruction,
    variables: &HashMap<String, i64>,
) -> Result<(String, i64)> {
    if let Some(name) = instruction.arguments.first().and_then(IrArgument::variable) {
        return Ok((
            name.to_string(),
            argument_integer(instruction, 1, variables)?,
        ));
    }
    let raw = match instruction.arguments.as_slice() {
        [argument] if argument.kind == "raw" => argument.raw.as_str(),
        _ => bail!("{} argument 0 is not a variable", instruction.host_name),
    };
    let (_, after_sign) = raw.split_once('$').ok_or_else(|| {
        anyhow!(
            "{} raw argument has no source variable",
            instruction.host_name
        )
    })?;
    let is_source_char =
        |value: char| value.is_ascii_alphanumeric() || !value.is_ascii() || "\\./".contains(value);
    let name: String = after_sign
        .chars()
        .take_while(|value| is_source_char(*value))
        .collect();
    anyhow::ensure!(
        !name.is_empty(),
        "{} raw argument has an empty source variable",
        instruction.host_name
    );
    let numeric: String = after_sign[name.len()..]
        .chars()
        .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
        .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
        .collect();
    Ok((name, numeric.parse::<i64>().unwrap_or(0)))
}

/// Replay `KsScript::GetParamInt`: skip bytes until the first ASCII digit or
/// sign, copy the consecutive digit/sign run, then use StrToIntDef(..., 0).
/// This intentionally treats quoted decimal text as numeric source input.
pub(super) fn source_scanned_integer_or(instruction: &IrInstruction, index: usize, default: i64) -> i64 {
    let Some(argument) = instruction.arguments.get(index) else {
        return default;
    };
    let numeric: String = argument
        .raw
        .chars()
        .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
        .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
        .collect();
    numeric.parse::<i64>().unwrap_or(0)
}

pub(super) fn source_use_item_value(
    instruction: &IrInstruction,
    variables: &HashMap<String, i64>,
) -> Result<i64> {
    if instruction
        .arguments
        .first()
        .is_some_and(|argument| argument.integer().is_some() || argument.variable().is_some())
    {
        return argument_integer(instruction, 0, variables);
    }

    // The selected `优质树苗` source uses full-width punctuation and passes a
    // stray string before the value. `KsScript::GetParamInt` scans forward to
    // the first signed decimal sequence, so retain that observable typo.
    let after_open = instruction
        .raw
        .split_once('(')
        .map(|(_, value)| value)
        .unwrap_or(instruction.raw.as_str());
    let numeric: String = after_open
        .chars()
        .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
        .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
        .collect();
    Ok(numeric.parse::<i64>().unwrap_or(0))
}

pub(super) fn source_string_argument(instruction: &IrInstruction, index: usize) -> Result<&str> {
    let argument = instruction
        .arguments
        .get(index)
        .ok_or_else(|| anyhow!("{} argument {} is missing", instruction.host_name, index))?;
    if let Some(value) = argument.string() {
        // The selected scanner stops at the closing quote even when a source
        // typo omits the following comma (for example `"铜镜"1`). The IR
        // retains that slice as `malformed-string`; recover only the exact
        // quoted prefix that the Windows `GetStr` routine consumes.
        return Ok(value.split('"').next().unwrap_or(value));
    }
    source_quoted_text(&argument.raw).ok_or_else(|| {
        anyhow!(
            "{} argument {} is not a source string",
            instruction.host_name,
            index
        )
    })
}

/// Replay consecutive selected-client `KmScript::GetParamStr` calls against
/// one shared CP936 cursor. A capped field advances one byte even if that byte
/// is still inside the quoted source field, matching `KmScript::GetStr`.
pub(super) fn source_capped_strings(
    instruction: &IrInstruction,
    parameter_sizes: &[usize],
) -> Result<Vec<String>> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(&instruction.raw);
    anyhow::ensure!(
        !had_errors,
        "{} source line is not representable in CP936",
        instruction.host_name
    );
    let bytes = encoded.as_ref();
    let mut position = instruction
        .raw
        .find('(')
        .map(|index| {
            let (prefix, _, _) = encoding_rs::GBK.encode(&instruction.raw[..=index]);
            prefix.len()
        })
        .unwrap_or(0);
    let mut values = Vec::with_capacity(parameter_sizes.len());
    for parameter_size in parameter_sizes {
        anyhow::ensure!(
            *parameter_size > 1,
            "source string buffer must retain payload and NUL"
        );
        while position < bytes.len() && bytes[position] != b'"' {
            position += 1;
        }
        if position >= bytes.len() {
            values.push(String::new());
            continue;
        }
        position += 1;
        let start = position;
        let mut remaining = parameter_size - 1;
        while position < bytes.len() && bytes[position] != b'"' {
            position += 1;
            remaining -= 1;
            if remaining == 0 {
                break;
            }
        }
        // A cap can cut the final double-byte character in half (欧冶子's
        // "60级装备升级至70级装备" keeps 18 bytes plus the lead byte of 装).
        // The Windows label is display-only and GetChoice returns the row
        // index, so drop only that dangling lead byte instead of aborting.
        let field = &bytes[start..position];
        let value = encoding_rs::GBK
            .decode_without_bom_handling_and_without_replacement(field)
            .or_else(|| {
                let (_, prefix) = field.split_last()?;
                encoding_rs::GBK.decode_without_bom_handling_and_without_replacement(prefix)
            })
            .ok_or_else(|| anyhow!("{} capped source field split CP936", instruction.host_name))?;
        values.push(value.into_owned());
        position = position.saturating_add(1);
    }
    Ok(values)
}

pub(super) fn source_choice_table_rows(
    script_id: &str,
    source_line: u32,
    sequence: u64,
    rows: &[[String; 3]],
) -> Vec<ChoiceTableRow> {
    rows.iter()
        .enumerate()
        .map(|(index, columns)| ChoiceTableRow {
            id: format!(
                "source-choice-table-row:{script_id}:{source_line}:{sequence}:{}",
                index + 1
            ),
            source_ordinal: i64::try_from(index + 1).expect("source table choice ordinal fits i64"),
            columns: columns.clone(),
        })
        .collect()
}

/// Replay the selected `GetParamStr` cursor behavior for the section/key pair
/// used by Get/Add/Set/DelTaskValue. Six shipped calls omit both quote pairs;
/// the first scan reaches NUL, so every later parameter scan also yields its
/// default rather than consuming the independently-tokenized IR arguments.
pub(super) fn source_task_value_key(instruction: &IrInstruction) -> Result<(String, String, bool)> {
    let Some(section_argument) = instruction.arguments.first() else {
        bail!("{} section argument is missing", instruction.host_name);
    };
    let section = if section_argument.string().is_some() {
        source_string_argument(instruction, 0)?.to_string()
    } else if section_argument.kind == "raw" {
        return Ok((String::new(), String::new(), true));
    } else {
        bail!(
            "{} section argument is not a source string",
            instruction.host_name
        );
    };

    let Some(key_argument) = instruction.arguments.get(1) else {
        bail!("{} key argument is missing", instruction.host_name);
    };
    let key = if key_argument.string().is_some() {
        source_string_argument(instruction, 1)?.to_string()
    } else if key_argument.kind == "raw" {
        return Ok((section, String::new(), true));
    } else {
        bail!(
            "{} key argument is not a source string",
            instruction.host_name
        );
    };
    Ok((section, key, false))
}

pub(super) fn source_scanned_string_argument(
    instruction: &IrInstruction,
    index: usize,
    missing_is_empty: bool,
) -> Result<String> {
    let Some(argument) = instruction.arguments.get(index) else {
        if missing_is_empty {
            return Ok(String::new());
        }
        bail!("{} argument {} is missing", instruction.host_name, index);
    };
    if let Some(value) = argument.string() {
        return Ok(value.split('"').next().unwrap_or(value).to_string());
    }
    // `KsScript::GetStr` scans forward for an opening quote. The selected
    // unquoted message typos therefore reach NUL and return an empty buffer;
    // they do not send the raw token retained by the IR diagnostic.
    if argument.kind == "raw" {
        return Ok(String::new());
    }
    bail!(
        "{} argument {} is not a source string",
        instruction.host_name,
        index
    )
}

/// Replay the two byte-oriented `GetParamStr` calls in the selected
/// `GmFuncSendMsgToMap`. The source script is UTF-8 and the legacy scanner
/// operates on its raw bytes, so the 19-byte map buffer may end mid-character.
pub(super) fn source_send_msg_to_map_parameters(raw: &str) -> (Vec<u8>, Vec<u8>) {
    fn scan(raw: &[u8], cursor: &mut usize, maximum: usize) -> Vec<u8> {
        while *cursor < raw.len() && raw[*cursor] != b'"' {
            *cursor += 1;
        }
        if *cursor < raw.len() {
            *cursor += 1;
        }
        let start = *cursor;
        let mut copied = 0usize;
        while *cursor < raw.len() && raw[*cursor] != b'"' && copied < maximum {
            *cursor += 1;
            copied += 1;
        }
        let value = raw[start..start + copied].to_vec();
        if *cursor < raw.len() && raw[*cursor] == b'"' {
            *cursor += 1;
        }
        value
    }

    let bytes = raw.as_bytes();
    let mut cursor = 0usize;
    let map_query = scan(bytes, &mut cursor, 19);
    let message_format = scan(bytes, &mut cursor, 79);
    (map_query, message_format)
}

/// Replay the two `GetParamStr(..., 20)` calls in the selected server
/// `GmFuncSendCommand`. Both buffers copy at most 19 raw UTF-8 source bytes
/// from one shared cursor, so a long Chinese parameter can end mid-codepoint.
pub(super) fn source_send_command_parameters(raw: &str) -> (Vec<u8>, Vec<u8>) {
    fn scan(raw: &[u8], cursor: &mut usize) -> Vec<u8> {
        while *cursor < raw.len() && raw[*cursor] != b'"' {
            *cursor += 1;
        }
        if *cursor < raw.len() {
            *cursor += 1;
        }
        let start = *cursor;
        let mut copied = 0usize;
        while *cursor < raw.len() && raw[*cursor] != b'"' && copied < 19 {
            *cursor += 1;
            copied += 1;
        }
        let value = raw[start..start + copied].to_vec();
        if *cursor < raw.len() && raw[*cursor] == b'"' {
            *cursor += 1;
        }
        value
    }

    let bytes = raw.as_bytes();
    let mut cursor = 0usize;
    let command = scan(bytes, &mut cursor);
    let parameter = scan(bytes, &mut cursor);
    (command, parameter)
}

/// `GetNpcNum` first scans a quoted string and then a `$` variable from the
/// same cursor. Six shipped 七夕 calls omit the quotes, so the first scan
/// reaches NUL and the second scan also yields the empty variable name. The
/// independently tokenized `$cy` must not receive the result.
pub(super) fn source_near_npc_arguments(instruction: &IrInstruction) -> Result<(String, String)> {
    if instruction
        .arguments
        .first()
        .is_some_and(|argument| argument.kind == "raw")
    {
        return Ok((String::new(), String::new()));
    }
    Ok((
        source_scanned_string_argument(instruction, 0, false)?,
        argument_variable(instruction, 1)?.to_string(),
    ))
}

pub(super) const SOURCE_DAY_NANOS: u64 = 86_400_000_000_000;

pub(super) fn source_clock_value(raw: &str) -> Option<u64> {
    let mut parts = raw.split(':');
    let hour = parts.next()?.parse::<u32>().ok()?;
    let minute = parts.next()?.parse::<u32>().ok()?;
    let second = parts.next().map_or(Some(0), |value| value.parse().ok())?;
    if parts.next().is_some() || minute > 59 || second > 59 {
        return None;
    }
    if hour == 24 {
        return (minute == 0 && second == 0).then_some(SOURCE_DAY_NANOS);
    }
    if hour > 23 {
        return None;
    }
    Some(u64::from(hour * 3_600 + minute * 60 + second) * 1_000_000_000)
}

pub(super) fn source_time_value(time: chrono::NaiveTime) -> u64 {
    u64::from(time.num_seconds_from_midnight()) * 1_000_000_000 + u64::from(time.nanosecond())
}

pub(super) fn source_time(raw: &str) -> Option<chrono::NaiveTime> {
    let mut parts = raw.split(':');
    let hour = parts.next()?.parse::<u32>().ok()?;
    let minute = parts.next()?.parse::<u32>().ok()?;
    let second = parts.next().map_or(Some(0), |value| value.parse().ok())?;
    if parts.next().is_some() {
        return None;
    }
    chrono::NaiveTime::from_hms_opt(hour, minute, second)
}

pub(super) fn source_date_or(raw: &str, fallback: chrono::NaiveDate) -> chrono::NaiveDate {
    source_date(raw).unwrap_or(fallback)
}

pub(super) fn source_date(raw: &str) -> Option<chrono::NaiveDate> {
    let mut parts = raw.split('-');
    let year = parts.next()?.parse::<i32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    chrono::NaiveDate::from_ymd_opt(year, month, day)
}

pub(super) fn source_date_time_or(raw: &str, fallback: chrono::NaiveDateTime) -> chrono::NaiveDateTime {
    let parsed = if let Some((date, time)) = raw.split_once(' ') {
        source_date(date).zip(source_time(time))
    } else {
        source_date(raw).map(|date| (date, chrono::NaiveTime::MIN))
    };
    parsed.map_or(fallback, |(date, time)| date.and_time(time))
}

pub(super) fn source_ordering(ordering: std::cmp::Ordering) -> i64 {
    match ordering {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    }
}

pub(super) fn source_datetime_string(value: chrono::NaiveDateTime) -> String {
    // The selected scripts immediately feed this value back into the same
    // Delphi parser. A stable source-compatible local representation avoids
    // depending on the host OS locale while retaining second precision.
    value.format("%Y-%-m-%-d %-H:%M:%S").to_string()
}

pub(super) fn source_elapsed_seconds(now: chrono::NaiveDateTime, raw: &str) -> i64 {
    let then = source_date_time_or(raw, now);
    let seconds = now.signed_duration_since(then).num_seconds();
    if seconds == i64::MIN {
        i64::MAX
    } else {
        seconds.abs()
    }
}

pub(super) fn source_strcmp(left: &str, right: &str) -> Result<i64> {
    let (left, _, left_errors) = encoding_rs::GBK.encode(left);
    let (right, _, right_errors) = encoding_rs::GBK.encode(right);
    anyhow::ensure!(
        !left_errors && !right_errors,
        "CompString input is not representable in source CP936"
    );
    let maximum = left.len().max(right.len());
    for index in 0..=maximum {
        let lhs = left.get(index).copied().unwrap_or(0);
        let rhs = right.get(index).copied().unwrap_or(0);
        if lhs != rhs {
            return Ok(i64::from(lhs) - i64::from(rhs));
        }
    }
    Ok(0)
}

pub(super) fn validate_source_input(value: &str, max_bytes: u16) -> Result<()> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(value);
    anyhow::ensure!(!had_errors, "source input is not representable in CP936");
    anyhow::ensure!(
        encoded.len() <= usize::from(max_bytes),
        "source input exceeds the {max_bytes}-byte CP936 limit"
    );
    Ok(())
}

/// Exact selected-server `IsValidName` byte classes used by the client
/// `SetTaskStr` -> `任务变量` command.
///
/// The browser input boundary already guarantees CP936 representation and the
/// source byte limit. This second command boundary is intentionally narrower:
/// ASCII letters/digits or GB2312 ideograph pairs B0A1..F7FE, excluding D7FC.
pub(crate) fn source_valid_task_string_value(value: &str) -> bool {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(value);
    if had_errors {
        return false;
    }
    let bytes = encoded.as_ref();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte.is_ascii_alphanumeric() {
            index += 1;
            continue;
        }
        let Some(&trail) = bytes.get(index + 1) else {
            return false;
        };
        if !(0xb0..=0xf7).contains(&byte)
            || !(0xa1..=0xfe).contains(&trail)
            || (byte == 0xd7 && trail == 0xfc)
        {
            return false;
        }
        index += 2;
    }
    true
}

pub(super) fn source_group_name_error(
    name: &str,
    player: &PlayerState,
    online: Option<&crate::world::SourceConnectionSnapshot>,
) -> Option<String> {
    let (encoded, _, had_errors) = encoding_rs::GBK.encode(name);
    let bytes = encoded.len();
    if bytes < 4 {
        return Some(xlqy3_shared::tr!("帮派名称太短").into());
    }
    if bytes > 10 {
        return Some(xlqy3_shared::tr!("帮派名称太长").into());
    }
    if !player.guild_name.is_empty() {
        return Some(xlqy3_shared::tr!("你已经在帮派里了").into());
    }
    // The source abuse-list term check is dropped for guild names, as for
    // character names (user decisions S10 and 2026-11-17).
    if had_errors || !source_valid_task_string_value(name) {
        return Some(xlqy3_shared::tr!("帮派名称不合法").into());
    }
    if online.is_some_and(|snapshot| snapshot.guilds.contains_key(name)) {
        return Some(xlqy3_shared::tr!("帮派名称已经存在").into());
    }
    None
}

/// Apply the selected `BuyItemAward(exp,numen,gold)` arithmetic after the
/// cash-shop producer has staged `m_KillNum`. The source wrapper clears the
/// continuation before awarding, so an attempt cannot be replayed.
pub(crate) fn apply_source_buy_item_award(
    player: &mut PlayerState,
    exp: i32,
    numen: i32,
    gold: i32,
) -> bool {
    let units = player.source_cash_award_units;
    player.source_cash_award_units = 0;
    if units == 0 {
        return false;
    }
    let exp_value = exp.wrapping_mul(units);
    let numen_value = numen.wrapping_mul(units);
    let gold_value = gold.wrapping_mul(units);
    let before_exp = player.exp;
    let before_numen = player.numen;
    let before_gold = player.gold;
    let (leveled_up, _) = xlqy3_shared::formulas::add_exp(player, i64::from(exp_value));
    player.numen = player.numen.saturating_add(numen_value).max(0);
    crate::gold::add_gold(&mut player.gold, i128::from(gold_value));
    before_exp != player.exp
        || before_numen != player.numen
        || before_gold != player.gold
        || leveled_up
}

pub(super) fn first_source_map_npc_anchor(
    map: &crate::world::MapInstance,
    display_name: &str,
) -> Option<(u16, u16)> {
    use xlqy3_shared::models::EntityKind;

    map.npcs
        .iter()
        .find(|npc| {
            npc.owner_name.is_empty()
                && !matches!(
                    npc.entity_kind,
                    EntityKind::Player | EntityKind::Pet | EntityKind::Summon
                )
                && npc.template.name == display_name
        })
        .map(|npc| (npc.x, npc.y))
}

pub(super) fn source_get_item_arguments(
    instruction: &IrInstruction,
    variables: &HashMap<String, i64>,
) -> Result<(String, u64, String)> {
    let name = source_string_argument(instruction, 0)?.to_string();
    // `KsScript::GetParamVar` (KsScript.cpp:596-616) scans forward to the
    // first `$` without regard to quotes, so the selected
    // `GetItem("封印的元神",1,"$fyys")` (千里江陵.txt:5, 曲径通幽.txt:3)
    // still writes `$fyys`. The client `KmScript::GetVar` scans the same way.
    let target = instruction
        .arguments
        .iter()
        .rev()
        .find_map(|argument| {
            argument.variable().or_else(|| {
                let text = match argument.kind.as_str() {
                    "string" => argument.string()?,
                    // `GetItem("金河图",1"$jht")` in 王难姑.txt.
                    "raw" => argument.raw.trim_end_matches('"'),
                    _ => return None,
                };
                let (_, name) = text.split_once('$')?;
                (!name.is_empty()).then_some(name)
            })
        })
        .ok_or_else(|| anyhow!("GetItem has no result variable"))?
        .to_string();
    let minimum = if instruction.arguments.len() >= 3 {
        if instruction.arguments[1].string().is_some() {
            // `KsScript::GetParamInt` does not mind the quotes of
            // `GetItem("破碗","1",$tmp)`, nor does the client's scanner.
            source_scanned_integer_or(instruction, 1, 0)
        } else {
            argument_integer(instruction, 1, variables)?
        }
    } else {
        // `KsScript::GetParamInt` scans forward from the closing quote and
        // therefore accepts the selected `GetItem("铜镜"1,$铜镜)` typo.
        let Some(first_quote) = instruction.raw.find('"') else {
            bail!("GetItem source has no opening quote");
        };
        let remainder = &instruction.raw[first_quote + 1..];
        let Some(second_quote) = remainder.find('"') else {
            bail!("GetItem source has no closing quote");
        };
        let after = &remainder[second_quote + 1..];
        let numeric: String = after
            .chars()
            .skip_while(|value| !value.is_ascii_digit() && *value != '+' && *value != '-')
            .take_while(|value| value.is_ascii_digit() || *value == '+' || *value == '-')
            .collect();
        numeric.parse::<i64>().unwrap_or(0)
    };
    Ok((name, u64::try_from(minimum.max(0))?, target))
}

pub(super) fn normalized_skill_id(source: &str) -> String {
    let normalized = source.trim().replace('\\', "/");
    let normalized = normalized.trim_start_matches('/');
    let normalized = normalized
        .strip_prefix("Skill/")
        .or_else(|| normalized.strip_prefix("skill/"))
        .unwrap_or(normalized);
    normalized
        .strip_suffix(".txt")
        .or_else(|| normalized.strip_suffix(".TXT"))
        .unwrap_or(normalized)
        .to_string()
}

