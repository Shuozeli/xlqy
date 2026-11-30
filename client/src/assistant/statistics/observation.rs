use serde::{ser::SerializeStruct, Serialize, Serializer};
use xlqy_core::assistant::statistics::{NamedCount, Snapshot};

/// Only the observation adapter knows serde; the domain stays dependency-free.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Published(pub Snapshot);

impl std::ops::Deref for Published {
    type Target = Snapshot;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[derive(Serialize)]
struct Named<'a> {
    name: &'a str,
    amount: u64,
}

fn named(rows: &[NamedCount]) -> Vec<Named<'_>> {
    rows.iter()
        .map(|row| Named {
            name: row.name.as_str(),
            amount: row.amount,
        })
        .collect()
}

impl Serialize for Published {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = &self.0;
        let mut out = serializer.serialize_struct("AssistantStatistics", 14)?;
        out.serialize_field("sequence", &value.sequence)?;
        out.serialize_field("running_ms", &value.running_ms)?;
        out.serialize_field("combat_ms", &value.combat_ms)?;
        out.serialize_field("kills", &value.kills)?;
        out.serialize_field("deaths", &value.deaths)?;
        out.serialize_field("experience", &value.experience)?;
        out.serialize_field("numen", &value.numen)?;
        out.serialize_field("pickup_attempts", &value.pickup_attempts)?;
        out.serialize_field("gather_attempts", &value.gather_attempts)?;
        out.serialize_field("mining_attempts", &value.mining_attempts)?;
        out.serialize_field("skinning_attempts", &value.skinning_attempts)?;
        out.serialize_field("named_items", &named(&value.named_items))?;
        out.serialize_field("named_kills", &named(&value.named_kills))?;
        out.serialize_field("named_uses", &named(&value.named_uses))?;
        out.end()
    }
}
