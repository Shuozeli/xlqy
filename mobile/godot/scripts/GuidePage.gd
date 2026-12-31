class_name GuidePage
extends RefCounted

## 教程: the 「?」 in the head of a window and the page with all tutorials. A
## tap opens the website's guide in the phone's browser. Which window has
## which tutorial is in the shared core (`guide_links`).

const COLUMNS := 5

## The 「?」 of a window. As high as 关闭, so the title row keeps its height.
static func key(topic: String, hud_id: String) -> Button:
	var b := UIKit.btn("?", hud_id, "subtle", 14, 40.0)
	b.custom_minimum_size = Vector2(44, 40)
	b.add_theme_color_override("font_color", UIKit.COL_GOLD)
	b.pressed.connect(func() -> void: UIKit.act("open_guide", topic))
	return b

static func build(host: Control, on_close: Callable) -> void:
	var sh := UIKit.make_sheet("sheet.guide", "教程", [], "", Callable(), on_close)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]
	body.add_child(UIKit.label("点一下，用手机的浏览器打开；看完切回来，游戏还在。", 12, UIKit.COL_MUTED))
	var scroll := ScrollContainer.new()
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(scroll)
	var grid := GridContainer.new()
	grid.columns = COLUMNS
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 8)
	scroll.add_child(grid)
	var topics: PackedStringArray = UIKit.bridge.guide_topics()
	for place in range(0, topics.size(), 2):
		var topic := topics[place]
		var b := UIKit.btn(topics[place + 1], "guide.%s" % topic, "default", 14, 48.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(func() -> void: UIKit.act("open_guide", topic))
		grid.add_child(b)
