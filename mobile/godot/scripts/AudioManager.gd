class_name AudioManager
extends Node

const SFX_POOL_SIZE := 12
const MAX_SAME_URI_VOICES := 3
const BGM_VOLUME_DB := -7.5

var bridge: Node = null
var bgm_player: AudioStreamPlayer = null
var sfx_players: Array[AudioStreamPlayer] = []
var sfx_uris: Array[String] = []
var current_bgm_uri: String = ""
var failed_bgm_uri: String = ""
var music_enabled: bool = true
var sound_enabled: bool = true
var total_sfx_played: int = 0

func _ready() -> void:
	bgm_player = AudioStreamPlayer.new()
	bgm_player.name = "BgmPlayer"
	bgm_player.volume_db = BGM_VOLUME_DB
	bgm_player.finished.connect(func() -> void:
		if music_enabled and current_bgm_uri != "" and bgm_player.stream != null:
			bgm_player.play()
	)
	add_child(bgm_player)

	sfx_players.clear()
	sfx_uris.clear()
	for i in range(SFX_POOL_SIZE):
		var sp := AudioStreamPlayer.new()
		sp.name = "SfxVoice%d" % i
		add_child(sp)
		sfx_players.append(sp)
		sfx_uris.append("")

func poll(bridge_ref: Node) -> void:
	bridge = bridge_ref
	if bridge == null:
		return

	var frame: Dictionary = bridge.poll_audio_frame()
	music_enabled = bool(frame.get("musicEnabled", true))
	sound_enabled = bool(frame.get("soundEnabled", true))
	var desired_bgm := str(frame.get("bgmUri", ""))

	# 1. Sync BGM with System Settings mute toggle & map transitions
	if not music_enabled or desired_bgm == "":
		if bgm_player.playing:
			bgm_player.stop()
		current_bgm_uri = ""
		failed_bgm_uri = ""
	elif desired_bgm != current_bgm_uri and desired_bgm != failed_bgm_uri:
		var stream: AudioStream = bridge.load_audio_stream(desired_bgm, true)
		if stream != null:
			current_bgm_uri = desired_bgm
			failed_bgm_uri = ""
			bgm_player.stream = stream
			bgm_player.volume_db = BGM_VOLUME_DB
			bgm_player.play()
		else:
			current_bgm_uri = ""
			failed_bgm_uri = desired_bgm

	# 2. Sync SFX pool with System Settings mute toggle & voice cap
	if not sound_enabled:
		for i in range(SFX_POOL_SIZE):
			if sfx_players[i].playing:
				sfx_players[i].stop()
				sfx_uris[i] = ""
	else:
		var sfx_list: Array = frame.get("sfx", [])
		for ev in sfx_list:
			if typeof(ev) == TYPE_DICTIONARY:
				var d: Dictionary = ev
				_play_sfx(str(d.get("uri", "")), float(d.get("gain", 0.65)))

	var active_voices := 0
	for p in sfx_players:
		if p.playing:
			active_voices += 1

	bridge.report_audio_telemetry(
		bgm_player.playing,
		current_bgm_uri,
		active_voices,
		total_sfx_played
	)

func _play_sfx(uri: String, gain: float) -> void:
	if uri == "" or bridge == null or not sound_enabled:
		return

	var active_same := 0
	var free_idx := -1
	for i in range(SFX_POOL_SIZE):
		if sfx_players[i].playing:
			if sfx_uris[i] == uri:
				active_same += 1
		elif free_idx < 0:
			free_idx = i

	if active_same >= MAX_SAME_URI_VOICES or free_idx < 0:
		return

	var stream: AudioStream = bridge.load_audio_stream(uri, false)
	if stream == null:
		return

	var p := sfx_players[free_idx]
	sfx_uris[free_idx] = uri
	p.stream = stream
	p.volume_db = clampf(linear_to_db(clampf(gain, 0.01, 1.0)), -42.0, 0.0)
	p.play()
	total_sfx_played += 1
