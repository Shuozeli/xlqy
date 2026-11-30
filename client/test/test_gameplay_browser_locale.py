"""GameBrowser pins the UI language of game pages it opens."""

from gameplay_browser.driver import pin_locale


def test_unpinned_game_url_gets_chinese():
    # Arrange
    url = "http://host:1/xlqy-bevy-native/?account=a&char=%E7%94%B2"

    # Act
    pinned = pin_locale(url)

    # Assert
    assert pinned == url + "&locale=zh"


def test_explicit_locale_is_kept():
    # Arrange
    url = "http://host:1/xlqy-bevy-native/?locale=en&account=a"

    # Act
    pinned = pin_locale(url)

    # Assert
    assert pinned == url


def test_non_game_urls_are_untouched():
    # Arrange
    urls = ["data:text/html,xlqy-asset-e2e", "http://host:1/xlqy-bevy-native/"]

    # Act
    pinned = [pin_locale(url) for url in urls]

    # Assert
    assert pinned == urls
