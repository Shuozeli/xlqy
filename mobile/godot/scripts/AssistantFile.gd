class_name AssistantFile
extends RefCounted
## 保存设置 / 读取设置 of 仙侣助手 through the phone's own file page. The system
## page hands over one file the player picked, so no storage permission is
## asked; the file is the desktop client's config.cfg, usable on both.

const NO_FILE_PAGE := "这台设备打不开系统的文件页面，不能存取设置文件。"

## What the last save or load came to; `done` draws the page again.
var message: String = ""
var done: Callable

static func available() -> bool:
	return DisplayServer.has_feature(DisplayServer.FEATURE_NATIVE_DIALOG_FILE)

func save() -> void:
	var out: Dictionary = UIKit.bridge.assistant_file_export()
	if UIKit.s(out, "error") != "":
		_say(UIKit.s(out, "error"))
		return
	var bytes: PackedByteArray = out["bytes"]
	_ask("保存助手设置", DisplayServer.FILE_DIALOG_MODE_SAVE_FILE, func(path: String) -> void:
		var file := FileAccess.open(path, FileAccess.WRITE)
		if file == null or not file.store_buffer(bytes):
			_say("文件没写进去，换个位置再试。")
			return
		file.close()
		_say("设置和统计已保存到文件。")
	)

func load_file() -> void:
	_ask("读取助手设置", DisplayServer.FILE_DIALOG_MODE_OPEN_FILE, func(path: String) -> void:
		var bytes := FileAccess.get_file_as_bytes(path)
		if bytes.is_empty():
			_say("这个文件读不出来。")
			return
		var error := str(UIKit.bridge.assistant_file_import(bytes))
		_say("设置已读取，正在保存到服务器。" if error == "" else error)
	)

func _ask(title: String, mode: DisplayServer.FileDialogMode, use: Callable) -> void:
	var answer := func(ok: bool, paths: PackedStringArray, _filter: int) -> void:
		if ok and not paths.is_empty():
			use.call(paths[0])
	var file_name := str(UIKit.bridge.assistant_file_name())
	if DisplayServer.file_dialog_show(title, "", file_name, false, mode, PackedStringArray(), answer) != OK:
		_say(NO_FILE_PAGE)

func _say(text: String) -> void:
	message = text
	if done.is_valid():
		done.call()
