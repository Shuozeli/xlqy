use super::*;

#[test]
fn every_topic_has_one_row_and_every_row_a_topic() {
    // Arrange
    let mut rows: Vec<_> = rows().map(|(id, ..)| id).collect();
    let mut topics: Vec<_> = GuideTopic::ALL.into_iter().map(GuideTopic::id).collect();

    // Act
    rows.sort_unstable();
    topics.sort_unstable();

    // Assert
    assert_eq!(rows, topics);
}

#[test]
fn every_address_is_a_page_of_the_guide_in_ascii() {
    for topic in GuideTopic::ALL {
        // Act
        let url = url(topic);

        // Assert: `desktop/electron/guide_page.js` lets nothing else out.
        let rest = url.strip_prefix(GUIDE_BASE).expect("below the guide");
        let (page, anchor) = rest.split_once("/#").unwrap_or((rest.trim_end_matches('/'), ""));
        assert!(!page.is_empty() && page.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'), "{url}");
        assert!(anchor.bytes().all(|b| b.is_ascii_alphanumeric() || b"-_%".contains(&b)), "{url}");
    }
}

#[test]
fn a_heading_is_percent_encoded() {
    // Act
    let recipes = url(GuideTopic::Alchemy);
    let start = url(GuideTopic::Newbie);

    // Assert
    assert_eq!(recipes, "https://xlqy.koevol.com/guide/alchemy/#%E9%85%8D%E6%96%B9");
    assert_eq!(start, "https://xlqy.koevol.com/guide/newbie/");
}

#[test]
fn an_id_leads_back_to_its_topic_and_an_unknown_one_to_nothing() {
    // Act
    let back = GuideTopic::ALL.map(|topic| GuideTopic::from_id(topic.id()));
    let unknown = GuideTopic::from_id("https://example.com/");

    // Assert
    assert_eq!(back, GuideTopic::ALL.map(Some));
    assert_eq!(unknown, None);
}

#[test]
fn a_phone_window_follows_its_tab() {
    // Act
    let workshop = topic_of_sheet("sheet.craft", "alchemy");
    let assistant = topic_of_sheet("sheet.assistant", "");
    let settings = topic_of_sheet("sheet.settings", "");

    // Assert
    assert_eq!(workshop, Some(GuideTopic::Alchemy));
    assert_eq!(assistant, Some(GuideTopic::Assistant));
    assert_eq!(settings, None);
}

#[test]
fn a_tap_asks_the_shell_and_nothing_else() {
    // Arrange
    let mut model = crate::UiModel::default();

    // Act
    let actions = crate::reduce(&mut model, crate::UiEvent::OpenGuide(GuideTopic::Pets));

    // Assert
    assert_eq!(actions, [crate::ServerAction::OpenGuide(GuideTopic::Pets)]);
}

#[test]
fn only_a_page_that_did_not_open_is_talked_about() {
    // Act
    let silent = notice(Opening::Opened);
    let told = [Opening::Offline, Opening::Blocked, Opening::Failed].map(notice);

    // Assert
    assert_eq!(silent, None);
    assert!(told.iter().all(Option::is_some));
}

#[test]
fn the_registration_page_is_beside_the_guide_and_has_its_own_words() {
    // Act
    let url = WebsitePage::Account.url();
    let told = [Opening::Offline, Opening::Blocked, Opening::Failed]
        .map(|opening| page_notice(WebsitePage::Account, opening));

    // Assert
    assert_eq!(url, ACCOUNT_PAGE);
    assert_eq!(page_notice(WebsitePage::Account, Opening::Opened), None);
    assert!(told.iter().all(|line| line.is_some_and(|line| !line.contains("教程"))));
}
