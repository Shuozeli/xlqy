#!/usr/bin/env python3
"""Build the review-only catalogue used to plan complete main-story E2E runs."""

from __future__ import annotations

import hashlib
import json
import re
from collections import Counter
from pathlib import Path, PureWindowsPath


ROOT = Path(__file__).resolve().parents[1]
TASK_IR = ROOT / "data/tasks/scripts.fbs"
PRESENTATION = ROOT / "data/tasks/task_presentation.json"
OBJECTIVES = ROOT / "data/tasks/task_objectives.json"
POPULATIONS = ROOT / "data/monsters/by_map.json"
DIALOGUES = ROOT / "data/dialogues/maps"
OUTPUT = ROOT / "data/tasks/main_story_e2e_catalogue.json"

ARC_ORDER = {
    "第一章": 0,
    "【序篇】": 10,
    "【牛刀小试】": 20,
    "【十步一杀】": 30,
    "【纵横天下】": 40,
    "【跃马江湖】": 50,
    "【月落西陲】": 60,
    "【仙河饮马】": 70,
    "第二章": 100,
    "【错落江湖－仙】": 110,
    "【飞飞仙女－仙】": 120,
    "【天外飞仙－仙】": 130,
    "【错落江湖－魔】": 210,
    "【魔界四将－魔】": 220,
    "【潇湘五丑－魔】": 230,
}

EXPECTED_ARC_COUNTS = {
    "第一章": 1,
    "【序篇】": 9,
    "【牛刀小试】": 4,
    "【十步一杀】": 9,
    "【纵横天下】": 4,
    "【跃马江湖】": 4,
    "【月落西陲】": 4,
    "【仙河饮马】": 4,
    "第二章": 1,
    "【错落江湖－仙】": 5,
    "【飞飞仙女－仙】": 5,
    "【天外飞仙－仙】": 5,
    "【错落江湖－魔】": 5,
    "【魔界四将－魔】": 5,
    "【潇湘五丑－魔】": 5,
}

DIALOGUE_CACHE: dict[Path, dict] = {}
SERVER_SCRIPTS_BY_PATH: dict[str, dict] = {}

# Some original chapter tasks are parent logs whose child is gated entirely by
# an NPC talk guard, rather than by a SetTaskLog(parent, N) in the child's
# reward script. Preserve those source edges explicitly so the controller does
# not probe an otherwise-valid child offer before its dialogue guard is legal.
SOURCE_DIALOGUE_NESTED_GATES = {
    "风花雪月": [{
        "id": "太公垂钓",
        "required_parent_step": 0,
        "evidence": [{
            "dialogue_source": "data/dialogues/maps/杭州城/渔翁.json",
            "guard_node_id": "Main_17",
            "raw": "If($风花雪月 != 1)",
        }, {
            "dialogue_source": "data/dialogues/maps/天目山/风月婆婆.json",
            "grant_node_id": "Main_62",
            "raw": 'RunTask("\\Task\\主线任务\\风花雪月奖励.txt")',
        }],
    }],
    "太公垂钓": [{
        "id": "青炔火玉",
        "required_parent_step": 2,
        "evidence": [{
            "dialogue_source": "data/dialogues/maps/杭州城/渔翁.json",
            "guard_node_id": "Main_55",
            "raw": "If($青炔火玉 != 3)",
        }, {
            "dialogue_source": "data/dialogues/maps/杭州城/太公佑.json",
            "grant_node_id": "Main_29",
            "raw": 'RunTask("\\Task\\主线任务\\太公佑奖励.txt")',
        }, {
            "dialogue_source": "data/dialogues/maps/杭州城/文清.json",
            "grant_node_id": "Main_32",
            "raw": 'RunTask("\\Task\\主线任务\\文清奖励.txt")',
        }],
    }],
}

# These are source-script actor constraints on the *task-starting* RunTask
# edge, not generic NPC availability.  青炔火玉 deliberately gives the two
# members of an opposite-sex team different first objectives: the male actor
# starts at 太公佑, while the female actor starts at 文清.  The providers remain
# usable by both actors at later variables, so keep the constraint on the
# activation edge itself.
SOURCE_TASK_START_ACTOR_GENDERS = {
    ("青炔火玉", "太公佑"): "male",
    ("青炔火玉", "文清"): "female",
}
SOURCE_TASK_START_NODES = {
    ("青炔火玉", "太公佑"): {"Main_29"},
    ("青炔火玉", "文清"): {"Main_32"},
}


def canonical_task_id(task_id: str) -> str:
    """Match executable task-variable identities, not padded file stems."""
    return task_id.strip()


def load(path: Path):
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def load_dialogue(path: Path) -> dict:
    if path not in DIALOGUE_CACHE:
        DIALOGUE_CACHE[path] = load(path) if path.is_file() else {}
    return DIALOGUE_CACHE[path]


def dialogue_procedure(node: dict) -> str:
    """Return the selected-client Proc prefix preserved in an extracted node id."""
    return node.get("id", "").rsplit("_", 1)[0]


def normalized_virtual_path(path: str) -> str:
    return path.replace("/", "\\").casefold()


def command_started_task_ids(command: str) -> set[str]:
    """Resolve task records created directly or through one exact RunTask.

    Some original offers create their task record inside a called task script
    instead of placing ``AddTaskLog`` on the dialogue response itself.  Keep
    that source call edge so runtime discovery can select the real acceptance
    option without guessing from review order.  魔种初踪 is the first such
    main-story transition: 马致远 calls 给原界珠.txt, which writes its first
    visible task log with ``SetTaskLog``.
    """
    direct = re.fullmatch(r'AddTaskLog\("([^"]+)"\)', command)
    if direct is not None:
        return {direct.group(1)}
    run_task = re.fullmatch(r'RunTask\("([^"]+)"\)', command)
    if run_task is None:
        return set()
    script = SERVER_SCRIPTS_BY_PATH.get(normalized_virtual_path(run_task.group(1)))
    if script is None:
        return set()
    zero_guard_task_ids = {
        instruction.get("left", {}).get("name")
        for instruction in script.get("instructions", [])
        if instruction.get("op") == "if"
        and instruction.get("left", {}).get("kind") == "variable"
        and instruction.get("operator", {}).get("normalized") == "=="
        and instruction.get("right", {}).get("kind") == "integer"
        and instruction.get("right", {}).get("value") == 0
    }
    result = set()
    for instruction in script.get("instructions", []):
        if instruction.get("op") != "host_call":
            continue
        host_name = instruction.get("host_name")
        arguments = instruction.get("arguments", [])
        if host_name == "AddTaskLog" and arguments:
            argument = arguments[0]
            task_id = argument.get("value") if argument.get("kind") == "string" else None
        elif (
            host_name == "SetTaskLog"
            and len(arguments) >= 2
            and arguments[1].get("kind") == "integer"
            and arguments[1].get("value") == 1
        ):
            argument = arguments[0]
            task_id = argument.get("name") if argument.get("kind") == "variable" else None
            if task_id not in zero_guard_task_ids:
                task_id = None
        else:
            task_id = None
        if task_id:
            result.add(task_id)
    return result


def section(definition: dict, name: str) -> list[dict]:
    match = next((value for value in definition.get("sections", []) if value["name"] == name), None)
    return [] if match is None else match["entries"]


def value(entries: list[dict], key: str, default=""):
    match = next((entry for entry in entries if entry["key"] == key), None)
    return default if match is None else match["value"]


def mentions_task(script: dict, task_id: str) -> bool:
    for instruction in script["instructions"]:
        if any(
            argument.get("kind") == "variable" and argument.get("name") == task_id
            for argument in instruction.get("arguments", [])
        ):
            return True
        raw = instruction.get("raw", "")
        if f"${task_id}" in raw or f'"{task_id}"' in raw:
            return True
    return False


def story_chapter(task_id: str, arc: str, layers: list[str]) -> int:
    if "第一章" in layers or arc == "第一章" or task_id == "序言":
        return 1
    if "第二章" in layers or arc == "第二章" or task_id == "序言二":
        return 2
    if arc == "【序篇】":
        return 1
    raise ValueError(f"main-story task has no chapter: {task_id} ({arc}, {layers})")


def story_lane(chapter: int, arc: str) -> str:
    if chapter == 1 or arc in {"第一章", "第二章"}:
        return "shared"
    if "－仙" in arc:
        return "immortal"
    if "－魔" in arc:
        return "demon"
    raise ValueError(f"second-chapter task has no persona lane: {arc}")


def capabilities(host_names: set[str], steps: list[dict]) -> list[str]:
    result = {"dialogue", "navigation"}
    if any(step["requirements"] for step in steps):
        result.add("objective_progress")
    if host_names & {"GiveItem", "GiveTaskItem", "GetItem", "TakeItem"}:
        result.add("inventory")
    if host_names & {"SetKillNum", "GetKillNum", "DelKillNpc"}:
        result.add("combat")
    if host_names & {"AddNpc", "AddPosNpc", "AddMapNpc", "AddMapNpcPos", "RandomNpcPos"}:
        result.add("scripted_spawn")
    if host_names & {"GetTeamNum", "SetTeamLog", "AddTeamLog", "GetTeamTaskLog"}:
        result.add("team")
    if host_names & {"GetSex", "GetProfession", "GetClassType", "Random"}:
        result.add("persona_branch")
    if any(step["timer_seconds"] > 0 for step in steps):
        result.add("controlled_clock")
    return sorted(result)


def steps_with_scripted_kills(objective: dict, related_scripts: list[dict]) -> list[dict]:
    """Join prose-only kill steps to the selected server reward script.

    This mirrors the production objective catalogue: an exact reward script
    must reset one kill variable and guard it with one positive ``< N``
    threshold, while exactly one source task step names that target.  The E2E
    catalogue then sees the same typed objective that production materializes.
    """
    derived_by_step: dict[int, list[dict]] = {}
    for script in related_scripts:
        stem = PureWindowsPath(script["virtual_path"]).stem
        if stem != f'{objective["id"]}奖励':
            continue
        targets = {
            instruction.get("arguments", [{}])[0].get("name")
            for instruction in script["instructions"]
            if instruction.get("op") == "host_call"
            and instruction.get("host_name") in {"SetKillNum", "SetKillNpc"}
            and instruction.get("arguments")
            and instruction["arguments"][0].get("kind") == "variable"
        }
        for target in sorted(target for target in targets if target):
            thresholds = {
                instruction.get("right", {}).get("value")
                for instruction in script["instructions"]
                if instruction.get("op") == "if"
                and instruction.get("left", {}).get("kind") == "variable"
                and instruction.get("left", {}).get("name") == target
                and instruction.get("operator", {}).get("normalized") == "<"
                and instruction.get("right", {}).get("kind") == "integer"
                and instruction.get("right", {}).get("value", 0) > 0
            }
            if len(thresholds) != 1:
                continue
            matching_steps = [
                step for step in objective["steps"]
                if target in step.get("requirement_text", "")
                or target in step.get("description", "")
            ]
            if len(matching_steps) != 1:
                continue
            step = matching_steps[0]
            if any(requirement["name"] == target for requirement in step["requirements"]):
                continue
            derived_by_step.setdefault(step["index"], []).append({
                "name": target,
                "required": next(iter(thresholds)),
                "progress_resolution": "compiled-scripted-kill-counter",
            })

    return [{
        "index": step["index"],
        "npc_names": step["npc_names"],
        "npc_candidates": [],
        "timer_seconds": step["timer_seconds"],
        "requirements": [{
            "name": requirement["name"],
            "required": requirement["required"],
            "progress_resolution": requirement["progress_resolution"],
        } for requirement in step["requirements"]] + derived_by_step.get(step["index"], []),
    } for step in objective["steps"]]


def dialogue_task_offers(dialogue: Path) -> list[dict]:
    """Resolve source task acceptance choices from the extracted NPC dialogue.

    The extracted dialogue preserves ordered source choices and the response
    node that owns ``AddTaskLog`` or calls one exact script which creates the
    initial task log.  Preserve both pieces so the browser controller does not
    guess that option zero means "accept" merely from a translated label.  If
    a procedure contains both forms, the direct ``AddTaskLog`` is the stronger
    grant marker and suppresses a later repeated script call.
    """
    if not dialogue.is_file():
        return []
    nodes = load_dialogue(dialogue).get("nodes", [])
    result_by_choice: dict[tuple[str, str], dict] = {}
    for node_index, node in enumerate(nodes):
        procedure = dialogue_procedure(node)
        commands = node.get("metadata", {}).get("cmds", [])
        for command in commands:
            started_task_ids = command_started_task_ids(command)
            for task_id in sorted(started_task_ids):
                choice_node = next(
                    (
                        candidate for candidate in reversed(nodes[:node_index])
                        if dialogue_procedure(candidate) == procedure
                        and candidate.get("options")
                    ),
                    None,
                )
                if choice_node is None or len(choice_node["options"]) < 2:
                    continue
                offer = {
                    "task_id": task_id,
                    "accept_choice_index": 0,
                    "accept_choice_text": choice_node["options"][0]["text"],
                    "reject_choice_index": 1,
                    "choice_node_id": choice_node["id"],
                    "grant_node_id": node["id"],
                    "evidence": {
                        "dialogue_source": str(dialogue.relative_to(ROOT)),
                        "grant_command": command,
                        "grant_response_text": node["text"],
                    },
                }
                actor_gender = SOURCE_TASK_START_ACTOR_GENDERS.get(
                    (task_id, dialogue.stem)
                )
                if actor_gender is not None:
                    offer["actor_gender"] = actor_gender
                key = (task_id, choice_node["id"])
                existing = result_by_choice.get(key)
                if existing is None or command.startswith('AddTaskLog("'):
                    result_by_choice[key] = offer
    return list(result_by_choice.values())


def dialogue_task_progression_choices(dialogue: Path, task_id: str) -> list[dict]:
    """Resolve a source choice that advances an already-active task.

    Unlike an offer, these branches do not call ``AddTaskLog``.  The selected
    response instead reaches a node that writes the exact task variable.  Keep
    the nearest preceding source choice and its transition command so the E2E
    controller can accept only an exact, provider-scoped match.
    """
    if not dialogue.is_file():
        return []
    nodes = load_dialogue(dialogue).get("nodes", [])
    result_by_choice: dict[tuple[str, str], dict] = {}
    prefix = f"SetTaskVar(${task_id},"
    for node_index, node in enumerate(nodes):
        procedure = dialogue_procedure(node)
        commands = node.get("metadata", {}).get("cmds", [])
        for command in commands:
            if not command.startswith(prefix) or not command.endswith(")"):
                continue
            choice_node = next(
                (
                    candidate for candidate in reversed(nodes[:node_index])
                    if dialogue_procedure(candidate) == procedure
                    and len(candidate.get("options", [])) >= 2
                ),
                None,
            )
            if choice_node is None:
                continue
            key = (task_id, choice_node["id"])
            result_by_choice.setdefault(key, {
                "task_id": task_id,
                "choice_index": 0,
                "choice_text": choice_node["options"][0]["text"],
                "choice_node_id": choice_node["id"],
                "transition_node_id": node["id"],
                "evidence": {
                    "dialogue_source": str(dialogue.relative_to(ROOT)),
                    "transition_command": command,
                    "transition_response_text": node.get("text", ""),
                },
            })
    return list(result_by_choice.values())


def dialogue_task_links(dialogue: Path, task_id: str) -> list[dict]:
    """Return source dialogue nodes that reference one exact task id."""
    result = []
    for node in load_dialogue(dialogue).get("nodes", []):
        for command in node.get("metadata", {}).get("cmds", []):
            reward_script_reference = (
                command.startswith('RunTask("')
                and f'\\{task_id}奖励.txt")' in command
            )
            if (
                f'"{task_id}"' not in command
                and f'${task_id}' not in command
                and not reward_script_reference
            ):
                continue
            result.append({
                "node_id": node["id"],
                "speaker": node.get("speaker", ""),
                "text": node.get("text", ""),
                "command": command,
                "dialogue_source": str(dialogue.relative_to(ROOT)),
            })
    return result


def dialogue_task_script_links(dialogue: Path, task_id: str) -> list[dict]:
    """Return RunTask edges whose exact target script operates on the task.

    These are execution evidence, not provider-selection links.  Keeping the
    edge separate prevents a shared task script from making every caller look
    like a valid hand-in NPC for every step.
    """
    result = []
    for node in load_dialogue(dialogue).get("nodes", []):
        for command in node.get("metadata", {}).get("cmds", []):
            run_task = re.fullmatch(r'RunTask\("([^"]+)"\)', command)
            if run_task is None:
                continue
            script = SERVER_SCRIPTS_BY_PATH.get(
                normalized_virtual_path(run_task.group(1))
            )
            if script is None or not mentions_task(script, task_id):
                continue
            starts_task = any(
                instruction.get("op") == "host_call"
                and instruction.get("host_name") in {
                    "AddTaskLog", "AddTeamLog"
                }
                and any(
                    (
                        argument.get("kind") == "variable"
                        and argument.get("name") == task_id
                    ) or (
                        argument.get("kind") == "string"
                        and argument.get("value") == task_id
                    )
                    for argument in instruction.get("arguments", [])[:1]
                )
                for instruction in script["instructions"]
            )
            exact_start_nodes = SOURCE_TASK_START_NODES.get(
                (task_id, dialogue.stem)
            )
            if exact_start_nodes is not None:
                starts_task = starts_task and node["id"] in exact_start_nodes
            actor_gender = SOURCE_TASK_START_ACTOR_GENDERS.get(
                (task_id, dialogue.stem)
            ) if starts_task else None
            task_variable_writes = []
            for instruction in script["instructions"]:
                if (
                    instruction.get("op") != "host_call"
                    or instruction.get("host_name") != "SetTaskVar"
                ):
                    continue
                arguments = instruction.get("arguments", [])
                if (
                    len(arguments) < 2
                    or arguments[0].get("kind") != "variable"
                    or arguments[0].get("name") != task_id
                    or arguments[1].get("kind") != "integer"
                ):
                    continue
                task_variable_writes.append({
                    "value": arguments[1]["value"],
                    "script": script["virtual_path"],
                    "source_line": instruction["source_line"],
                    "raw": instruction["raw"],
                })
            task_guards = []
            for node_command in node.get("metadata", {}).get("cmds", []):
                guard = re.fullmatch(
                    rf"If\(\${re.escape(task_id)}\s*==\s*(\d+)\)",
                    node_command,
                )
                if guard is not None:
                    task_guards.append({
                        "operator": "==",
                        "value": int(guard.group(1)),
                        "raw": node_command,
                    })
            result.append({
                "node_id": node["id"],
                "speaker": node.get("speaker", ""),
                "text": node.get("text", ""),
                "command": command,
                "target_script": script["virtual_path"],
                "starts_task": starts_task,
                "actor_gender": actor_gender,
                "task_variable_writes": task_variable_writes,
                "task_guards": task_guards,
                "dialogue_source": str(dialogue.relative_to(ROOT)),
            })
    return result


def step_dialogue_candidates(
    step: dict,
    candidates: list[dict],
    inherited_map_names: set[str],
) -> tuple[list[dict], set[str]]:
    """Recover omitted source NPC rows from task prose and reward-script links.

    Some original main-story definitions intentionally omit ``NpcN`` rows but
    still name the provider in their task text.  The NPC dialogue then calls
    the task's exact reward script.  Require both sources: prose alone is not
    executable evidence and a shared reward script alone can have several
    stage-specific providers.
    """
    prose = f'{step.get("requirement_text", "")} {step.get("description", "")}'
    mentioned_maps = {
        candidate["map"] for candidate in candidates if candidate["map"] in prose
    }
    effective_maps = mentioned_maps or inherited_map_names
    exact_names = [candidate for candidate in candidates if candidate["npc_name"] in prose]
    if effective_maps:
        exact_names = [
            candidate for candidate in exact_names if candidate["map"] in effective_maps
        ]
    if exact_names:
        selected = exact_names
    elif effective_maps:
        selected = [candidate for candidate in candidates if candidate["map"] in effective_maps]
    else:
        selected = []
    return selected, mentioned_maps or inherited_map_names


def narrative_recipient_candidates(
    task_id: str,
    step: dict,
    candidates: list[dict],
    populations_by_map: dict[str, list[dict]],
) -> list[dict]:
    """Resolve an explicit recipient title from the source requirement text.

    Original task records sometimes say who receives the hand-in without
    naming that NPC in an ``NpcN`` row or repeating the task id in the
    extracted dialogue commands.  Prefer the grammatical recipient after an
    explicit ``告诉`` action; matching arbitrary nouns from the description
    would incorrectly select actors merely mentioned in the story (for
    example 慧清 instead of 慧明方丈).
    """
    requirement = step.get("requirement_text", "")
    match = re.search(r"告诉([\u4e00-\u9fff]{2,8})(?:[，。！!？?]|$)", requirement)
    if match is None:
        return []
    recipient = match.group(1)
    candidate_maps = {candidate["map"] for candidate in candidates}
    effective_maps = candidate_maps if len(candidate_maps) == 1 else set()
    matches = []
    for map_name, rows in populations_by_map.items():
        if effective_maps and map_name not in effective_maps:
            continue
        for row in rows:
            if row.get("interaction") != "Talk" or not row["name"].endswith(recipient):
                continue
            dialogue = DIALOGUES / map_name / f'{row["name"]}.json'
            matches.append({
                "npc_name": row["name"],
                "map": map_name,
                "x": row["x"],
                "y": row["y"],
                "spawn_id": row.get("spawn_id"),
                "population_source": "data/monsters/by_map.json",
                "dialogue_source": str(dialogue.relative_to(ROOT)) if dialogue.is_file() else None,
                "task_links": dialogue_task_links(dialogue, task_id),
                "task_offers": [
                    offer for offer in dialogue_task_offers(dialogue)
                    if offer["task_id"] == task_id
                ],
                "task_progression_choices": dialogue_task_progression_choices(dialogue, task_id),
                "narrative_recipient_evidence": {
                    "requirement_text": requirement,
                    "recipient": recipient,
                    "match_policy": "unique-same-map-npc-name-suffix",
                },
            })
    return matches if len(matches) == 1 else []


def narrative_exact_npc_candidates(
    task_id: str,
    step: dict,
    populations_by_map: dict[str, list[dict]],
) -> list[dict]:
    """Join full NPC/map names written in the original requirement to population rows."""
    requirement = re.sub(r"<[^>]+>", "", step.get("requirement_text", ""))
    mentioned_maps = {
        map_name for map_name in populations_by_map
        if map_name in requirement or map_name.replace("秘道", "密道") in requirement
    }
    matches = []
    for map_name, rows in populations_by_map.items():
        if mentioned_maps and map_name not in mentioned_maps:
            continue
        for row in rows:
            if row.get("interaction") != "Talk" or row["name"] not in requirement:
                continue
            dialogue = DIALOGUES / map_name / f'{row["name"]}.json'
            matches.append({
                "npc_name": row["name"],
                "map": map_name,
                "x": row["x"],
                "y": row["y"],
                "spawn_id": row.get("spawn_id"),
                "population_source": "data/monsters/by_map.json",
                "dialogue_source": str(dialogue.relative_to(ROOT)) if dialogue.is_file() else None,
                "task_links": dialogue_task_links(dialogue, task_id),
                "task_offers": [
                    offer for offer in dialogue_task_offers(dialogue)
                    if offer["task_id"] == task_id
                ],
                "task_progression_choices": dialogue_task_progression_choices(dialogue, task_id),
                "narrative_npc_evidence": {
                    "requirement_text": step.get("requirement_text", ""),
                    "normalized_requirement_text": requirement,
                    "match_policy": "full-source-npc-name-and-mentioned-map",
                },
            })
    return matches


def task_dialogue_candidates(
    task_id: str, populations_by_map: dict[str, list[dict]]
) -> list[dict]:
    candidates = []
    for map_name, rows in populations_by_map.items():
        for row in rows:
            if row.get("interaction") != "Talk":
                continue
            dialogue = DIALOGUES / map_name / f'{row["name"]}.json'
            links = dialogue_task_links(dialogue, task_id)
            script_links = dialogue_task_script_links(dialogue, task_id)
            offers = [
                offer for offer in dialogue_task_offers(dialogue)
                if offer["task_id"] == task_id
            ]
            transition_script_links = [
                link for link in script_links
                if link.get("task_variable_writes")
            ]
            if not links and not offers and not transition_script_links:
                continue
            nodes_by_id = {
                node["id"]: node for node in load_dialogue(dialogue).get("nodes", [])
            }
            existing_link_keys = {(link["node_id"], link["command"]) for link in links}
            for offer in offers:
                command = offer["evidence"]["grant_command"]
                key = (offer["grant_node_id"], command)
                if key in existing_link_keys:
                    continue
                node = nodes_by_id[offer["grant_node_id"]]
                links.append({
                    "node_id": node["id"],
                    "speaker": node.get("speaker", ""),
                    "text": node.get("text", ""),
                    "command": command,
                    "dialogue_source": str(dialogue.relative_to(ROOT)),
                })
            candidates.append({
                "npc_name": row["name"],
                "map": map_name,
                "x": row["x"],
                "y": row["y"],
                "spawn_id": row.get("spawn_id"),
                "population_source": "data/monsters/by_map.json",
                "dialogue_source": str(dialogue.relative_to(ROOT)),
                "task_links": links,
                "task_script_links": script_links,
                "task_offers": offers,
                "task_progression_choices": dialogue_task_progression_choices(dialogue, task_id),
            })
    return sorted(candidates, key=lambda candidate: (
        candidate["map"], candidate["npc_name"], candidate["x"], candidate["y"]
    ))


def npc_candidates(
    npc_names: list[str], populations_by_map: dict[str, list[dict]]
) -> list[dict]:
    candidates = []
    for ordinal, npc_name in enumerate(npc_names):
        for map_name, rows in populations_by_map.items():
            for row in rows:
                if row["name"] != npc_name or row.get("interaction") != "Talk":
                    continue
                dialogue = DIALOGUES / map_name / f"{npc_name}.json"
                candidates.append({
                    "ordinal": ordinal,
                    "npc_name": npc_name,
                    "map": map_name,
                    "x": row["x"],
                    "y": row["y"],
                    "spawn_id": row.get("spawn_id"),
                    "population_source": "data/monsters/by_map.json",
                    "dialogue_source": str(dialogue.relative_to(ROOT)) if dialogue.is_file() else None,
                    "task_offers": dialogue_task_offers(dialogue),
                })
    return sorted(
        candidates,
        key=lambda provider: (provider["ordinal"], provider["map"], provider["npc_name"]),
    )


def prerequisite_tasks(
    task_id: str,
    related_scripts: list[dict],
    task_definitions_by_id: dict[str, dict],
    objective_by_id: dict[str, dict],
    main_story_ids: set[str],
    populations_by_map: dict[str, list[dict]],
) -> list[dict]:
    """Return source task-log gates that must be completed by real play.

    Main-story reward scripts can gate their next state on ordinary tasks that
    are not themselves part of the 70-task catalogue.  Those dependencies are
    execution scope, not fixture setup: for example, 洗心先贤 reads eleven
    【启缘篇】 task logs before it can advance.  Restrict the scan to the
    task's own 主线任务 script so generic deletion/reset scripts do not create
    false dependencies.
    """
    evidence_by_id: dict[str, list[dict]] = {}
    for script in related_scripts:
        path = script["virtual_path"]
        basename = PureWindowsPath(path).stem
        if "\\主线任务\\" not in path or not basename.startswith(task_id):
            continue
        for instruction in script["instructions"]:
            if instruction.get("op") != "host_call" or instruction.get("host_name") != "GetTaskLog":
                continue
            for argument in instruction.get("arguments", []):
                dependency_id = argument.get("name") if argument.get("kind") == "variable" else None
                if (
                    dependency_id is None
                    or dependency_id == task_id
                    or dependency_id in main_story_ids
                    or dependency_id not in task_definitions_by_id
                ):
                    continue
                evidence_by_id.setdefault(dependency_id, []).append({
                    "script": path,
                    "source_line": instruction["source_line"],
                    "raw": instruction["raw"],
                })

    result = []
    for dependency_id in sorted(evidence_by_id):
        definition = task_definitions_by_id[dependency_id]
        completion_steps = int(value(section(definition, "属性"), "完成", "0"))
        objective = objective_by_id[dependency_id]
        first_step = min(objective["steps"], key=lambda step: step["index"])
        provider_candidates = npc_candidates(first_step["npc_names"], populations_by_map)
        result.append({
            "id": dependency_id,
            "completion_steps": completion_steps,
            "provider_candidates": provider_candidates,
            "dialogue_candidates": task_dialogue_candidates(
                dependency_id, populations_by_map
            ),
            "steps": [{
                "index": step["index"],
                "npc_names": step["npc_names"],
                "npc_candidates": npc_candidates(step["npc_names"], populations_by_map),
                "timer_seconds": step["timer_seconds"],
                "requirements": [{
                    "name": requirement["name"],
                    "required": requirement["required"],
                    "progress_resolution": requirement["progress_resolution"],
                } for requirement in step["requirements"]],
            } for step in objective["steps"]],
            "evidence": evidence_by_id[dependency_id],
        })
    return result


def main_story_progression_prerequisites(
    task_id: str,
    related_scripts: list[dict],
    main_story_ids: set[str],
    task_definitions_by_id: dict[str, dict],
) -> list[dict]:
    """Find main-story child tasks that advance a parent task-log step.

    仁心之祸 is the source example: completing 元元师太, 红叶剑客, and
    奇人丑丑 sets its parent log to steps 1, 2, and 3 respectively.  These are
    real nested execution gates even though all four tasks also belong to the
    70-task persona run.
    """
    result = []
    for script in related_scripts:
        if "\\主线任务\\" not in script["virtual_path"]:
            continue
        if PureWindowsPath(script["virtual_path"]).stem == f"{task_id}奖励":
            continue
        # Original coupled chapters do not consistently use GetTaskLog for
        # their child gate.  太公垂钓 is completed by 杜十娘奖励2 after exact
        # GetTeamTaskVar/GetTaskVar reads of 月色五香.  All four source state
        # readers are authoritative task dependencies when the same script
        # writes this parent task's log.
        source_task_readers = {
            "GetTaskLog",
            "GetTaskVar",
            "GetTeamTaskLog",
            "GetTeamTaskVar",
        }
        child_ids = {
            argument.get("name")
            for instruction in script["instructions"]
            if instruction.get("op") == "host_call"
            and instruction.get("host_name") in source_task_readers
            for argument in instruction.get("arguments", [])
            if argument.get("kind") == "variable"
            and argument.get("name") in main_story_ids
            and argument.get("name") != task_id
        }
        if len(child_ids) > 1:
            # 十方之墓 keeps three sibling main-story logs behind the same
            # parent step.  Each original `If(child != completion)` return is
            # a real prerequisite gate; associate it with the nearest earlier
            # exact parent-step guard instead of discarding the whole script
            # merely because it names more than one child.
            parent_guards = [
                instruction
                for instruction in script["instructions"]
                if instruction.get("op") == "if"
                and instruction.get("left", {}).get("kind") == "variable"
                and instruction["left"].get("name") == task_id
                and instruction.get("operator", {}).get("normalized") == "=="
                and instruction.get("right", {}).get("kind") == "integer"
            ]
            for instruction in script["instructions"]:
                if (
                    instruction.get("op") != "if"
                    or instruction.get("left", {}).get("kind") != "variable"
                    or instruction["left"].get("name") not in child_ids
                    or instruction.get("operator", {}).get("normalized") != "!="
                    or instruction.get("right", {}).get("kind") != "integer"
                ):
                    continue
                child_id = instruction["left"]["name"]
                completion_steps = int(value(
                    section(task_definitions_by_id[child_id], "属性"),
                    "完成",
                    "0",
                ))
                if instruction["right"].get("value") != completion_steps:
                    continue
                preceding_guards = [
                    guard for guard in parent_guards
                    if guard["source_line"] < instruction["source_line"]
                ]
                if not preceding_guards:
                    continue
                parent_guard = max(preceding_guards, key=lambda guard: guard["source_line"])
                result.append({
                    "id": child_id,
                    "required_parent_step": parent_guard["right"]["value"],
                    "evidence": [{
                        "script": script["virtual_path"],
                        "source_line": instruction["source_line"],
                        "raw": instruction["raw"],
                    }],
                })
            continue
        if len(child_ids) != 1:
            continue
        child_id = next(iter(child_ids))
        for instruction in script["instructions"]:
            if instruction.get("op") != "host_call" or instruction.get("host_name") != "SetTaskLog":
                continue
            arguments = instruction.get("arguments", [])
            if len(arguments) < 2:
                continue
            if arguments[0].get("kind") != "variable" or arguments[0].get("name") != task_id:
                continue
            if arguments[1].get("kind") != "integer" or arguments[1].get("value", 0) <= 0:
                continue
            parent_target_step = arguments[1]["value"]
            result.append({
                "id": child_id,
                "required_parent_step": parent_target_step - 1,
                "evidence": [{
                    "script": script["virtual_path"],
                    "source_line": instruction["source_line"],
                    "raw": instruction["raw"],
                }],
            })
    unique = {
        (entry["id"], entry["required_parent_step"]): entry for entry in result
    }
    return [unique[key] for key in sorted(unique, key=lambda item: (item[1], item[0]))]


def source_dialogue_nested_gates(task_id: str) -> list[dict]:
    """Return audited child gates expressed only by original NPC dialogue."""
    return [dict(entry) for entry in SOURCE_DIALOGUE_NESTED_GATES.get(task_id, [])]


def main() -> None:
    import sys as _sys
    _sys.path.insert(0, str(ROOT / "tools"))
    import script_ir  # noqa: E402
    task_ir = script_ir.load_scripts(TASK_IR)
    SERVER_SCRIPTS_BY_PATH.clear()
    SERVER_SCRIPTS_BY_PATH.update({
        normalized_virtual_path(script["virtual_path"]): script
        for script in task_ir["server_scripts"]
    })
    objective_by_id = {
        canonical_task_id(task["id"]): {**task, "id": canonical_task_id(task["id"])}
        for task in load(OBJECTIVES)["tasks"]
    }
    populations_by_map = load(POPULATIONS)
    task_definitions = [
        {
            "id": t["id"],
            "source": t.get("source", {}),
            "sections": [
                {"name": "层次", "entries": t.get("hierarchy", [])},
                {
                    "name": "属性",
                    "entries": [
                        {"key": "类型", "value": t.get("task_type", "")},
                        {"key": "完成", "value": str(t.get("completion_steps", 0))},
                    ],
                },
            ],
        }
        for t in load(PRESENTATION)["tasks"]
    ]
    task_definitions_by_id = {
        canonical_task_id(definition["id"]): definition
        for definition in task_definitions
    }
    main_story_ids = {
        canonical_task_id(definition["id"])
        for definition in task_definitions
        if "主线任务" in [entry["value"] for entry in section(definition, "层次")]
    }
    tasks = []
    duplicate_layer_keys = []

    for source_ordinal, definition in enumerate(task_definitions):
        task_id = canonical_task_id(definition["id"])
        layer_entries = section(definition, "层次")
        layers = [entry["value"] for entry in layer_entries]
        if "主线任务" not in layers:
            continue

        repeated = [key for key, count in Counter(entry["key"] for entry in layer_entries).items() if count > 1]
        if repeated:
            duplicate_layer_keys.append({
                "task_id": task_id,
                "keys": repeated,
                "entries": [{"key": entry["key"], "value": entry["value"]} for entry in layer_entries],
            })

        attributes = section(definition, "属性")
        arc = value(attributes, "类型")
        completion_steps = int(value(attributes, "完成", "0"))
        chapter = story_chapter(task_id, arc, layers)
        lane = story_lane(chapter, arc)
        objective = objective_by_id[task_id]
        related_scripts = [
            script for script in task_ir["server_scripts"] if mentions_task(script, task_id)
        ]
        host_names = {
            instruction["host_name"]
            for script in related_scripts
            for instruction in script["instructions"]
            if instruction["op"] == "host_call"
        }
        steps = steps_with_scripted_kills(objective, related_scripts)
        dialogue_candidates = task_dialogue_candidates(
            task_id, populations_by_map
        )
        inherited_map_names: set[str] = set()
        objective_steps_by_index = {
            step["index"]: step for step in objective["steps"]
        }
        for step in steps:
            declared = npc_candidates(step["npc_names"], populations_by_map)
            narrative = narrative_recipient_candidates(
                task_id, objective_steps_by_index[step["index"]],
                dialogue_candidates, populations_by_map,
            )
            narrative_exact = narrative_exact_npc_candidates(
                task_id, objective_steps_by_index[step["index"]],
                populations_by_map,
            )
            inferred, inherited_map_names = step_dialogue_candidates(
                objective_steps_by_index[step["index"]],
                dialogue_candidates,
                inherited_map_names,
            )
            # Executable task-linked dialogue is stronger evidence than prose:
            # 灵隐妖僧 displays “告诉方丈”, but 慧明方丈's original Main returns
            # while the variable is < 4; the post-combat 慧清 reward link is
            # what first sets 4 and completes the record.
            step["npc_candidates"] = declared or inferred or narrative or narrative_exact
        tasks.append({
            "id": task_id,
            "chapter": chapter,
            "lane": lane,
            "arc": arc,
            "completion_steps": completion_steps,
            "source_catalogue_ordinal": source_ordinal,
            "source_path": definition["source"]["path"],
            "steps": steps,
            "dialogue_candidates": dialogue_candidates,
            "prerequisite_tasks": prerequisite_tasks(
                task_id, related_scripts, task_definitions_by_id,
                objective_by_id, main_story_ids, populations_by_map
            ) + source_dialogue_nested_gates(task_id) + main_story_progression_prerequisites(
                task_id, related_scripts, main_story_ids, task_definitions_by_id,
            ),
            "controller_capabilities": capabilities(host_names, steps),
            "related_server_scripts": sorted(script["virtual_path"] for script in related_scripts),
        })

    tasks.sort(key=lambda task: (
        task["chapter"], ARC_ORDER[task["arc"]], task["source_catalogue_ordinal"], task["id"]
    ))
    arc_counts = Counter(task["arc"] for task in tasks)
    if len(tasks) != 70:
        raise ValueError(f"expected 70 main-story tasks, found {len(tasks)}")
    if dict(arc_counts) != EXPECTED_ARC_COUNTS:
        raise ValueError(f"main-story arc counts changed: {dict(arc_counts)}")
    lane_counts = Counter(task["lane"] for task in tasks)
    if lane_counts != {"shared": 40, "immortal": 15, "demon": 15}:
        raise ValueError(f"main-story lane counts changed: {dict(lane_counts)}")

    shared_ids = [task["id"] for task in tasks if task["lane"] == "shared"]
    immortal_ids = [task["id"] for task in tasks if task["lane"] == "immortal"]
    demon_ids = [task["id"] for task in tasks if task["lane"] == "demon"]
    payload = {
        "schema_version": 1,
        "contract": "review-only complete main-story E2E catalogue; never served as game data",
        "sources": {
            "task_ir": str(TASK_IR.relative_to(ROOT)),
            "task_ir_sha256": hashlib.sha256(TASK_IR.read_bytes()).hexdigest(),
            "task_objectives": str(OBJECTIVES.relative_to(ROOT)),
            "task_objectives_sha256": hashlib.sha256(OBJECTIVES.read_bytes()).hexdigest(),
        },
        "summary": {
            "task_count": len(tasks),
            "chapter_counts": dict(sorted(Counter(task["chapter"] for task in tasks).items())),
            "lane_counts": dict(sorted(lane_counts.items())),
            "arc_counts": dict(sorted(arc_counts.items(), key=lambda item: ARC_ORDER[item[0]])),
            "duplicate_layer_key_diagnostics": duplicate_layer_keys,
        },
        "execution_contract": {
            "minimum_characters": 2,
            "shared_first_chapter_tasks": 40,
            "immortal_second_chapter_tasks": 15,
            "demon_second_chapter_tasks": 15,
            "task_order_policy": "discover currently eligible source dialogue options; never force task variables",
        },
        "persona_runs": [
            {
                "id": "full-immortal-run",
                "persona": "immortal",
                "task_count": len(shared_ids) + len(immortal_ids),
                "task_ids": shared_ids + immortal_ids,
            },
            {
                "id": "full-demon-run",
                "persona": "demon",
                "task_count": len(shared_ids) + len(demon_ids),
                "task_ids": shared_ids + demon_ids,
            },
        ],
        "tasks": tasks,
    }
    OUTPUT.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {OUTPUT}: {len(tasks)} tasks")


if __name__ == "__main__":
    main()
