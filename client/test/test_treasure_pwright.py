import importlib.util
from pathlib import Path


def load_subject():
    path = Path(__file__).with_name("treasure-pwright.py")
    spec = importlib.util.spec_from_file_location("treasure_pwright", path)
    assert spec is not None and spec.loader is not None
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


SUBJECT = load_subject()


def test_character_name_is_source_valid_for_arbitrary_account_text():
    # Arrange
    account = "takeover-chest/中文 account!"

    # Act
    name = SUBJECT.character_name(account)

    # Assert
    assert len(name) == 14
    assert name.startswith("Tr")
    assert name.isascii()
    assert name.isalnum()


def test_character_name_is_stable_and_account_specific():
    # Arrange
    first = "takeover-chest-20260927a"
    second = "takeover-chest-20260927b"

    # Act
    names = [SUBJECT.character_name(first), SUBJECT.character_name(second)]

    # Assert
    assert names == [SUBJECT.character_name(first), SUBJECT.character_name(second)]
    assert names[0] != names[1]
