//! Build-time: source map-transition traps → `PORTAL_LINKS` Rust table.

use std::fmt::Write as _;
use std::path::Path;

type Error = Box<dyn std::error::Error>;

/// Region portals with a plain transition and a destination map; the trap
/// point is the centre of the source quad.
pub fn write(catalogue: &Path, output: &Path) -> Result<(), Error> {
    let raw = std::fs::read(catalogue)?;
    let root: serde_json::Value = serde_json::from_slice(&raw)?;
    if root["version"].as_u64() != Some(1) {
        return Err("unsupported portal catalogue version".into());
    }
    let regions = root["regions"].as_array().ok_or("regions missing")?;
    let mut table =
        String::from("pub(crate) static PORTAL_LINKS: &[(&str, i32, i32, &str, bool)] = &[\n");
    for region in regions {
        if region["action_kind"] != "transition" {
            continue;
        }
        let (Some(map), Some(to)) = (
            region["map"].as_str(),
            region["destination"]["map"].as_str(),
        ) else {
            continue;
        };
        let quad = region["quad"].as_array().ok_or("quad missing")?;
        if quad.len() != 4 {
            return Err(format!("portal {map}: quad must have four points").into());
        }
        let mut sum = (0i64, 0i64);
        for point in quad {
            sum.0 += point[0].as_i64().ok_or("quad x")?;
            sum.1 += point[1].as_i64().ok_or("quad y")?;
        }
        let gated = region["requirements"]
            .as_object()
            .is_some_and(|requirements| !requirements.is_empty());
        writeln!(
            table,
            "    ({map:?}, {}, {}, {to:?}, {gated}),",
            sum.0 / 4,
            sum.1 / 4
        )?;
    }
    table.push_str("];\n");
    std::fs::write(output, table)?;
    Ok(())
}
