//! Unit tests for the `.xlqy` DSL lexer, parser, lowering, static checker,
//! and mechanical decompiler.

use crate::dsl::checker::{allows_batch, TrRegistry};
use crate::dsl::compile_dsl_source;
use crate::dsl::decompile_and_verify;

#[test]
fn safe_on_use_is_non_consuming_by_default_and_guards_early_returns() {
    let src = r#"
on_use item("被禁锢的元神") {
    GetTaskLog($【八仙】杀死猪精)
    if ($【八仙】杀死猪精 != 0) {
        SendMsgToSpc(tr("baxian.already_freed", "已经解封过韩湘子元神，无需重复使用"))
        return
    }
    GetItem(item("黑曜石"), 1, $Hys)
    if ($Hys < 1) {
        SendMsgToSpc(tr("baxian.need_obsidian", "背包中需要有黑曜石才能解除元神禁锢"))
        return
    }
    consume_self()
    TakeItem(item("黑曜石"), 1)
    GiveItem(item("韩湘子元神"), 1)
    SetTaskLog($【八仙】杀死猪精, 1)
    SendMsgToSpc(tr("baxian.freed_ok", "已解除禁锢，获得韩湘子元神"))
}
"#;
    let mut tr = TrRegistry::default();
    let compiled = compile_dsl_source(src, &mut tr).expect("compile safe on_use");
    assert_eq!(compiled.script.runtime, "server");
    assert_eq!(compiled.script.id, r"task\物品\被禁锢的元神.txt");
    assert_eq!(tr.entries.len(), 3);
    assert_eq!(
        tr.entries.get("baxian.freed_ok").map(String::as_str),
        Some("已解除禁锢，获得韩湘子元神")
    );
    assert!(!compiled.report.allows_batch);

    // Every early return before consume_self() must be preceded by UseItem(0).
    let ins = &compiled.script.instructions;
    let returns: Vec<usize> = ins
        .iter()
        .enumerate()
        .filter(|(_, i)| i.op == "return")
        .map(|(idx, _)| idx)
        .collect();
    assert_eq!(returns.len(), 2);
    for ret_idx in returns {
        let prev = &ins[ret_idx - 1];
        assert_eq!(prev.op, "host_call");
        assert_eq!(prev.host_name, "UseItem");
        assert_eq!(prev.arguments[0].value.as_i64(), Some(0));
    }
    // And consume_self() emitted UseItem(1) before TakeItem.
    assert!(ins.iter().any(|i| i.op == "host_call"
        && i.host_name == "UseItem"
        && i.arguments[0].value.as_i64() == Some(1)));
}

#[test]
fn safe_on_use_fallthrough_without_consume_emits_use_item_zero() {
    let src = r#"
on_use item("提示符") {
    SendMsgToSpc("仅提示，不消耗")
}
"#;
    let mut tr = TrRegistry::default();
    let compiled = compile_dsl_source(src, &mut tr).expect("compile");
    let ins = &compiled.script.instructions;
    let end_idx = ins.iter().position(|i| i.op == "end_proc").unwrap();
    let before_end = &ins[end_idx - 1];
    assert_eq!(before_end.host_name, "UseItem");
    assert_eq!(before_end.arguments[0].value.as_i64(), Some(0));
}

#[test]
fn static_checker_rejects_raw_use_item_in_safe_on_use() {
    let src = r#"
on_use item("测试道具") {
    UseItem(0)
    return
}
"#;
    let mut tr = TrRegistry::default();
    let err = compile_dsl_source(src, &mut tr).unwrap_err();
    assert!(
        err.to_string().contains("raw UseItem()"),
        "unexpected error: {err}"
    );
}

#[test]
fn static_checker_rejects_accidental_consume_before_early_return() {
    let src = r#"
on_use item("危险道具") {
    consume_self()
    GetLevel($L)
    if ($L < 30) {
        SendMsgToSpc("等级不足")
        return
    }
    AddExp(1000)
}
"#;
    let mut tr = TrRegistry::default();
    let err = compile_dsl_source(src, &mut tr).unwrap_err();
    assert!(
        err.to_string().contains("early return immediately after consume_self()"),
        "unexpected error: {err}"
    );
}

#[test]
fn static_checker_rejects_duplicate_proc_and_undefined_call_and_tr_conflict() {
    let dup_proc = r#"
script server "test\\dup.txt" {
    proc Main { return }
    proc Main { return }
}
"#;
    assert!(compile_dsl_source(dup_proc, &mut TrRegistry::default()).is_err());

    let missing_call = r#"
script server "test\\missing.txt" {
    proc Main { call DoesNotExist }
}
"#;
    assert!(compile_dsl_source(missing_call, &mut TrRegistry::default()).is_err());

    let conflict_tr = r#"
script server "test\\tr.txt" {
    SendMsgToSpc(tr("k.one", "文案甲"))
    SendMsgToSpc(tr("k.one", "文案乙"))
}
"#;
    assert!(compile_dsl_source(conflict_tr, &mut TrRegistry::default()).is_err());
}

#[test]
fn structured_choose_and_if_else_lower_cleanly() {
    let src = r#"
on_talk npc("杭州城/藏仙") {
    say("藏仙", tr("cangxian.greet", "可以用魔魄向我兑换奖励。"), portrait = "\\Head\\天宫\\055.Img")
    choose(speaker = "藏仙", portrait = "\\Head\\天宫\\055.Img", into = $Se) {
        option tr("cangxian.one", "兑换1个") => {
            run_task("\\Task\\宝洞\\魔魄奖励.txt")
        }
        option tr("common.leave", "离开") => return
    }
    if ($Se == 1) {
        SendMsgToSpc("已选择1")
    } else {
        SendMsgToSpc("未选择1")
    }
}
"#;
    let mut tr = TrRegistry::default();
    let compiled = compile_dsl_source(src, &mut tr).expect("compile choose + if/else");
    assert_eq!(compiled.script.runtime, "client");
    assert_eq!(tr.entries.len(), 3);
    assert!(compiled
        .script
        .instructions
        .iter()
        .any(|i| i.op == "choice_prompt" && i.choices.len() == 2));
    assert!(compiled
        .script
        .instructions
        .iter()
        .any(|i| i.op == "read_choice" && i.target.name == "Se"));
    // else lowered to inverted `!=`
    assert!(compiled
        .script
        .instructions
        .iter()
        .any(|i| i.op == "if" && i.operator.normalized == "!="));
}

#[test]
fn allows_batch_derives_statically_for_exp_pill_and_rejects_teleport() {
    let pill = r#"
on_use item("经验丹") {
    consume_self()
    AddEffect("\\Skill\\效果\\任务\\002.txt")
    AddExp(5000000)
}
"#;
    let compiled_pill = compile_dsl_source(pill, &mut TrRegistry::default()).unwrap();
    assert!(allows_batch(&compiled_pill.script));
    assert!(compiled_pill.report.allows_batch);

    let scroll = r#"
on_use item("回城符") {
    consume_self()
    ChangeMap("杭州城", 100, 100)
}
"#;
    let compiled_scroll = compile_dsl_source(scroll, &mut TrRegistry::default()).unwrap();
    assert!(!allows_batch(&compiled_scroll.script));

    // Round-trip decompile -> recompile check
    let decompiled = decompile_and_verify(&compiled_pill.script).expect("round trip");
    assert!(decompiled.contains("on_use item(\"经验丹\")"));
}
