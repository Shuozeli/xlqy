extends Node
## Loads the game logic before anything else runs (docs/mobile-redesign.md §13).
##
## The logic is this project's scripts plus the Rust GDExtension. When the
## boot record names an installed update (`user://logic/versions/<seq>`,
## written by the logic updater), its scripts pack and library are loaded;
## otherwise the APK's own. A version that fails to load, or does not get
## going within MAX_ATTEMPTS starts, is marked bad and the previous version
## (else the APK's) is used. An update that is not newer than the APK's own
## logic is not used either: the player installed a newer APK over it. This
## scene ships in the APK and an update never replaces it, so a bad update can
## always be undone here.

const ROOT := "user://logic"
const RECORD := ROOT + "/state/boot.cfg"
const BUILTIN_EXTENSION := "res://xlqy.gdextension"
const MAX_ATTEMPTS := 2
const SEQ_SETTING := "xlqy/logic_seq"
const APK_FACTS := "res://xlqy-update.cfg"


func _ready() -> void:
	var record := ConfigFile.new()
	record.load(RECORD)  # no file yet: an empty record, the APK's logic
	_forget_older_than_apk(record, _apk_logic_seq())
	var seq := _choose(record)
	var extension := BUILTIN_EXTENSION
	if seq > 0:
		var dir := _version_dir(seq)
		if not ProjectSettings.load_resource_pack(dir + "/logic.zip", true):
			_give_up(record, seq, "scripts")
			return
		extension = dir + "/xlqy.gdextension"
	var status := GDExtensionManager.load_extension(extension)
	var loaded := (
		status == GDExtensionManager.LOAD_STATUS_OK
		or status == GDExtensionManager.LOAD_STATUS_ALREADY_LOADED
	)
	if not loaded:
		if seq > 0:
			_give_up(record, seq, "library")
			return
		push_error("[boot] the APK logic failed to load: %d" % status)
	ProjectSettings.set_setting(SEQ_SETTING, seq)
	print("[boot] logic: ", "APK" if seq == 0 else "v%d" % seq)
	get_tree().change_scene_to_file.call_deferred("res://scenes/Main.tscn")


func _version_dir(seq: int) -> String:
	return "%s/versions/%d" % [ROOT, seq]


func _installed(seq: int) -> bool:
	var dir := _version_dir(seq)
	return (
		FileAccess.file_exists(dir + "/logic.zip")
		and FileAccess.file_exists(dir + "/xlqy.gdextension")
		and FileAccess.file_exists(dir + "/libxlqy_godot.so")
	)


## The build of the logic inside this APK, as `scripts/pack-apk.mjs` wrote it.
func _apk_logic_seq() -> int:
	for line in FileAccess.get_file_as_string(APK_FACTS).split("\n"):
		if line.begins_with("logic_seq="):
			return int(line.trim_prefix("logic_seq="))
	return 0


## A new APK keeps the files of the app it replaces, also its installed
## updates. One that is not newer than the APK's logic must never run: it may
## even belong to an earlier game with other assets (2.0 before 3.0).
func _forget_older_than_apk(record: ConfigFile, apk_seq: int) -> void:
	var changed := false
	for key: String in ["seq", "fallback"]:
		var seq := int(record.get_value("logic", key, 0))
		if seq > 0 and seq <= apk_seq:
			record.set_value("logic", key, 0)
			changed = true
	if changed:
		if int(record.get_value("logic", "seq", 0)) == 0:
			record.set_value("logic", "attempts", 0)
		record.save(RECORD)
		print("[boot] the APK has newer logic than an installed update: v%d" % apk_seq)


## The version to load now (0 = the APK's), counting this start against it.
func _choose(record: ConfigFile) -> int:
	var seq := int(record.get_value("logic", "seq", 0))
	if seq <= 0:
		return 0
	var bad: Array = record.get_value("logic", "bad", [])
	var attempts := int(record.get_value("logic", "attempts", 0))
	if bad.has(seq) or attempts >= MAX_ATTEMPTS or not _installed(seq):
		_mark_bad(record, seq)
		seq = int(record.get_value("logic", "seq", 0))
		if seq <= 0 or not _installed(seq):
			record.set_value("logic", "seq", 0)
			record.save(RECORD)
			return 0
		attempts = 0
	record.set_value("logic", "attempts", attempts + 1)
	record.save(RECORD)
	return seq


## Stop using `seq`: fall back to the previous version, else the APK's.
func _mark_bad(record: ConfigFile, seq: int) -> void:
	var bad: Array = record.get_value("logic", "bad", [])
	if not bad.has(seq):
		bad.append(seq)
	var fallback := int(record.get_value("logic", "fallback", 0))
	if bad.has(fallback):
		fallback = 0
	record.set_value("logic", "bad", bad)
	record.set_value("logic", "seq", fallback)
	record.set_value("logic", "fallback", 0)
	record.set_value("logic", "attempts", 0)
	record.save(RECORD)
	push_error("[boot] logic v%d marked bad; next start uses %s" % [
		seq, "the APK logic" if fallback == 0 else "v%d" % fallback
	])


## The update's scripts may already have replaced the APK's: record the
## failure and start a clean process on the fallback.
func _give_up(record: ConfigFile, seq: int, what: String) -> void:
	push_error("[boot] logic v%d failed to load its %s" % [seq, what])
	_mark_bad(record, seq)
	OS.set_restart_on_exit(true, OS.get_cmdline_args())
	get_tree().quit()
