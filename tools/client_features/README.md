# Client feature list

The complete list of what a player can do, once for the desktop client and once
for the phone, and the difference between the two. Work on either client starts
and ends here: a feature is not finished while its entry is missing or wrong.

`features/<area>.toml` holds the list. One `[[feature]]` is one thing a player
can do or read, small enough to be right or wrong as a whole ("destroy a bag
item", not "bag").

```toml
[[feature]]
id = "friend.delete"               # <area>.<name>, unique
name = "删除好友"                   # the words the player sees
desktop = "好友窗口 → 删除 → 确定"    # how a desktop player gets there
desktop_events = ["FriendRemove"]  # UiEvent variants; nested as "Social::Team"
desktop_commands = ["FriendRemove"]     # ClientCommand variants that leave the client
phone = "社交 → 关系 → 好友 → 移除"     # "" when there is no way to it
phone_verbs = ["friend_del"]       # act() verbs, as written in the .gd scripts
phone_commands = ["FriendRemove"]
status = "different"
note = "The phone deletes at one tap; the desktop asks first."
tests = ["mobile/test/e2e/09_multiplayer_chat_team_and_friends.e2e.test.ts"]
```

`status`:

| Value | Meaning |
|---|---|
| `same` | both clients do it, with the same rules, confirmations and feedback |
| `different` | the phone has it, but something a player notices differs; `note` says what |
| `missing` | the phone has no way to do it |
| `phone_only` | only the phone has it |
| `not_needed` | belongs to mouse, keyboard or window handling; `note` says what stands in for it |

`tests` names phone tests that really exercise the feature, with the taps a
player makes. A test that calls the command directly does not count.

## The working rule

- A change that adds or changes a feature on **either** client updates its entry
  in the same pull request, and says how the other client does it.
- A phone feature is done only when its status is `same` **and** a phone test
  under `mobile/test/` covers it with real taps.
- The gap only gets smaller. A new `missing` or `different` entry fails the
  check; it needs the owner's consent, not a quick `--accept`.

## The check

```sh
uv run tools/client_features/check.py                # read-only; CI runs this on every pull request
uv run tools/client_features/check.py --write-doc    # after every change of an entry
uv run tools/client_features/check.py --accept       # after closing a gap (or with the owner's consent)
uv run tools/client_features/check.py --code-report  # leads the code gives by itself; never fails
```

It reads the source, not this list, to know what exists, and fails when

- a `UiEvent`, a `ClientCommand`, a window or a phone verb is in no entry;
- an entry names something that the code no longer has, or a verb no script
  under `mobile/godot/scripts` calls;
- a phone verb sends a command that no entry of that verb names;
- `same` hides different commands and no `note` explains why;
- a command that only asks something is not in `answers.toml`, or no test there
  presses the button **and** looks at the window that shows the answer;
- a field, an id, a status, a needed `note` or a test path is wrong;
- `accepted.toml` or `docs/client-features.md` does not match the list.

It cannot see whether rules, confirmations and messages are really the same:
that is what the person who writes `same` has compared.

## More about the fields

- `desktop_events`: a `UiEvent` that carries an enum of actions is named with the
  action (`"Social::Team"`, `"DailyPanel::Task::Drop"`), and every action needs an
  entry. The outer name alone covers none of them. Login and character events are
  written `"Session::Login"`; they are checked when named but not required.
- `desktop_commands`, `phone_commands`: every `ClientCommand` needs an entry. A
  nested one may be exact (`"Team::Invite"`).
- `window`: the `WindowId` this entry opens, `window = "Inventory"`, or a list.
  `"OpenWindow::Inventory"` in `desktop_events` says the same. Every window needs
  one entry.
- `phone_verbs`: one verb may do several things. `"assistant_file:reload"` names the
  verb with its argument, `"assistant_set:medicine"` the first part of a setting path.
- `title`, at the top of an area file, is the heading in the document
  (`title = "背包"`); without it the file name stands there.
- An id usually starts with the name of its file; a file may hold several groups
  (`team.*` and `guild.*` in `social.toml`).

## The other files

| File | What it holds |
|---|---|
| `internal.toml` | parts of the code that no player does, each with a reason |
| `answers.toml` | commands that only ask something, where the answer is shown, and the tests that see it |
| `accepted.toml` | ids that are `missing` or `different` and accepted for now; written by `--accept` |
| `docs/client-features.md` | the list for people to read; written by `--write-doc` |
| `rust_source.py`, `godot_source.py` | read Rust and GDScript |
| `code_facts.py` | what exists: events, commands, windows, verbs |
| `answers.py` | the rules of `answers.toml` |
| `feature_list.py` | the rules, the accepted ids, the document |
| `code_report.py` | `--code-report` |

When the check says that it cannot find something in the source, the code moved:
correct the path at the top of `code_facts.py`.
