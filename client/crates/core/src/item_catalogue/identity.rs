use crate::ItemDef;

/// Display names and array positions are not item identities. An absent or
/// duplicated ID is unresolved, never permission to borrow another icon.
pub fn definition_by_id<'a>(definitions: &'a [ItemDef], id: &str) -> Option<&'a ItemDef> {
    if id.is_empty() {
        return None;
    }
    let mut matches = definitions
        .iter()
        .filter(|definition| definition.definition_id == id);
    let first = matches.next()?;
    matches.next().is_none().then_some(first)
}
