use super::Snapshot;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: String,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct View {
    pub lines: Vec<Line>,
    pub controls_enabled: bool,
    pub feedback: String,
}

/// Exact UpdateStat/AddMemoStat order and labels; no wall-clock estimation.
pub fn project(stats: &Snapshot, ready: bool, pending: bool, feedback: &str) -> View {
    let mut lines = Vec::new();
    let mut add = |id: &str, text: String| {
        lines.push(Line {
            id: id.into(),
            text,
        })
    };
    let seconds = stats.running_ms / 1000;
    add("basic", crate::tr!("----------基本统计----------").into());
    add(
        "running",
        crate::tr!(
            "运行时间：{}小时{}分{}秒",
            seconds / 3600,
            seconds % 3600 / 60,
            seconds % 60
        ),
    );
    add("experience", crate::tr!("获得经验：{}", stats.experience));
    add("numen", crate::tr!("获得元神：{}", stats.numen));
    if seconds != 0 {
        // A wider intermediate preserves source integer truncation without overflow.
        add(
            "experience_hourly",
            crate::tr!(
                "平均每小时获得经验：{}",
                i128::from(stats.experience) * 3600 / i128::from(seconds)
            ),
        );
        add(
            "numen_hourly",
            crate::tr!(
                "平均每小时获得元神：{}",
                i128::from(stats.numen) * 3600 / i128::from(seconds)
            ),
        );
    }
    for (id, label, amount) in [
        ("kills", crate::tr!("杀怪数量"), stats.kills),
        ("pickup", crate::tr!("拾取数量"), stats.pickup_attempts),
        ("gather", crate::tr!("采集数量"), stats.gather_attempts),
        ("mining", crate::tr!("挖矿数量"), stats.mining_attempts),
        ("skinning", crate::tr!("剥取数量"), stats.skinning_attempts),
    ] {
        add(id, format!("{label}：{amount}"));
    }
    for (id, title, entries) in [
        ("items", crate::tr!("物品统计"), &stats.named_items),
        ("named_kills", crate::tr!("杀怪统计"), &stats.named_kills),
        ("uses", crate::tr!("使用物品"), &stats.named_uses),
    ] {
        add(id, format!("----------{title}----------"));
        for (index, entry) in entries.iter().enumerate() {
            add(
                &format!("{id}.{index}"),
                crate::tr!("{}：{}个", crate::i18n::display_name(&entry.name), entry.amount),
            );
        }
    }
    View {
        lines,
        controls_enabled: ready && !pending,
        feedback: feedback.into(),
    }
}
