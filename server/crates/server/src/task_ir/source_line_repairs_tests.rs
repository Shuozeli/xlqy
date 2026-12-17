//! Lines of the selected scripts that are repaired when the IR is loaded.

use super::source_line_repairs::{
    ADVERT, ADVERT_SCRIPTS, CLASS_CHANGE_SCRIPT, CLASS_CHANGE_SOURCE, CLASS_CHANGE_TEXT, FAREWELL,
    FISHERMAN_SCRIPT,
};
use super::*;

fn catalogue() -> TaskIrCatalogue {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    TaskIrCatalogue::load(&data).expect("task IR")
}

#[test]
fn no_script_speaks_the_advertisement() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let spoken = catalogue
        .client_scripts
        .iter()
        .flat_map(|script| &script.instructions)
        .filter(|instruction| instruction.op == "dialogue" && instruction.text.contains(ADVERT))
        .count();

    // Assert
    assert_eq!(spoken, 0);
}

#[test]
fn the_class_elders_go_from_the_greeting_straight_to_their_menu() {
    for id in ADVERT_SCRIPTS {
        // Arrange
        let catalogue = catalogue();
        let script = catalogue.script(id).expect("elder script");
        let advert = script
            .instructions
            .iter()
            .position(|instruction| instruction.raw.contains(ADVERT))
            .expect("source line is kept as a comment");

        // Act
        let around = [advert - 1, advert, advert + 1].map(|at| script.instructions[at].op.as_str());

        // Assert
        assert_eq!(around, ["dialogue", "comment", "choice_prompt"], "{id}");
    }
}

#[test]
fn the_player_says_goodbye_to_the_fisherman() {
    // Arrange
    let catalogue = catalogue();
    let script = catalogue
        .script(FISHERMAN_SCRIPT)
        .expect("fisherman script");

    // Act
    let farewell = script
        .instructions
        .iter()
        .find(|instruction| instruction.text == FAREWELL)
        .expect("farewell line");

    // Assert
    assert_eq!(
        (farewell.speaker.as_str(), farewell.portrait.as_str()),
        ("主角", "主角")
    );
}

#[test]
fn the_class_change_pill_says_that_the_new_skills_are_learned() {
    // Arrange
    let catalogue = catalogue();

    // Act
    let script = catalogue.script(CLASS_CHANGE_SCRIPT).expect("pill script");
    let says = |text: &str| script.instructions.iter().any(|line| line.text == text);

    // Assert
    assert!(says(CLASS_CHANGE_TEXT));
    assert!(!says(CLASS_CHANGE_SOURCE));
}
