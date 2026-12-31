//! `KsScript::GetParamStr` finds a name behind whatever stands before it.

use super::*;

/// Eight lines have a doubled bracket, one a `$` before the quote.
#[test]
fn a_name_in_quotes_is_found_behind_a_bracket() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
    let scripts = catalogue.server_scripts.iter();
    let odd = scripts
        .chain(&catalogue.client_scripts)
        .flat_map(|script| &script.instructions)
        .filter(|line| {
            let first = line.arguments.first();
            first.is_some_and(|a| a.kind == "raw" && a.raw.contains('"'))
        });

    // Act
    let names: Vec<_> = odd
        .map(|line| {
            let text = source_string_argument(line, 0).expect(&line.raw);
            (text, argument_name_or_string(line, 0).expect(&line.raw))
        })
        .collect();

    // Assert
    assert_eq!(names.len(), 9);
    for (text, name) in names {
        assert_eq!(text, name);
        assert!(
            !text.is_empty() && !text.contains(['(', '"', '$']),
            "{text}"
        );
    }
}

#[test]
fn a_name_without_quotes_is_still_refused() {
    // Act
    let found = ["(尸骨", "\"", "(\"\"", ""].map(source_quoted_text);

    // Assert
    assert_eq!(found, [None; 4]);
}
