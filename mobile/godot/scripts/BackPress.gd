class_name BackPress
extends RefCounted
## Android tells the game of one press of Back twice: as a key and as a
## request to go back. The second can come some frames later, and was then a
## press of its own: from the character page it went on to leave the app.

## The other report of the same press comes within this time after the key was let go.
const PAIR_MS := 400
## A slow phone needs longer for the request. As long as no other press is
## known, a request after a key belongs to that key.
const LATE_MS := 3000

var _source := ""
var _at := -PAIR_MS
## Keys pressed whose requests have not come yet: two quick presses are two
## keys, and then two requests.
var _owed := 0

## Whether the report from `source` ("key" or "request") is a new press.
func is_new(source: String, now_ms: int) -> bool:
	if now_ms - _at >= LATE_MS:
		_owed = 0
	if source == "request" and _owed > 0:
		_owed -= 1
		return false
	if _source != "" and source != _source and now_ms - _at < PAIR_MS:
		return false
	_source = source
	_at = now_ms
	if source == "key":
		_owed += 1
	return true

## The key is let go: a request that belongs to it comes only now.
func key_released(now_ms: int) -> void:
	if _source == "key":
		_at = now_ms
