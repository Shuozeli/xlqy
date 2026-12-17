class_name ClientLog
extends Logger
## Keeps the last lines Godot printed, for 复制日志. Called from any thread.

const LINES := 300

static var _kept := ClientLog.new()
static var _started := false

var _lock := Mutex.new()
var _lines: PackedStringArray = []

static func start() -> void:
	if not _started:
		_started = true
		OS.add_logger(_kept)

## Puts the log on the clipboard, without account, password, login token or
## server address (`log_report` removes them).
static func copy_to_clipboard() -> void:
	var head := "仙侣奇缘2 安卓版 · %s %s · %s" % [OS.get_name(), OS.get_version(), OS.get_model_name()]
	DisplayServer.clipboard_set(str(UIKit.bridge.log_report(head, _kept._copy())))

func _copy() -> PackedStringArray:
	_lock.lock()
	var out := _lines.duplicate()
	_lock.unlock()
	return out

func _log_message(message: String, _error: bool) -> void:
	_keep(message.strip_edges())

func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool, _error_type: int, _script_backtraces: Array[ScriptBacktrace]) -> void:
	_keep("%s (%s:%d %s)" % [rationale if rationale != "" else code, file, line, function])

func _keep(text: String) -> void:
	if text == "":
		return
	_lock.lock()
	_lines.append("%s %s" % [Time.get_time_string_from_system(), text])
	if _lines.size() > LINES:
		_lines = _lines.slice(_lines.size() - LINES)
	_lock.unlock()
