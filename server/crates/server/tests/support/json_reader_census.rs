//! Count production tokens, excluding only items explicitly marked cfg(test).
//! Other conditional configurations remain counted; unfamiliar syntax fails closed.
use quote::ToTokens;
use syn::{Attribute, Item};

fn attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(item) => &item.attrs,
        Item::Enum(item) => &item.attrs,
        Item::ExternCrate(item) => &item.attrs,
        Item::Fn(item) => &item.attrs,
        Item::ForeignMod(item) => &item.attrs,
        Item::Impl(item) => &item.attrs,
        Item::Macro(item) => &item.attrs,
        Item::Mod(item) => &item.attrs,
        Item::Static(item) => &item.attrs,
        Item::Struct(item) => &item.attrs,
        Item::Trait(item) => &item.attrs,
        Item::TraitAlias(item) => &item.attrs,
        Item::Type(item) => &item.attrs,
        Item::Union(item) => &item.attrs,
        Item::Use(item) => &item.attrs,
        _ => panic!("unsupported Rust item in JSON reader census"),
    }
}

fn test_only(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        attr.path().is_ident("cfg")
            && attr
                .parse_args::<syn::Path>()
                .is_ok_and(|path| path.is_ident("test"))
    })
}

fn count_item(item: &Item) -> usize {
    if test_only(attributes(item)) {
        return 0;
    }
    if let Item::Mod(module) = item {
        if let Some((_, items)) = &module.content {
            return items.iter().map(count_item).sum();
        }
    }
    // Token rendering removes comments but preserves identifiers and string
    // literals. cfg(test) methods inside an impl are conservatively counted.
    let tokens = item.to_token_stream().to_string();
    tokens.match_indices("serde_json").count() + tokens.match_indices(".json").count()
}

pub fn production_occurrences(source: &str) -> usize {
    let file = syn::parse_file(source).expect("invalid Rust source in JSON reader census");
    if test_only(&file.attrs) {
        return 0;
    }
    file.items.iter().map(count_item).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_reader_is_counted_but_comments_are_not() {
        // Arrange
        let source = "// serde_json .json\nfn load() { serde_json::from_str(\"items.json\"); }";
        // Act
        let count = production_occurrences(source);
        // Assert
        assert_eq!(count, 2);
    }

    #[test]
    fn commented_test_guard_cannot_hide_a_production_reader() {
        // Arrange
        let source = "// #[cfg(test)]\nfn load() { serde_json::from_str(\"items.json\"); }";
        // Act
        let count = production_occurrences(source);
        // Assert
        assert_eq!(count, 2);
    }

    #[test]
    #[should_panic(expected = "invalid Rust source in JSON reader census")]
    fn malformed_source_fails_closed_instead_of_reporting_no_readers() {
        // Arrange / Act / Assert
        production_occurrences("fn broken( {");
    }

    #[test]
    fn only_explicit_test_configuration_is_excluded() {
        for (cfg, expected) in [("test", 0), ("not(test)", 2), ("feature = \"debug\"", 2)] {
            // Arrange
            let source = format!("#[cfg({cfg})] fn read() {{ serde_json::from_str(\"a.json\"); }}");
            // Act
            let count = production_occurrences(&source);
            // Assert
            assert_eq!(count, expected);
        }
    }

    #[test]
    fn nested_test_module_is_excluded_without_hiding_its_production_sibling() {
        // Arrange
        let source = "mod production { fn load() { serde_json::from_str(\"a.json\"); }
            #[cfg(test)] mod tests { fn fixture() { serde_json::from_str(\"b.json\"); } } }";
        // Act
        let count = production_occurrences(source);
        // Assert
        assert_eq!(count, 2);
    }

    #[test]
    fn test_named_module_without_cfg_is_not_exempt() {
        // Arrange
        let source = "mod tests { fn read() { serde_json::from_str(\"a.json\"); } }";
        // Act
        let count = production_occurrences(source);
        // Assert
        assert_eq!(count, 2);
    }

    #[test]
    fn explicit_file_test_guard_is_recognized_but_other_configurations_are_counted() {
        for (cfg, expected) in [("test", 0), ("not(test)", 2)] {
            // Arrange
            let source =
                format!("#![cfg({cfg})] fn fixture() {{ serde_json::from_str(\"a.json\"); }}");
            // Act
            let count = production_occurrences(&source);
            // Assert
            assert_eq!(count, expected);
        }
    }
}
