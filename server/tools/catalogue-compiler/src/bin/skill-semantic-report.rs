//! Review-only HTML/TSV report decoded from the compiled skill FlatBuffer.

use anyhow::{bail, Context, Result};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

#[derive(Clone)]
struct OutcomeRow {
    kind: &'static str,
    channel: &'static str,
    operation: &'static str,
    lifecycle: &'static str,
    value_source: &'static str,
}

struct SkillRow {
    id: String,
    name: String,
    profession: String,
    school: String,
    activation: &'static str,
    function: &'static str,
    target: &'static str,
    delivery: &'static str,
    outcomes: Vec<OutcomeRow>,
}

fn text(value: Option<&str>) -> String {
    value.unwrap_or_default().to_owned()
}

fn variant(value: Option<&'static str>) -> &'static str {
    value.unwrap_or("INVALID")
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn tsv(value: &str) -> String {
    value.replace(['\t', '\r', '\n'], " ")
}

fn load(path: &Path) -> Result<(u32, Vec<SkillRow>)> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let catalogue = flatbuffers::size_prefixed_root::<p::SkillCatalogueStorage>(&bytes)
        .context("decode compiled skill catalogue")?;
    let skills = catalogue.skills().context("catalogue has no skills")?;
    let mut rows = Vec::new();

    for skill in skills {
        let profession = text(skill.profession());
        if !matches!(profession.as_str(), "释家" | "道家" | "儒家" | "生活") {
            continue;
        }
        let semantic = skill
            .semantic()
            .with_context(|| format!("{} has no semantic plan", text(skill.id())))?;
        let outcomes = semantic
            .outcomes()
            .with_context(|| format!("{} has no outcomes", text(skill.id())))?
            .iter()
            .map(|outcome| OutcomeRow {
                kind: variant(outcome.kind().variant_name()),
                channel: variant(outcome.channel().variant_name()),
                operation: variant(outcome.operation().variant_name()),
                lifecycle: variant(outcome.lifecycle().variant_name()),
                value_source: variant(outcome.value_source().variant_name()),
            })
            .collect::<Vec<_>>();
        rows.push(SkillRow {
            id: text(skill.id()),
            name: text(skill.name()),
            profession,
            school: text(skill.school()),
            activation: variant(semantic.activation().variant_name()),
            function: variant(semantic.function().variant_name()),
            target: variant(semantic.target().variant_name()),
            delivery: variant(semantic.delivery().variant_name()),
            outcomes,
        });
    }
    rows.sort_by(|left, right| left.id.cmp(&right.id));
    if rows.len() != 166 {
        bail!("expected 166 player skills, decoded {}", rows.len());
    }
    Ok((catalogue.schema_version(), rows))
}

fn write_report(output: &Path, schema_version: u32, rows: &[SkillRow]) -> Result<()> {
    std::fs::create_dir_all(output).with_context(|| format!("create {}", output.display()))?;
    let mut kinds = BTreeMap::<&str, usize>::new();
    let mut deliveries = BTreeMap::<&str, usize>::new();
    let mut outcome_count = 0usize;
    let mut composite_count = 0usize;
    for row in rows {
        *deliveries.entry(row.delivery).or_default() += 1;
        outcome_count += row.outcomes.len();
        composite_count += usize::from(row.outcomes.len() > 1);
        for outcome in &row.outcomes {
            *kinds.entry(outcome.kind).or_default() += 1;
        }
    }

    let mut body = String::new();
    for row in rows {
        let search = format!(
            "{} {} {} {} {} {} {}",
            row.id,
            row.name,
            row.profession,
            row.school,
            row.function,
            row.delivery,
            row.outcomes
                .iter()
                .map(|item| item.kind)
                .collect::<Vec<_>>()
                .join(" ")
        );
        write!(
            body,
            "<tr data-search=\"{}\" data-profession=\"{}\" data-function=\"{}\" data-outcomes=\"{}\"><td><code>{}</code><br><strong>{}</strong></td><td>{} / {}</td><td><span class=\"tag\">{}</span> <span class=\"tag\">{}</span><br><small>target: {}<br>delivery: {}</small></td><td>",
            escape(&search.to_lowercase()), escape(&row.profession), row.function,
            row.outcomes.len(), escape(&row.id), escape(&row.name), escape(&row.profession),
            escape(&row.school), row.activation, row.function, row.target, row.delivery,
        )?;
        for outcome in &row.outcomes {
            write!(
                body,
                "<div class=\"outcome\"><strong>{}</strong> <span>{}</span><br><small>{} · {} · value: {}</small></div>",
                outcome.kind, outcome.channel, outcome.operation, outcome.lifecycle,
                outcome.value_source,
            )?;
        }
        body.push_str("</td></tr>");
    }

    let kind_cards = kinds
        .iter()
        .map(|(name, count)| {
            format!("<article><strong>{count}</strong><span>{name}</span></article>")
        })
        .collect::<String>();
    let delivery_rows = deliveries
        .iter()
        .map(|(name, count)| format!("<tr><td>{name}</td><td>{count}</td></tr>"))
        .collect::<String>();
    let professions = ["释家", "道家", "儒家", "生活"]
        .iter()
        .map(|name| format!("<option>{name}</option>"))
        .collect::<String>();

    let html = format!(
        r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>XLQY 166 技能 Typed Outcomes</title>
<style>:root{{color-scheme:dark}}body{{margin:24px;background:#0d1117;color:#e6edf3;font:14px/1.5 system-ui,sans-serif}}h1,h2{{margin-bottom:8px}}.note{{padding:14px;border:1px solid #2f81f7;border-radius:9px;background:#161b22;margin:12px 0}}.counts{{display:grid;grid-template-columns:repeat(6,minmax(120px,1fr));gap:8px;margin:14px 0}}.counts article{{padding:10px;border:1px solid #30363d;border-radius:8px;background:#161b22}}.counts strong{{display:block;font-size:22px}}.counts span,small{{color:#9da7b3}}.table{{max-height:800px;overflow:auto;border:1px solid #30363d;margin:10px 0 22px}}table{{width:100%;border-collapse:collapse}}th,td{{padding:8px;border-bottom:1px solid #30363d;text-align:left;vertical-align:top}}th{{position:sticky;top:0;background:#21262d;z-index:1}}.tag{{display:inline-block;padding:1px 7px;margin:1px;border-radius:10px;background:#283442}}.outcome{{display:inline-block;min-width:210px;padding:6px 8px;margin:2px;border-left:3px solid #3fb950;background:#17251c}}.outcome span{{color:#79c0ff}}.controls{{position:sticky;top:0;z-index:2;background:#0d1117;padding:9px 0}}input,select{{padding:7px;background:#161b22;color:#eee;border:1px solid #484f58;margin-right:6px}}code{{color:#79c0ff}}@media(max-width:900px){{.counts{{grid-template-columns:repeat(2,1fr)}}}}</style>
<h1>XLQY 166 技能 Typed Outcomes</h1>
<section class="note"><strong>数据来源：实际解码 data/skills/catalogue.fbs</strong><p>schema v{schema_version} · {skills} 个玩家技能 · {outcomes} 个 outcome · {composites} 个复合技能。这里显示的是 FlatBuffers 二进制中的最终 typed plan，不是从名称或描述二次猜测。</p></section>
<h2>Outcome kind 分布</h2><div class="counts">{kind_cards}</div>
<details><summary>查看 16 种 delivery 分布</summary><table><tbody>{delivery_rows}</tbody></table></details>
<h2>逐技能明细</h2><div class="controls"><input id="q" placeholder="技能名 / ID / outcome"><select id="profession"><option value="">全部职业</option>{professions}</select><select id="compound"><option value="">全部技能</option><option value="1">复合技能</option><option value="0">单 outcome</option></select><span id="shown"></span></div>
<div class="table"><table><thead><tr><th>技能</th><th>职业 / 流派</th><th>语义头</th><th>Typed outcomes</th></tr></thead><tbody id="skills">{body}</tbody></table></div>
<p>下载：<a href="typed-outcomes.tsv">完整 TSV</a></p>
<script>const rows=[...document.querySelectorAll('#skills tr')],q=document.querySelector('#q'),p=document.querySelector('#profession'),c=document.querySelector('#compound'),shown=document.querySelector('#shown');function filter(){{let n=0;for(const row of rows){{const count=Number(row.dataset.outcomes),compound=!c.value||(c.value==='1'?count>1:count===1),ok=(!q.value||row.dataset.search.includes(q.value.toLowerCase()))&&(!p.value||row.dataset.profession===p.value)&&compound;row.hidden=!ok;if(ok)n++}}shown.textContent=n+' / '+rows.length}}q.oninput=p.onchange=c.onchange=filter;filter()</script></html>"#,
        skills = rows.len(),
        outcomes = outcome_count,
        composites = composite_count,
    );
    std::fs::write(output.join("index.html"), html).context("write HTML report")?;

    let mut table = String::from("id\tname\tprofession\tschool\tactivation\tfunction\ttarget\tdelivery\toutcome_index\tkind\tchannel\toperation\tlifecycle\tvalue_source\n");
    for row in rows {
        for (index, outcome) in row.outcomes.iter().enumerate() {
            writeln!(
                table,
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                tsv(&row.id),
                tsv(&row.name),
                tsv(&row.profession),
                tsv(&row.school),
                row.activation,
                row.function,
                row.target,
                row.delivery,
                index + 1,
                outcome.kind,
                outcome.channel,
                outcome.operation,
                outcome.lifecycle,
                outcome.value_source,
            )?;
        }
    }
    std::fs::write(output.join("typed-outcomes.tsv"), table).context("write TSV report")?;
    println!(
        "decoded {} player skills and {} outcomes from schema v{} into {}",
        rows.len(),
        outcome_count,
        schema_version,
        output.display()
    );
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args
        .next()
        .map(PathBuf::from)
        .context("usage: skill-semantic-report <catalogue.fbs> <output-directory>")?;
    let output = args
        .next()
        .map(PathBuf::from)
        .context("missing output directory")?;
    if args.next().is_some() {
        bail!("unexpected extra argument");
    }
    let (schema_version, rows) = load(&input)?;
    write_report(&output, schema_version, &rows)
}
