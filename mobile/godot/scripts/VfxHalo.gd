class_name VfxHalo
extends RefCounted

## Shared ShaderMaterial for 3.0.8 skill-VFX alpha-halo removal (`vfx_halo.gdshader`).
## Mirrors `TitleLetters.gd` and `xlqy_core::skill_presentation::vfx_halo`.
## Strictly for skill VFX layers — never apply to actors, terrain, or UI.

const COL5_ALPHA_CUT := 31.0 / 255.0
const COL5_ALPHA_GAMMA := 1.6
const COL6_ALPHA_CUT := 47.0 / 255.0
const COL6_ALPHA_GAMMA := 1.8

static var _material: ShaderMaterial = null

static func material() -> ShaderMaterial:
	if _material == null:
		_material = ShaderMaterial.new()
		_material.shader = load("res://shaders/vfx_halo.gdshader")
		apply_params(COL5_ALPHA_CUT, COL5_ALPHA_GAMMA)
	return _material

static func apply_params(alpha_cut: float, alpha_gamma: float) -> void:
	var mat := material()
	mat.set_shader_parameter("alpha_cut", clampf(alpha_cut, 0.0, 0.5))
	mat.set_shader_parameter("alpha_gamma", clampf(alpha_gamma, 0.5, 4.0))
