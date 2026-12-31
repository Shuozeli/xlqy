class_name ClientLog
extends Logger
## Keeps the last lines Godot printed, for 复制日志 and for the error reports
## (`error_report` in the Rust library). Called from any thread, also in the
## middle of a call into the library: it only keeps, `hand_over` tells.

const LINES := 300
const FRESH := 100
const LOADING := ["[boot] ", "[offline] "]
## `ActivityManager.getHistoricalProcessExitReasons`: Android 11 on.
const EXIT_REASONS_SDK := 30

static var _kept := ClientLog.new()
static var _started := false

var _lock := Mutex.new()
var _lines: PackedStringArray = []
## [words, place, a script error?] or [a line about loading], since the last
## `hand_over`. No other line goes to the error reports.
var _fresh: Array = []

static func start() -> void:
	if not _started:
		_started = true
		OS.add_logger(_kept)

## Puts the log on the clipboard, without account, password, login token or
## server address (`log_report` removes them).
static func copy_to_clipboard() -> void:
	var head := "仙侣奇缘2 安卓版 · %s %s · %s" % [OS.get_name(), OS.get_version(), OS.get_model_name()]
	DisplayServer.clipboard_set(str(UIKit.bridge.log_report(head, _kept._copy())))

## Once a frame: the new lines go to the error reports.
static func hand_over(bridge: Node) -> void:
	_kept._lock.lock()
	var fresh := _kept._fresh
	if not fresh.is_empty():
		_kept._fresh = []
	_kept._lock.unlock()
	for entry: Array in fresh:
		if entry.size() == 1:
			bridge.note_loading(entry[0])
		else:
			bridge.note_engine_error(entry[0], entry[1], entry[2])

## The last run was cut short: ask Android why.
static func tell_last_end(bridge: Node) -> void:
	if not bridge.last_run_was_cut():
		return
	var end := _last_end()
	if end == null:
		bridge.note_last_end(0, 0, 0)
		return
	bridge.note_last_end(int(end.getReason()), int(end.getTimestamp()) / 1000, int(end.getPss()))

## `android.app.ApplicationExitInfo`, or null.
static func _last_end() -> JavaObject:
	if not Engine.has_singleton("AndroidRuntime"):
		return null
	if int(JavaClassWrapper.wrap("android.os.Build$VERSION").SDK_INT) < EXIT_REASONS_SDK:
		return null
	var context: JavaObject = Engine.get_singleton("AndroidRuntime").getApplicationContext()
	var manager: JavaObject = context.getSystemService("activity")
	var ends: JavaObject = manager.getHistoricalProcessExitReasons(context.getPackageName(), 0, 1)
	if ends == null or int(ends.size()) == 0:
		return null
	# `ends.get(0)` would be Godot's own `Object.get`.
	return ends.call("get", 0)

func _copy() -> PackedStringArray:
	_lock.lock()
	var out := _lines.duplicate()
	_lock.unlock()
	return out

func _log_message(message: String, _error: bool) -> void:
	var line := message.strip_edges()
	_keep(line, [line] if LOADING.any(line.begins_with) else [])

func _log_error(function: String, file: String, line: int, code: String, rationale: String, _editor_notify: bool, error_type: int, _script_backtraces: Array[ScriptBacktrace]) -> void:
	var words := rationale if rationale != "" else code
	var place := "%s:%d %s" % [file, line, function]
	var fresh := [words, place, error_type == ERROR_TYPE_SCRIPT]
	_keep("%s (%s)" % [words, place], [] if error_type == ERROR_TYPE_WARNING else fresh)

func _keep(text: String, fresh: Array) -> void:
	if text == "":
		return
	_lock.lock()
	_lines.append("%s %s" % [Time.get_time_string_from_system(), text])
	if _lines.size() > LINES:
		_lines = _lines.slice(_lines.size() - LINES)
	if not fresh.is_empty() and _fresh.size() < FRESH:
		_fresh.append(fresh)
	_lock.unlock()
