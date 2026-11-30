//! Offline source oracle: inspect every exact-name placement in declaration order.
//! This is not a server endpoint or a nearest-visible-entity lookup.
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use xlqy3_shared::proto::wrapper::xlqy3::proto as p;

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let file = args.next().context("expected map.fbs path")?;
    let name = args.next().context("expected exact NPC name")?;
    if args.next().is_some() || name.trim().is_empty() {
        bail!("expected map.fbs and one NPC name");
    }
    let bytes = std::fs::read(&file)?;
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(&bytes)?;
    let map = wrapper
        .msg_as_s2c_map_resource()
        .context("not a map resource")?;
    let matches = map.npc_placements().context("missing placements")?.iter().enumerate()
        .filter(|(_, row)| row.name() == Some(name.as_str()))
        .map(|(index,row)| serde_json::json!({"index":index,"name":name,"x":row.x(),"y":row.y(),"behavior":row.behavior().0}))
        .collect::<Vec<_>>();
    if matches.is_empty() {
        bail!("NPC absent from source map");
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&serde_json::json!({
            "schema":"xlqy.offline.npc-source.v1","file":file,"sha256":format!("{:x}",Sha256::digest(&bytes)),
            "map":map.map().context("missing map name")?,"exact_name":name,"first":matches[0],"matches":matches
        }))?
    );
    Ok(())
}
