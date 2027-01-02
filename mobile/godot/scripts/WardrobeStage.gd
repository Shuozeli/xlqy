class_name WardrobeStage
extends Control

## Live animated sprite & tinted cloth-aura preview stage for Mobile 「外观衣橱」.
## Fetches frames via `UIKit.bridge.wardrobe_player_preview_uri_ex`,
## `wardrobe_aura_preview_uri`, and `pet_preview_uri` with zero gold spent until confirmed.

const FRAME_INTERVAL := 0.16

var _cfg: Dictionary = {}
var _elapsed: float = 0.0
var _frame_idx: int = 0
var _sprite_rect: TextureRect = null
var _aura_rect: TextureRect = null
var _aura_atlas: AtlasTexture = null
var _loading_lbl: Label = null
var _caption_lbl: Label = null
var _last_group: String = ""

func _init(cfg: Dictionary, size_min: Vector2) -> void:
	_cfg = cfg
	custom_minimum_size = size_min
	clip_contents = true
	mouse_filter = Control.MOUSE_FILTER_IGNORE

	var bg := ColorRect.new()
	bg.color = Color(0.045, 0.068, 0.105, 0.96)
	bg.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	bg.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(bg)

	_sprite_rect = TextureRect.new()
	_sprite_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_sprite_rect.offset_top = 18
	_sprite_rect.offset_bottom = -6
	_sprite_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_sprite_rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	_sprite_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_sprite_rect)

	_aura_atlas = AtlasTexture.new()
	_aura_rect = TextureRect.new()
	_aura_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_aura_rect.offset_top = 10
	_aura_rect.offset_bottom = -4
	_aura_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	_aura_rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	_aura_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_aura_rect.visible = false
	add_child(_aura_rect)

	_loading_lbl = UIKit.label("正在加载预览…", 11, UIKit.COL_MUTED)
	_loading_lbl.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_loading_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_loading_lbl.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_loading_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_loading_lbl)

	_caption_lbl = UIKit.label(UIKit.s(cfg, "caption"), 11, UIKit.COL_GOLD)
	_caption_lbl.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	_caption_lbl.offset_top = 2
	_caption_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_caption_lbl.clip_text = true
	_caption_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(_caption_lbl)

	_refresh_textures()

func _process(delta: float) -> void:
	if not is_visible_in_tree():
		return
	_elapsed += delta
	if _elapsed >= FRAME_INTERVAL:
		_elapsed = fmod(_elapsed, FRAME_INTERVAL)
		_frame_idx += 1
		_refresh_textures()
	elif _sprite_rect.texture == null or (_aura_rect.visible and _aura_rect.texture == null):
		_refresh_textures()

func _refresh_textures() -> void:
	if UIKit.bridge == null:
		return
	var mode := UIKit.s(_cfg, "mode", "player")
	var direction := UIKit.i(_cfg, "direction", 4)
	var group := "%s:%d:%s:%d:%d:%d" % [
		mode,
		direction,
		UIKit.s(_cfg, "chrFile"),
		UIKit.i(_cfg, "cloth", 1),
		UIKit.i(_cfg, "weapon", 0),
		UIKit.i(_cfg, "mountId", 0),
	]
	if group != _last_group:
		_last_group = group
		_sprite_rect.texture = null

	var uri := ""
	if mode == "pet":
		uri = str(UIKit.bridge.pet_preview_uri(UIKit.s(_cfg, "chrFile"), direction, _frame_idx))
	else:
		uri = str(UIKit.bridge.wardrobe_player_preview_uri_ex(
			UIKit.s(_cfg, "variant", "warrior-male"),
			direction,
			_frame_idx,
			UIKit.i(_cfg, "cloth", 1),
			UIKit.i(_cfg, "weapon", 0),
			UIKit.i(_cfg, "weaponClass", 0),
			UIKit.i(_cfg, "mountId", 0)
		))

	if uri != "":
		var tex: Texture2D = UIKit.bridge.get_texture(uri)
		if tex != null:
			_sprite_rect.texture = tex
	_loading_lbl.visible = (_sprite_rect.texture == null)

	var cloth_class := UIKit.i(_cfg, "clothClass", 0)
	if mode != "pet" and cloth_class > 0:
		var aura_uri := str(UIKit.bridge.wardrobe_aura_preview_uri(cloth_class, _frame_idx))
		var aura_tex: Texture2D = UIKit.bridge.get_texture(aura_uri) if aura_uri != "" else null
		if aura_tex != null:
			var rect: Rect2 = UIKit.bridge.wardrobe_aura_frame_rect(cloth_class, _frame_idx)
			_aura_atlas.atlas = aura_tex
			_aura_atlas.region = rect
			_aura_rect.texture = _aura_atlas
			var rgb := UIKit.arr(_cfg, "auraTintRgb")
			if rgb.size() >= 3:
				_aura_rect.modulate = Color(float(rgb[0]) / 255.0, float(rgb[1]) / 255.0, float(rgb[2]) / 255.0, 0.90)
			else:
				_aura_rect.modulate = Color(1.0, 1.0, 1.0, 0.90)
			_aura_rect.visible = true
		else:
			_aura_rect.visible = false
	else:
		_aura_rect.visible = false
