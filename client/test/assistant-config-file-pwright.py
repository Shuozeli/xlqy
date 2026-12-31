"""Prove source-compatible assistant .cfg import/export in real Chrome."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import uuid
from pathlib import Path

from gameplay_browser import GameBrowser
from gameplay_browser.driver import E2E_CHROME  # noqa: E402

CONFIG = "JSON.parse(window.xlqy_render()).assistant_config_ui"
ASSISTANT = "JSON.parse(window.xlqy_render()).assistant_status_ui"
UI = "JSON.parse(window.xlqy_ui_state())"


def activity(config: dict, prefix: str, kind: str) -> dict:
    return next(row for row in config[f"{prefix}_activities"] if row["kind"] == kind)


def install_export_probe(browser: GameBrowser) -> None:
    browser.ev(
        """(()=>{
          window.__xlqyConfigExport={count:0,text:null,filename:null,href:null,size:null};
          if(window.__xlqyConfigExportInstalled)return true;
          window.__xlqyConfigExportInstalled=true;
          const create=URL.createObjectURL.bind(URL);
          URL.createObjectURL=(blob)=>{
            const state=window.__xlqyConfigExport;
            state.count++;state.size=blob.size;
            // Since b76947121 the export is the source KmIniFile ANSI (GBK)
            // bytes, not UTF-8: decode them the way the original file reads.
            blob.arrayBuffer().then(buffer=>{
              state.text=new TextDecoder('gb18030').decode(buffer);
            });
            return create(blob);
          };
          const click=HTMLAnchorElement.prototype.click;
          HTMLAnchorElement.prototype.click=function(){
            const state=window.__xlqyConfigExport;
            state.filename=this.download;state.href=this.href;
            return click.call(this);
          };
          return true;
        })()"""
    )


def install_import_picker_probe(browser: GameBrowser) -> None:
    """Keep the product file input while suppressing the native modal picker.

    The test assigns a browser ``File`` to that real input and exercises the
    product's change handler, FileReader and decoder.  Letting
    ``HtmlInputElement.click`` open the macOS picker makes subsequent Pwright
    CLI processes unable to reattach while the native modal is open.
    """
    browser.ev(
        """(()=>{
          if(window.__xlqyConfigImportProbeInstalled)return true;
          window.__xlqyConfigImportProbeInstalled=true;
          window.__xlqyConfigImportProbe={clicks:0};
          const click=HTMLInputElement.prototype.click;
          HTMLInputElement.prototype.click=function(){
            if(this.getAttribute('data-xlqy-assistant-config')==='import'){
              window.__xlqyConfigImportProbe.clicks++;
              return;
            }
            return click.call(this);
          };
          return true;
        })()"""
    )


def create_character(browser: GameBrowser, url: str) -> tuple[str, str]:
    account = "config" + uuid.uuid4().hex[:8]
    character = "配置" + uuid.uuid4().hex[:4]
    browser.pw("open", url)
    browser.wait("window.xlqy_ready===true")
    browser.websocket_preflight()
    browser.pw("press", "Shift")
    browser.wait("document.visibilityState==='visible'&&window.xlqy_ready===true")
    browser.forget_remembered_login()
    browser.click("session.login.clear")
    for identifier, value in [("account", account), ("password", "playpass")]:
        browser.click("session.login." + identifier)
        for letter in value:
            browser.pw("press", letter)
    browser.register(account, "playpass")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterSelect'")
    browser.click("session.character-select.create")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='CharacterCreate'")
    browser.click("session.character-create.choice.taoist-female")
    browser.click("session.character-create.name")
    for letter in character:
        browser.pw("press", letter)
    browser.click("session.character-create.confirm")
    browser.wait("JSON.parse(window.xlqy_session_state()).screen==='Game'")
    browser.ready()
    return account, character


def upload_ref(snapshot: str) -> str:
    for line in snapshot.splitlines():
        if "Choose File" in line or "file" in line.lower():
            match = re.search(r"\[(?:ref=)?([^\]]+)\]", line)
            if match:
                return match.group(1)
    raise AssertionError("file input ref missing from Pwright snapshot: " + snapshot)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", required=True)
    parser.add_argument("--work-dir", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    options = parser.parse_args()
    options.work_dir = options.work_dir.resolve()
    options.out = options.out.resolve()
    assert not options.work_dir.exists(), "task-specific Pwright directory already exists"
    assert not options.out.exists(), "preserve prior assistant config-file evidence"
    options.work_dir.mkdir(parents=True)
    options.out.mkdir(parents=True)
    subprocess.run([E2E_CHROME, "start"], check=True, capture_output=True, text=True)
    subprocess.run([E2E_CHROME, "status"], check=True, capture_output=True, text=True)
    browser = GameBrowser(options.work_dir)
    report: dict[str, object] = {
        "status": "running",
        "scenario": "assistant-source-cfg-import-export",
        "url": options.url,
    }
    assistant_open = False
    try:
        account, character = create_character(browser, options.url)
        report.update(account=account, character=character)
        browser.click("hud.assistant-toggle")
        assistant_open = True
        browser.click("assistant.tab.基本设置")
        before = browser.ev(CONFIG)
        before_revision = before["server_revision"]
        assert not before["dirty"] and not before["saving"], before

        # Act 1: source Button15 exports the last applied settings. It must not
        # reuse the footer's server Apply behavior or close the tool window.
        install_export_probe(browser)
        browser.click("assistant.settings.save")
        browser.wait(
            "window.__xlqyConfigExport?.text?.includes('[基本设置]')"
            "&&window.__xlqyConfigExport?.filename==='config.cfg'"
        )
        exported_before = browser.ev("window.__xlqyConfigExport")
        after_export = browser.ev(CONFIG)
        assert exported_before["count"] == 1 and exported_before["size"] > 100, exported_before
        assert "[技能设置]" in exported_before["text"], exported_before
        assert "[物品统计]\r\n" in exported_before["text"], exported_before
        assert "[杀怪统计]\r\n" in exported_before["text"], exported_before
        assert "[使用物品]\r\n" in exported_before["text"], exported_before
        assert after_export["server_revision"] == before_revision, after_export
        assert not after_export["dirty"] and not after_export["saving"], after_export
        assert "Assistant" in browser.ev(UI + ".open"), browser.ev(UI)

        # Arrange an original-format partial file. Missing keys deliberately
        # exercise Assistant.cpp's source defaults; combat and life-display are
        # the two explicit changes checked through the UI/server boundary.
        import_path = options.out / "import-config.cfg"
        import_source = (
            "[基本设置]\r\n自动打怪=0\r\n生命显示=1\r\n"
            "[自动聊天]\r\n发言频道=2\r\n发言间隔=15\r\n发言行数=1\r\n发言0=浏览器配置导入\r\n"
            "[助手统计]\r\n运行时间=12\r\n获得经验=800\r\n获得元神=9\r\n"
            "杀怪数量=7\r\n拾取数量=2\r\n采集数量=3\r\n挖矿数量=4\r\n剥取数量=5\r\n"
            "[物品统计]\r\n并蒂莲=3\r\n铁矿石=4\r\n"
            "[杀怪统计]\r\n山贼=7\r\n"
            "[使用物品]\r\n试炼幻境卷轴=2\r\n"
        )
        import_path.write_bytes(import_source.encode("gb18030"))
        install_import_picker_probe(browser)

        # Act 2: cancelling the source OpenDialog equivalent is inert and must
        # remove its temporary browser input before the next attempt.
        browser.click("assistant.settings.reload")
        browser.wait("document.querySelector('[data-xlqy-assistant-config=import]')!==null")
        snapshot = browser.pw("snapshot")
        (options.out / "file-picker-snapshot.txt").write_text(snapshot + "\n")
        file_input_ref = upload_ref(snapshot)
        before_cancel = browser.ev(CONFIG)
        browser.ev(
            "(()=>{const input=document.querySelector('[data-xlqy-assistant-config=import]');"
            "if(!input)throw Error('missing assistant file input');"
            "input.dispatchEvent(new Event('cancel'));return true;})()"
        )
        browser.wait("document.querySelector('[data-xlqy-assistant-config=import]')===null")
        after_cancel = browser.ev(CONFIG)
        assert after_cancel == before_cancel, (before_cancel, after_cancel)

        # Act 3: assign a real browser File to the product input. The product
        # FileReader, decoder and parser change only the draft until footer Apply.
        browser.click("assistant.settings.reload")
        browser.wait("document.querySelector('[data-xlqy-assistant-config=import]')!==null")
        import_snapshot = browser.pw("snapshot")
        import_file_input_ref = upload_ref(import_snapshot)
        import_bytes = list(import_path.read_bytes())
        browser.ev(
            "(()=>{const input=document.querySelector('[data-xlqy-assistant-config=import]');"
            "if(!input)throw Error('missing assistant file input');"
            "const transfer=new DataTransfer();transfer.items.add(new File([new Uint8Array("
            + json.dumps(import_bytes)
            + ")],'import-config.cfg',{type:'text/plain'}));"
            "input.files=transfer.files;input.dispatchEvent(new Event('change',{bubbles:true}));"
            "return true;})()"
        )
        # Since 4a69d4619 the import applies at once (已读取 config.cfg，设置与
        # 助手统计立即生效): it saves the decoded settings as the next server
        # revision instead of leaving a draft for the footer Apply.
        browser.wait(
            "document.querySelector('[data-xlqy-assistant-config=import]')===null"
            "&&" + CONFIG + f".server_revision==={before_revision + 1}"
            "&&!" + CONFIG + ".dirty&&!" + CONFIG + ".saving"
        )
        imported = browser.ev(CONFIG)
        browser.wait(
            ASSISTANT + ".statistics.running_ms===12000&&"
            + ASSISTANT
            + ".statistics.named_items.length===2"
        )
        imported_statistics = browser.ev(ASSISTANT + ".statistics")
        assert activity(imported, "draft", "combat")["enabled"] is False, imported
        assert activity(imported, "saved", "combat")["enabled"] is False, imported
        assert browser.ev(UI + ".assistant.show_life") is True
        assert "Assistant" in browser.ev(UI + ".open")
        assert imported_statistics["kills"] == 7, imported_statistics
        assert imported_statistics["experience"] == 800, imported_statistics
        assert imported_statistics["numen"] == 9, imported_statistics
        assert imported_statistics["pickup_attempts"] == 2, imported_statistics
        assert imported_statistics["gather_attempts"] == 3, imported_statistics
        assert imported_statistics["mining_attempts"] == 4, imported_statistics
        assert imported_statistics["skinning_attempts"] == 5, imported_statistics
        assert imported_statistics["named_items"] == [
            {"name": "并蒂莲", "amount": 3},
            {"name": "铁矿石", "amount": 4},
        ], imported_statistics
        assert imported_statistics["named_kills"] == [
            {"name": "山贼", "amount": 7}
        ], imported_statistics
        assert imported_statistics["named_uses"] == [
            {"name": "试炼幻境卷轴", "amount": 2}
        ], imported_statistics
        suppressed_native_picker_clicks = browser.ev(
            "window.__xlqyConfigImportProbe.clicks"
        )
        assert suppressed_native_picker_clicks == 2, suppressed_native_picker_clicks
        browser.pw("screenshot", "--filename", str(options.out / "imported-draft.png"))

        # Act 4: the imported settings already are server authority; close
        # the tool window and read them back.
        browser.click("assistant.close")
        assistant_open = False
        browser.wait("!" + UI + ".open.includes('Assistant')")
        applied = browser.ev(CONFIG)
        assert applied["server_revision"] == before_revision + 1, applied
        assert activity(applied, "saved", "combat")["enabled"] is False, applied
        assert applied["saved_chat"]["channel"] == 2, applied
        assert applied["saved_chat"]["lines"] == ["浏览器配置导入"], applied

        # Assert the next source export contains the newly applied authority.
        browser.click("hud.assistant-toggle")
        assistant_open = True
        browser.click("assistant.tab.基本设置")
        install_export_probe(browser)
        browser.click("assistant.settings.save")
        browser.wait("window.__xlqyConfigExport?.text?.includes('自动打怪=0')")
        exported_after = browser.ev("window.__xlqyConfigExport")
        assert "生命显示=1" in exported_after["text"], exported_after
        assert "发言0=浏览器配置导入" in exported_after["text"], exported_after
        assert "运行时间=12\r\n" in exported_after["text"], exported_after
        assert "[物品统计]\r\n并蒂莲=3\r\n铁矿石=4\r\n" in exported_after["text"], exported_after
        assert "[杀怪统计]\r\n山贼=7\r\n" in exported_after["text"], exported_after
        assert "[使用物品]\r\n试炼幻境卷轴=2\r\n" in exported_after["text"], exported_after
        browser.pw("screenshot", "--filename", str(options.out / "applied-export.png"))
        browser.click("assistant.close")
        assistant_open = False

        # Assert the imported source statistics are durable server authority,
        # not a client-only value that vanishes on the next snapshot.
        browser.login(account)
        persisted_statistics = browser.ev(ASSISTANT + ".statistics")
        # Each snapshot has a number of its own; the page asks for one on opening.
        for statistics in (persisted_statistics, imported_statistics):
            statistics.pop("sequence")
        assert persisted_statistics == imported_statistics, (
            imported_statistics,
            persisted_statistics,
        )
        report.update(
            status="passed",
            file_input_ref=file_input_ref,
            import_file_input_ref=import_file_input_ref,
            suppressed_native_picker_clicks=suppressed_native_picker_clicks,
            import_encoding="gb18030",
            cancel_was_inert=True,
            before_revision=before_revision,
            after_revision=applied["server_revision"],
            export_before=exported_before,
            imported=imported,
            imported_statistics=imported_statistics,
            persisted_statistics=persisted_statistics,
            applied=applied,
            export_after=exported_after,
        )
    except Exception as error:
        report.update(status="failed", error=repr(error))
        try:
            report["failure_render"] = browser.ev("JSON.parse(window.xlqy_render())")
            browser.pw("screenshot", "--filename", str(options.out / "failure.png"))
        except Exception as diagnostic_error:  # noqa: BLE001
            report["diagnostic_error"] = repr(diagnostic_error)
        raise
    finally:
        if assistant_open:
            try:
                browser.click("assistant.close")
            except Exception as cleanup_error:  # noqa: BLE001
                report["cleanup_error"] = repr(cleanup_error)
        (options.out / "report.json").write_text(
            json.dumps(report, ensure_ascii=False, indent=2) + "\n"
        )
        try:
            browser.pw("close")
        except Exception as close_error:  # noqa: BLE001
            report["close_error"] = repr(close_error)
        print(json.dumps({"status": report["status"]}, ensure_ascii=False))


if __name__ == "__main__":
    main()
