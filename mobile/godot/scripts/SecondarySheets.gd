class_name SecondarySheets
extends RefCounted

var craft := CraftSheet.new()
var dialogue := DialogueSheet.new()
var map_search := MapSearchSheet.new()
var shop := ShopSheet.new()
var storage := StorageSheet.new()
var social := SocialSheet.new()
var vending_sheet := VendingSheet.new()

## Set by Main: aim the chat drawer at a player.
var whisper: Callable = Callable()

var social_tab: String:
	get: return social.social_tab
	set(v): social.social_tab = v

func _init() -> void:
	social.whisper_cb = _whisper
	for page in [social.guild_page, social.trade_page, vending_sheet]:
		page.whisper = _whisper

func _whisper(pname: String, on_open_sheet: Callable) -> void:
	UIKit.act("chat_target", pname)
	on_open_sheet.call("chat")
	if whisper.is_valid():
		whisper.call(pname)

func on_open_sheet(sheet_id: String) -> void:
	match sheet_id:
		"craft":
			craft.open()
		"map":
			map_search.open()
		"shop":
			shop.open()
		"storage":
			storage.open()
		"social", "guild":
			social.open()
		"vending":
			vending_sheet.tab = ""

func build_craft(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	craft.build(host, snap, on_close, on_open_sheet, rerender)

func build_dialogue(host: Control, convo: Dictionary) -> void:
	dialogue.build(host, convo)

func sync_map_live(snap: Dictionary) -> bool:
	return map_search.sync_live(snap)

func sync_map_guide(snap: Dictionary) -> void:
	map_search.sync_guide(snap)

func build_map_search(host: Control, snap: Dictionary, bridge: Node, on_close: Callable, _rerender: Callable) -> void:
	map_search.build(host, snap, bridge, on_close)

func build_shop(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable, on_open_sheet: Callable) -> void:
	shop.build(host, snap, on_close, rerender, on_open_sheet)

func build_storage(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	storage.build(host, snap, on_close, rerender)

func build_social(host: Control, snap: Dictionary, initial_tab: String, on_open_sheet: Callable, on_close: Callable, rerender: Callable) -> void:
	social.build(host, snap, initial_tab, on_open_sheet, on_close, rerender)

func build_vending(host: Control, snap: Dictionary, on_open_sheet: Callable, on_close: Callable, rerender: Callable) -> void:
	vending_sheet.build(host, snap, on_open_sheet, on_close, rerender)
