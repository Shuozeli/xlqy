//! Compilers for PK rules, default quick bar, event calendar, old player gifts, and holiday gifts.

use crate::common::InputLoader;
use crate::schema::xlqy_3::world_tables as fb;
use anyhow::{bail, ensure, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PkRulesJson {
    format: String,
    version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    allow_feud: bool,
    red_name_value: i32,
    prison_pk_value: i32,
}

pub fn compile_pk_rules<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::PkRulesTable<'a>>> {
    let src: PkRulesJson = loader.read_json("social/pk.json")?;
    ensure!(
        src.format == "xlqy-pk-rules" && src.version == 1,
        "unsupported pk rules format/version"
    );
    let format = Some(b.create_string(&src.format));
    Ok(fb::PkRulesTable::create(
        b,
        &fb::PkRulesTableArgs {
            format,
            version: src.version,
            allow_feud: src.allow_feud,
            red_name_value: src.red_name_value,
            prison_pk_value: src.prison_pk_value,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuickBarSlotJson {
    key: String,
    skill_id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuickBarProfJson {
    profession: String,
    slots: Vec<QuickBarSlotJson>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct QuickBarFileJson {
    format: String,
    schema_version: u32,
    #[serde(rename = "provenance")]
    _provenance: BTreeMap<String, String>,
    professions: Vec<QuickBarProfJson>,
}

pub fn compile_default_quick_bar<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::DefaultQuickBarTable<'a>>> {
    let src: QuickBarFileJson = loader.read_json("skills/default_quick_bar.json")?;
    ensure!(
        src.format == "xlqy-default-quick-bar" && src.schema_version == 1,
        "unsupported default_quick_bar format/version"
    );
    let prof_offs: Vec<_> = src
        .professions
        .iter()
        .map(|p| {
            let slot_offs: Vec<_> = p
                .slots
                .iter()
                .map(|s| {
                    let key = Some(b.create_string(&s.key));
                    let skill_id = Some(b.create_string(&s.skill_id));
                    let name = Some(b.create_string(&s.name));
                    fb::QuickBarSlotTable::create(
                        b,
                        &fb::QuickBarSlotTableArgs {
                            key,
                            skill_id,
                            name,
                        },
                    )
                })
                .collect();
            let profession = Some(b.create_string(&p.profession));
            let slots = Some(b.create_vector(&slot_offs));
            fb::QuickBarProfessionTable::create(
                b,
                &fb::QuickBarProfessionTableArgs { profession, slots },
            )
        })
        .collect();
    let format = Some(b.create_string(&src.format));
    let professions = Some(b.create_vector(&prof_offs));
    Ok(fb::DefaultQuickBarTable::create(
        b,
        &fb::DefaultQuickBarTableArgs {
            format,
            schema_version: src.schema_version,
            professions,
        },
    ))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CalEventJson {
    id: String,
    enabled: bool,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    always_open: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CalMultJson {
    id: String,
    name: String,
    enabled: bool,
    kind: String,
    percent: u32,
    #[serde(default)]
    from: Option<String>,
    #[serde(default)]
    to: Option<String>,
    #[serde(default)]
    weekdays: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CalFileJson {
    format: String,
    version: u32,
    #[serde(rename = "provenance")]
    _provenance: String,
    events: Vec<CalEventJson>,
    multipliers: Vec<CalMultJson>,
}

pub fn compile_event_calendar<'a>(
    loader: &mut InputLoader<'_>,
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
) -> Result<flatbuffers::WIPOffset<fb::EventCalendarTable<'a>>> {
    let src: CalFileJson = loader.read_json("operations/event_calendar.json")?;
    ensure!(
        src.format == "xlqy-event-calendar" && src.version == 1,
        "unsupported event_calendar format/version"
    );
    let ev_offs: Vec<_> = src
        .events
        .iter()
        .map(|e| {
            let id = Some(b.create_string(&e.id));
            let from_date = e.from.as_deref().map(|s| b.create_string(s));
            let to_date = e.to.as_deref().map(|s| b.create_string(s));
            fb::CalendarEventTable::create(
                b,
                &fb::CalendarEventTableArgs {
                    id,
                    enabled: e.enabled,
                    from_date,
                    has_from_date: e.from.is_some(),
                    to_date,
                    has_to_date: e.to.is_some(),
                    always_open: e.always_open,
                },
            )
        })
        .collect();
    let mut mult_offs = Vec::with_capacity(src.multipliers.len());
    for m in &src.multipliers {
        let kind = match m.kind.as_str() {
            "kill_exp" => fb::CalendarMultiplierKind::KillExp,
            "kill_numen" => fb::CalendarMultiplierKind::KillNumen,
            "global_exp" => fb::CalendarMultiplierKind::GlobalExp,
            other => bail!("unknown multiplier kind '{other}'"),
        };
        let mut days = Vec::with_capacity(m.weekdays.len());
        for d in &m.weekdays {
            days.push(match d.as_str() {
                "mon" => fb::CalendarWeekday::Mon,
                "tue" => fb::CalendarWeekday::Tue,
                "wed" => fb::CalendarWeekday::Wed,
                "thu" => fb::CalendarWeekday::Thu,
                "fri" => fb::CalendarWeekday::Fri,
                "sat" => fb::CalendarWeekday::Sat,
                "sun" => fb::CalendarWeekday::Sun,
                other => bail!("unknown weekday '{other}'"),
            });
        }
        let id = Some(b.create_string(&m.id));
        let name = Some(b.create_string(&m.name));
        let from_date = m.from.as_deref().map(|s| b.create_string(s));
        let to_date = m.to.as_deref().map(|s| b.create_string(s));
        let weekdays = Some(b.create_vector(&days));
        mult_offs.push(fb::CalendarMultiplierTable::create(
            b,
            &fb::CalendarMultiplierTableArgs {
                id,
                name,
                enabled: m.enabled,
                kind,
                percent: m.percent,
                from_date,
                has_from_date: m.from.is_some(),
                to_date,
                has_to_date: m.to.is_some(),
                weekdays,
            },
        ));
    }
    let format = Some(b.create_string(&src.format));
    let events = Some(b.create_vector(&ev_offs));
    let multipliers = Some(b.create_vector(&mult_offs));
    Ok(fb::EventCalendarTable::create(
        b,
        &fb::EventCalendarTableArgs {
            format,
            version: src.version,
            events,
            multipliers,
        },
    ))
}

