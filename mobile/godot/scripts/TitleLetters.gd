class_name TitleLetters
extends RefCounted

## The material for everything `title_view.rs` letters. One for all: how a
## title looks comes with its quad.

static var _material: ShaderMaterial = null

static func material() -> ShaderMaterial:
	if _material == null:
		_material = ShaderMaterial.new()
		_material.shader = load("res://shaders/title.gdshader")
	return _material
