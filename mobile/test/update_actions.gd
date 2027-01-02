# godot --headless --path mobile/godot --script ../test/update_actions.gd
extends SceneTree

class TestBridge extends Node:
	var view := {}
	var commands: Array[String] = []

	func logic_update_view() -> Dictionary:
		return view

	func current_release() -> String:
		return "test"

	func get_texture(_uri: String) -> ImageTexture:
		return null

	func play_ui_sfx(_uri: String, _volume: float) -> void:
		pass

	func act(verb: String, _arg: String, _a: int, _b: int) -> void:
		commands.append(verb)

var bridge := TestBridge.new()
var screen := PregameView.new()
var failures := 0

func _initialize() -> void:
	call_deferred("exercise")

func check(ok: bool, message: String) -> void:
	if not ok:
		failures += 1
		push_error(message)

func show_phase(phase: String, error := "", percent := 0) -> void:
	bridge.view = {"phase": phase, "error": error, "percent": percent, "running_seq": 1}
	screen._poll_logic_update()

func exercise() -> void:
	root.add_child(bridge)
	root.add_child(screen)
	screen.set_process(false)
	screen.bridge = bridge
	screen.sync_session({"versionGate": "outdated", "offline": {"available": true}})
	show_phase("checking")
	check(screen.recheck_btn.disabled, "disable duplicate checks")
	show_phase("failed", "网络中断")
	check(screen.update_hint.text.contains("网络中断") and not screen.recheck_btn.disabled, "retry failure")
	check(UIKit.hud_controls.has("version.offline"), "single player remains available")
	UIKit.bridge = bridge
	screen.recheck_btn.pressed.emit()
	screen.recheck_btn.pressed.emit()
	UIKit.bridge = null
	check(screen.recheck_btn.disabled, "immediate feedback")
	show_phase("failed", "网络中断")
	check(not screen.recheck_btn.disabled and screen.update_hint.text.contains("网络中断"), "same failure after retry")
	check(bridge.commands == ["session_recheck_version"], "dispatch retry")
	show_phase("failed", "空间不足")
	check(screen.update_hint.text.contains("空间不足") and not screen.update_hint.text.contains("网络"), "refresh same phase")
	show_phase("latest")
	check(screen.update_hint.text.contains("兼容") and screen.update_hint.text.contains("QQ 群"), "manual fallback")
	show_phase("apk_too_old", "请覆盖安装")
	check(screen.update_hint.text.contains("覆盖安装"), "APK replacement required")
	screen.sync_session({"versionGate": "ok", "screen": "login"})
	var account := screen.account_edit
	check(account != null and screen.recheck_btn.visible, "a failed check must not block login")
	show_phase("checking")
	show_phase("latest")
	check(screen.account_edit == account and not screen.update_hint.visible, "keep login form")
	show_phase("rolled_back", "已回退")
	check(screen.update_hint.text == "已回退" and screen.recheck_btn.visible, "show fallback status")
	show_phase("downloading", "", 40)
	check(screen.update_lbl.text.contains("40%"), "progress")
	show_phase("downloading", "", 90)
	check(screen.update_lbl.text.contains("90%"), "progress refresh")
	show_phase("failed", "下载中断")
	check(screen.update_hint.text == "下载中断" and screen.recheck_btn.visible, "retry interrupted download")
	show_phase("downloading")
	show_phase("ready")
	check(screen.update_lbl.text.contains("重新启动") and screen.restart_in_sec > 0.0, "restart after install")
	print("Update action failures: ", failures)
	quit(1 if failures else 0)
