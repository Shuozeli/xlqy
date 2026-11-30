import hashlib
import importlib.util
import json
import sys
from pathlib import Path

MODULE_PATH = Path(__file__).resolve().parents[1] / "audit_assistant_cpp_bindings.py"
SPEC = importlib.util.spec_from_file_location(
    "audit_assistant_cpp_bindings", MODULE_PATH
)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {MODULE_PATH}")
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)
build_audit = MODULE.build_audit
parse_source_bindings = MODULE.parse_source_bindings

CPP = """void TAutoForm::GetFromIniFile()
{
    CheckBox21->Checked = m_IniFile.GetInt("基本设置", "自动打怪", 1);
    ComboBox51->ItemIndex = m_IniFile.GetInt("技能设置", "攻击技能1", 0);
    ComboBox61->Text = m_IniFile.GetStr("技能设置", "攻击间隔1", "3");
}
"""


def declaration(source_sha256):
    return {
        "binding_source_sha256": source_sha256,
        "binding_count": 3,
        "bound_sections": ["基本设置", "技能设置"],
        "tabs": [
            {
                "controls": [
                    {
                        "name": "CheckBox21",
                        "binding": {
                            "section": "基本设置",
                            "key": "自动打怪",
                            "property": "Checked",
                            "default": 1,
                        },
                    },
                    {
                        "name": "ComboBox51",
                        "binding": {
                            "section": "技能设置",
                            "key": "攻击技能1",
                            "property": "ItemIndex",
                            "default": 0,
                        },
                    },
                    {
                        "name": "ComboBox61",
                        "binding": {
                            "section": "技能设置",
                            "key": "攻击间隔1",
                            "property": "Text",
                            "default": "3",
                        },
                    },
                ]
            }
        ],
    }


def write_fixture(tmp_path, value=None):
    cpp = tmp_path / "Assistant.cpp"
    cpp.write_text(CPP, encoding="utf-8")
    digest = hashlib.sha256(cpp.read_bytes()).hexdigest()
    export = tmp_path / "assistant-form.json"
    export.write_text(json.dumps(value or declaration(digest)), encoding="utf-8")
    return cpp, export


def test_cpp_binding_audit_matches_source_assignments(tmp_path):
    # Arrange
    cpp, export = write_fixture(tmp_path)

    # Act
    report = build_audit(cpp, export)

    # Assert
    assert report["status"] == "passed"
    assert report["counts"] == {
        "source_bindings": 3,
        "declared_bindings": 3,
        "bound_sections": 2,
        "mismatches": 0,
    }


def test_cpp_binding_audit_rejects_wrong_default(tmp_path):
    # Arrange
    cpp = tmp_path / "Assistant.cpp"
    cpp.write_text(CPP, encoding="utf-8")
    digest = hashlib.sha256(cpp.read_bytes()).hexdigest()
    value = declaration(digest)
    value["tabs"][0]["controls"][2]["binding"]["default"] = "30"
    _, export = write_fixture(tmp_path, value)

    # Act
    report = build_audit(cpp, export)

    # Assert
    assert report["status"] == "failed"
    assert report["mismatches"] == [
        {
            "field": "binding.ComboBox61",
            "expected": {
                "control": "ComboBox61",
                "property": "Text",
                "section": "技能设置",
                "key": "攻击间隔1",
                "default": "3",
            },
            "actual": {
                "control": "ComboBox61",
                "section": "技能设置",
                "key": "攻击间隔1",
                "property": "Text",
                "default": "30",
            },
        }
    ]


def test_cpp_binding_parser_ignores_runtime_gets_without_control_assignment(tmp_path):
    # Arrange
    cpp = tmp_path / "Assistant.cpp"
    cpp.write_text(
        CPP + 'Count = m_IniFile.GetInt("自动聊天", "发言行数", 0);\n',
        encoding="utf-8",
    )

    # Act
    rows = parse_source_bindings(cpp)

    # Assert
    assert [row["control"] for row in rows] == [
        "CheckBox21",
        "ComboBox51",
        "ComboBox61",
    ]
