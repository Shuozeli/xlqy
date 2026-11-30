import hashlib
import importlib.util
import json
import sys
from pathlib import Path

MODULE_PATH = (
    Path(__file__).resolve().parents[1] / "audit_assistant_form_declaration.py"
)
SPEC = importlib.util.spec_from_file_location(
    "audit_assistant_form_declaration", MODULE_PATH
)
if SPEC is None or SPEC.loader is None:
    raise RuntimeError(f"cannot load {MODULE_PATH}")
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)
build_audit = MODULE.build_audit
parse_dfm = MODULE.parse_dfm


DFM = """object AutoForm: TAutoForm
  Caption = #20185#20387#21161#25163
  ClientHeight = 100
  ClientWidth = 200
  OnShow = FormShow
  object PageControl1: TPageControl
    object TabSheet1: TTabSheet
      Caption = #22522#26412#35774#32622
      object GroupBox1: TGroupBox
        Left = 8
        Top = 9
        Width = 100
        Height = 60
        Caption = 'Group'
        object CheckBox1: TCheckBox
          Left = 4
          Top = 5
          Width = 81
          Height = 17
          Caption = #33258#21160#25171#24618
          TabOrder = 0
        end
      end
    end
  end
  object Button1: TButton
    Left = 120
    Top = 70
    Width = 75
    Height = 25
    Caption = 'Close'
    TabOrder = 1
    OnClick = Button1Click
  end
  object OpenDialog1: TOpenDialog
  end
end
"""


def declaration(source_sha256):
    return {
        "schema_version": 1,
        "source_sha256": source_sha256,
        "caption": "仙侣助手",
        "client_width": 200,
        "client_height": 100,
        "control_count": 6,
        "page_control_count": 2,
        "form_control_count": 1,
        "event_count": 2,
        "events": [
            {"control": "AutoForm", "property": "OnShow", "handler": "FormShow"},
            {
                "control": "Button1",
                "property": "OnClick",
                "handler": "Button1Click",
            },
        ],
        "non_visual": ["TOpenDialog"],
        "form_controls": [
            {
                "name": "Button1",
                "type": "TButton",
                "Left": 120,
                "Top": 70,
                "Width": 75,
                "Height": 25,
                "Caption": "Close",
                "TabOrder": 1,
            }
        ],
        "tabs": [
            {
                "name": "TabSheet1",
                "caption": "基本设置",
                "controls": [
                    {
                        "name": "GroupBox1",
                        "type": "TGroupBox",
                        "Left": 8,
                        "Top": 9,
                        "Width": 100,
                        "Height": 60,
                        "Caption": "Group",
                    },
                    {
                        "name": "CheckBox1",
                        "type": "TCheckBox",
                        "Left": 12,
                        "Top": 14,
                        "Width": 81,
                        "Height": 17,
                        "Caption": "自动打怪",
                        "TabOrder": 0,
                    },
                ],
            }
        ],
    }


def test_dfm_audit_matches_nested_absolute_geometry(tmp_path):
    # Arrange
    source = tmp_path / "Assistant.dfm"
    source.write_text(DFM, encoding="latin-1")
    digest = hashlib.sha256(source.read_bytes()).hexdigest()
    export = tmp_path / "assistant-form.json"
    export.write_text(json.dumps(declaration(digest)), encoding="utf-8")

    # Act
    report = build_audit(source, export)

    # Assert
    assert report["status"] == "passed"
    assert report["counts"] == {
        "source_objects_without_root": 6,
        "source_tabs": 1,
        "source_page_controls": 2,
        "source_form_controls": 1,
        "source_non_visual": 1,
        "source_events": 2,
        "mismatches": 0,
    }


def test_dfm_audit_rejects_one_pixel_declaration_drift(tmp_path):
    # Arrange
    source = tmp_path / "Assistant.dfm"
    source.write_text(DFM, encoding="latin-1")
    digest = hashlib.sha256(source.read_bytes()).hexdigest()
    value = declaration(digest)
    value["tabs"][0]["controls"][1]["Left"] = 13
    export = tmp_path / "assistant-form.json"
    export.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(source, export)

    # Assert
    assert report["status"] == "failed"
    assert report["mismatches"] == [
        {
            "field": "tab.TabSheet1.CheckBox1.Left",
            "expected": 12,
            "actual": 13,
        }
    ]


def test_dfm_audit_rejects_event_handler_drift(tmp_path):
    # Arrange
    source = tmp_path / "Assistant.dfm"
    source.write_text(DFM, encoding="latin-1")
    digest = hashlib.sha256(source.read_bytes()).hexdigest()
    value = declaration(digest)
    value["events"][1]["handler"] = "WrongHandler"
    export = tmp_path / "assistant-form.json"
    export.write_text(json.dumps(value), encoding="utf-8")

    # Act
    report = build_audit(source, export)

    # Assert
    assert report["status"] == "failed"
    assert report["mismatches"] == [
        {
            "field": "events",
            "expected": [
                {
                    "control": "AutoForm",
                    "property": "OnShow",
                    "handler": "FormShow",
                },
                {
                    "control": "Button1",
                    "property": "OnClick",
                    "handler": "Button1Click",
                },
            ],
            "actual": value["events"],
        }
    ]


def test_parser_decodes_items_strings(tmp_path):
    # Arrange
    source = tmp_path / "Assistant.dfm"
    source.write_text(
        """object AutoForm: TAutoForm
  object ComboBox1: TComboBox
    Items.Strings = (
      #31532#19968
      'second')
  end
end
""",
        encoding="latin-1",
    )

    # Act
    root = parse_dfm(source)

    # Assert
    assert root.children[0].properties["Items.Strings"] == ["第一", "second"]


def test_parser_skips_delphi_collections_that_end_with_end_angle(tmp_path):
    # Arrange
    source = tmp_path / "Assistant.dfm"
    source.write_text(
        """object AutoForm: TAutoForm
  object ItemList: TListView
    Columns = <
      item
        Caption = #21517#31216
      end>
    Width = 377
  end
  object Button1: TButton
    Caption = 'Close'
  end
end
""",
        encoding="latin-1",
    )

    # Act
    root = parse_dfm(source)

    # Assert
    assert [child.name for child in root.children] == ["ItemList", "Button1"]
    assert root.children[0].properties["Width"] == 377
