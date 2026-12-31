"""Every tutorial the game links to is a page and a heading of the built website."""
import sys
from pathlib import Path

import pytest

REPO = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO / "site"))
import build as site  # noqa: E402


@pytest.fixture(scope="module")
def built(tmp_path_factory):
    out = tmp_path_factory.mktemp("site")
    site.build(out)
    return out


def test_every_link_of_the_game_is_in_the_built_site(built):
    # Act
    problems = site.game_link_problems(built)

    # Assert
    assert problems == []


def test_a_renamed_heading_is_reported(built):
    # Act
    problems = site.game_link_problems(built, "pets\tsystems\tno-such-heading\n")

    # Assert
    assert problems == ["game link pets: guide/systems has no heading #no-such-heading"]


def test_the_registration_page_must_be_there(tmp_path):
    # Act
    problems = site.game_link_problems(tmp_path)

    # Assert
    assert "game link: the site has no page account" in problems


def test_a_page_that_is_gone_is_reported(built):
    # Act
    problems = site.game_link_problems(built, "# comment\npets\tno-such-page\t\n")

    # Assert
    assert problems == ["game link pets: the site has no page guide/no-such-page"]
