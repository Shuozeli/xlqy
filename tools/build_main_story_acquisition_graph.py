#!/usr/bin/env python3
"""Build traceable strategies for every declared main-story requirement.

This is E2E input, not production game data.  It deliberately preserves the
original source path and line so an automated action can be audited instead of
silently satisfying a task through debug state mutation.

Inputs: the public `data/` plus the original server's item list
(`../Usr/GameServer/Data/ItemList.txt`, beside the checkout and not part of the
public repository). Output: `data/tasks/main_story_acquisition_graph.json`.
"""

from __future__ import annotations

import hashlib
import json
from collections import defaultdict
from pathlib import Path, PureWindowsPath


ROOT = Path(__file__).resolve().parents[1]
CATALOGUE = ROOT / "data/tasks/main_story_e2e_catalogue.json"
DROPS = ROOT / "data/monsters/source_drops.json"
TASK_IR = ROOT / "data/tasks/scripts.fbs"
POPULATIONS = ROOT / "data/monsters/populations.json"
FIXED_NPCS = ROOT / "data/monsters/by_map.json"
CRAFTING = ROOT / "data/items/crafting.json"
GATHERING = ROOT / "data/gathering/catalogue.json"
PEELING = ROOT / "data/gathering/peeling.json"
SOURCE_ITEMS = ROOT.parent / "Usr/GameServer/Data/ItemList.txt"
OUTPUT = ROOT / "data/tasks/main_story_acquisition_graph.json"


def load(path: Path):
    with path.open(encoding="utf-8") as handle:
        return json.load(handle)


def argument_value(argument: dict):
    if argument.get("kind") in {"string", "integer"}:
        return argument.get("value")
    if argument.get("kind") == "variable":
        return argument.get("name")
    return None


def mentions_task(script: dict, task_id: str) -> bool:
    return any(
        any(argument.get("kind") == "variable" and argument.get("name") == task_id
            for argument in instruction.get("arguments", []))
        for instruction in script["instructions"]
    )


def associated(script: dict, task_id: str) -> bool:
    basename = PureWindowsPath(script["virtual_path"]).stem
    return mentions_task(script, task_id) or basename == task_id or basename.startswith(task_id)


def evidence(script: dict, instruction: dict) -> dict:
    return {
        "script": script["virtual_path"],
        "source_line": instruction["source_line"],
        "host_call": instruction["host_name"],
        "raw": instruction["raw"],
    }


def source_map_from_handoff(script: dict) -> str | None:
    """Recover the map owned by an item's selected client dialogue handoff."""
    maps = set()
    for instruction in script["instructions"]:
        if instruction.get("op") != "script_handoff":
            continue
        target = instruction.get("target", {}).get("name", "").replace("/", "\\")
        parts = [part for part in target.split("\\") if part]
        if len(parts) >= 3 and parts[0].lower() == "talk":
            maps.add(parts[1])
    return next(iter(maps)) if len(maps) == 1 else None


def normalize_script_path(path: str) -> str:
    return "\\".join(part.lower() for part in path.replace("/", "\\").split("\\") if part)


def dialogue_spawn_sources(
    task_ir: dict,
    populations: dict,
    task_id: str,
    monster: str,
) -> list[dict]:
    """Recover an original NPC dialogue that invokes a task monster spawner.

    太湖妖怪 is the source example: talking to a randomly populated 游客 runs
    the selected-server task script, which AddNpc-spawns all four objective
    enemies around the actor.  Keep the client guard, typed handoff, server
    spawn, and provider population together so the workflow controller can
    reproduce the real interaction instead of inventing a static population.
    """
    server_spawners: dict[str, dict] = {}
    for script in task_ir["server_scripts"]:
        if not associated(script, task_id):
            continue
        spawns = []
        relocations = []
        for instruction in script["instructions"]:
            if instruction.get("op") != "host_call":
                continue
            values = [argument_value(arg) for arg in instruction.get("arguments", [])]
            if instruction.get("host_name") in {
                "AddNpc", "AddPosNpc", "AddMapNpc", "AddMapNpcPos"
            } and values and values[0] == monster:
                spawns.append(evidence(script, instruction))
            if instruction.get("host_name") == "RandomNpcPos":
                relocations.append((values[0] if values else None, evidence(script, instruction)))
        if spawns:
            server_spawners[normalize_script_path(script["virtual_path"])] = {
                "script": script,
                "spawns": spawns,
                "relocations": relocations,
            }

    sources = []
    for script in task_ir["client_scripts"]:
        path_parts = [part for part in script["virtual_path"].split("\\") if part]
        if len(path_parts) < 3 or path_parts[0].lower() != "talk":
            continue
        provider_map = path_parts[1]
        provider_name = PureWindowsPath(path_parts[-1]).stem
        guards = [
            {
                "script": script["virtual_path"],
                "source_line": instruction["source_line"],
                "operation": instruction["op"],
                "raw": instruction["raw"],
            }
            for instruction in script["instructions"]
            if instruction.get("op") == "if"
            and any(
                argument.get("kind") == "variable"
                and argument.get("name") == task_id
                for argument in (instruction.get("left", {}), instruction.get("right", {}))
            )
        ]
        if not guards:
            continue
        for instruction in script["instructions"]:
            if instruction.get("op") != "script_handoff":
                continue
            target = normalize_script_path(instruction.get("target", {}).get("name", ""))
            spawner = server_spawners.get(target)
            if not spawner:
                continue
            relocations = [
                relocation_evidence
                for relocation_name, relocation_evidence in spawner["relocations"]
                if relocation_name == provider_name
            ]
            provider_populations = [
                {
                    "map": row["map_name"],
                    "npc_name": row["name"],
                    "template_id": row["template_id"],
                    "population_count": row["count"],
                    "source_file": row["source_file"],
                    "source_row": row["source_row"],
                }
                for row in populations["rows"]
                if row.get("map_name") == provider_map
                and row.get("name") == provider_name
                and row.get("entity_kind") == "FriendlyNpc"
            ]
            if not guards or not provider_populations:
                continue
            sources.append({
                "npc_name": provider_name,
                "map": provider_map,
                "dialogue_script": script["virtual_path"],
                "task_guards": guards,
                "handoff": evidence(script, instruction),
                "server_script": spawner["script"]["virtual_path"],
                "spawns": spawner["spawns"],
                "provider_relocations": relocations,
                "provider_populations": provider_populations,
            })
    return sorted(sources, key=lambda source: (source["map"], source["npc_name"]))


def source_item_teleport_effect(script: dict) -> dict | None:
    """Recover one exact selected-server item teleport contract.

    A task-granted item can be an executable transition rather than a hand-in
    object.  Preserve the original LoadMap + Stand pair so the controller can
    submit typed UseItem and verify the authoritative destination instead of
    replacing that action with ordinary route navigation.
    """
    load_maps = [
        instruction for instruction in script["instructions"]
        if instruction.get("op") == "host_call"
        and instruction.get("host_name") == "LoadMap"
    ]
    stands = [
        instruction for instruction in script["instructions"]
        if instruction.get("op") == "host_call"
        and instruction.get("host_name") == "Stand"
    ]
    if len(load_maps) != 1 or len(stands) != 1:
        return None
    map_values = [argument_value(arg) for arg in load_maps[0].get("arguments", [])]
    stand_values = [argument_value(arg) for arg in stands[0].get("arguments", [])]
    if (
        len(map_values) != 1
        or not isinstance(map_values[0], str)
        or len(stand_values) < 2
        or not all(isinstance(value, int) for value in stand_values[:2])
    ):
        return None
    return {
        "item_script": script["virtual_path"],
        "map": PureWindowsPath(map_values[0]).stem,
        "x": stand_values[0],
        "y": stand_values[1],
        "direction": stand_values[2] if len(stand_values) > 2 else None,
        "evidence": [evidence(script, load_maps[0]), evidence(script, stands[0])],
    }


def source_pet_names(path: Path) -> set[str]:
    """Read section names whose selected-server item 类型 is pet (8)."""
    pets = set()
    section = None
    with path.open(encoding="utf-8-sig") as handle:
        for raw in handle:
            line = raw.strip()
            if line.startswith("[") and line.endswith("]"):
                section = line[1:-1]
            elif section and line == "类型=8":
                pets.add(section)
    return pets


def implicit_scripted_combat_gates(task_ir: dict, task: dict) -> list[dict]:
    """Recover source combat gates omitted from the declarative task file.

    Several original main-story task definitions describe combat only in
    `任务要求`; their `要求`/kill target rows are empty.  The executable source
    remains exact: a server reward script reads a kill counter, spawns that
    actor, then advances the task variable.  Preserve that chain as review
    input so the E2E controller never mistakes the spawned fight for a turn-in.
    """
    gates = []
    spawn_hosts = {"AddNpc", "AddPosNpc", "AddMapNpc", "AddMapNpcPos"}
    for script in task_ir["server_scripts"]:
        if not associated(script, task["id"]):
            continue
        instructions = script["instructions"]
        kill_targets = {
            argument_value(instruction.get("arguments", [None])[0])
            for instruction in instructions
            if instruction.get("op") == "host_call"
            and instruction.get("host_name") == "GetKillNum"
            and instruction.get("arguments")
        }
        for index, instruction in enumerate(instructions):
            if (instruction.get("op") != "host_call"
                    or instruction.get("host_name") not in spawn_hosts):
                continue
            values = [argument_value(arg) for arg in instruction.get("arguments", [])]
            if not values or not isinstance(values[0], str) or values[0] not in kill_targets:
                continue
            source_variable = None
            variable_evidence = None
            for following in instructions[index + 1:]:
                if following.get("op") == "return":
                    break
                if (following.get("op") != "host_call"
                        or following.get("host_name") != "SetTaskVar"):
                    continue
                following_values = [
                    argument_value(arg) for arg in following.get("arguments", [])
                ]
                if (len(following_values) >= 2
                        and following_values[0] == task["id"]
                        and isinstance(following_values[1], int)):
                    source_variable = following_values[1]
                    variable_evidence = evidence(script, following)
                    break
            if source_variable is None:
                continue
            spawn = {
                "monster": values[0],
                "evidence": evidence(script, instruction),
            }
            if instruction.get("host_name") == "AddPosNpc" and len(values) >= 3:
                spawn.update({"x": values[1], "y": values[2]})
            gates.append({
                "kind": "scripted-combat",
                "target": values[0],
                "source_variable": source_variable,
                "spawn": spawn,
                "task_variable_evidence": variable_evidence,
            })
    unique = {}
    for gate in gates:
        unique[(gate["target"], gate["source_variable"])] = gate
    return [unique[key] for key in sorted(unique)]


def source_script(task_ir: dict, virtual_path: str) -> dict:
    normalized = normalize_script_path(virtual_path)
    matches = [
        script for script in task_ir["server_scripts"]
        if normalize_script_path(script["virtual_path"]) == normalized
    ]
    if len(matches) != 1:
        raise ValueError(f"expected one source script for {virtual_path}: {len(matches)}")
    return matches[0]


def source_call(script: dict, host_name: str, first_value=None, second_value=None) -> dict:
    matches = []
    for instruction in script["instructions"]:
        if instruction.get("op") != "host_call" or instruction.get("host_name") != host_name:
            continue
        values = [argument_value(arg) for arg in instruction.get("arguments", [])]
        if first_value is not None and (not values or values[0] != first_value):
            continue
        if second_value is not None and (len(values) < 2 or values[1] != second_value):
            continue
        matches.append(instruction)
    if len(matches) != 1:
        raise ValueError(
            f"expected one {host_name}({first_value!r}, {second_value!r}) "
            f"in {script['virtual_path']}: {len(matches)}"
        )
    return evidence(script, matches[0])


def scripted_spawn_providers(task: dict, spawn_evidence: list[dict], step: dict) -> list[dict]:
    """Join a server AddNpc source to the original dialogue that executes it."""
    spawn_scripts = {
        normalize_script_path(entry["script"])
        for entry in spawn_evidence
    }
    declared_names = set(step.get("npc_names", [])) | {
        provider["npc_name"] for provider in step.get("npc_candidates", [])
    }
    providers = {}
    for provider in task.get("dialogue_candidates", []):
        for link in provider.get("task_script_links", []):
            if normalize_script_path(link["target_script"]) not in spawn_scripts:
                continue
            key = (
                provider["map"],
                provider.get("spawn_id") or provider["npc_name"],
                link["node_id"],
            )
            providers[key] = {
                key_name: provider.get(key_name)
                for key_name in (
                    "npc_name", "map", "x", "y", "spawn_id", "dialogue_source"
                )
            } | {
                "declared_for_step": provider["npc_name"] in declared_names,
                "trigger": link,
            }
    return [providers[key] for key in sorted(providers)]


def qinghuo_role_branches(
    catalogue: dict,
    task_ir: dict,
    drops_by_task_item: dict[tuple[str, str], list[dict]],
    populations: dict,
    gathering: dict,
) -> dict:
    """Build the undeclared, executable two-actor 青炔火玉 workflow.

    The source task definition contains presentation only; all actual item and
    kill gates live in 太公佑/文清 reward scripts.  Keep this separate from the
    declarative objective graph so the E2E can drive both real team members
    without inventing a one-character objective or seeding task progress.
    """
    task = next(entry for entry in catalogue["tasks"] if entry["id"] == "青炔火玉")
    providers = {
        provider["npc_name"]: {
            key: provider[key]
            for key in ("npc_name", "map", "x", "y", "spawn_id", "dialogue_source")
        }
        for provider in task.get("dialogue_candidates", [])
        if provider["npc_name"] in {"太公佑", "文清"}
    }
    if set(providers) != {"太公佑", "文清"}:
        raise ValueError("青炔火玉 source providers drifted")

    gather_category = next(
        category for category in gathering["categories"] if category["id"] == "gather"
    )
    herb_table = next(
        table for table in gather_category["tables"] if table["name"] == "初级药草"
    )
    kudzu = next(entry for entry in herb_table["entries"] if entry["name"] == "葛根")
    herb_populations = sorted([
        {
            "map": row["map_name"],
            "resource": row["name"],
            "template_id": row["template_id"],
            "population_count": row["count"],
            "source_file": row["source_file"],
            "source_row": row["source_row"],
        }
        for row in populations["rows"]
        if row.get("entity_kind") == "TaskObject" and row["name"] == "初级药草"
    ], key=lambda row: (row["map"], row["source_row"]))
    if not herb_populations:
        raise ValueError("初级药草 production populations are absent")

    taigong_reward = source_script(task_ir, r"\Task\主线任务\太公佑奖励.txt")
    wenqing_reward = source_script(task_ir, r"\Task\主线任务\文清奖励.txt")
    qingyu_item = source_script(task_ir, r"\Task\物品\青炔玉.txt")
    yellow_cork = drops_by_task_item.get(("青炔火玉", "黄柏"), [])
    if not yellow_cork:
        raise ValueError("青炔火玉/黄柏 source drop rows are absent")

    return {
        "task_id": "青炔火玉",
        "team_contract": {
            "member_count": 2,
            "opposite_sex": True,
            "completion_source": source_call(taigong_reward, "SetTeamLog", "青炔火玉"),
        },
        "actors": {
            "male": {
                "start_provider": providers["太公佑"],
                "start_evidence": source_call(taigong_reward, "AddTeamLog", "青炔火玉"),
                "source_variables": {
                    "0": {"kind": "visit-provider", "provider": providers["太公佑"]},
                    "1": {
                        "kind": "collect-items-and-visit-provider",
                        "requirements": [{
                            "item_name": "葛根",
                            "required": 5,
                            "acquisition": {
                                "kind": "source-gather",
                                "skill_id": gather_category["skill_id"],
                                "ready_seconds": gather_category["ready_seconds"],
                                "resource": "初级药草",
                                "reward_value": kudzu["value"],
                                "source_line": kudzu["source_line"],
                                "populations": herb_populations,
                                "source": str(GATHERING.relative_to(ROOT)),
                            },
                        }, {
                            "item_name": "黄柏",
                            "required": 5,
                            "acquisition": {
                                "kind": "task-drop",
                                "targets": sorted(
                                    yellow_cork,
                                    key=lambda row: (row["monster"], row["source_line"]),
                                ),
                                "source": str(DROPS.relative_to(ROOT)),
                            },
                        }],
                        "provider": providers["太公佑"],
                        "consume_evidence": [
                            source_call(taigong_reward, "TakeItem", "葛根"),
                            source_call(taigong_reward, "TakeItem", "黄柏"),
                        ],
                    },
                    "2": {"kind": "await-opposite-role-finalization"},
                },
            },
            "female": {
                "start_provider": providers["文清"],
                "start_evidence": source_call(wenqing_reward, "AddTeamLog", "青炔火玉"),
                "source_variables": {
                    "0": {"kind": "visit-provider", "provider": providers["文清"]},
                    "1": {
                        "kind": "use-item-kill-and-visit-provider",
                        "item_name": "青炔玉",
                        "target": "火精",
                        "required": 1,
                        "grant_evidence": source_call(wenqing_reward, "GiveItem", "青炔玉"),
                        "spawn": {
                            "map": "杭州城",
                            "x": 27277,
                            "y": 2144,
                            "item_script": qingyu_item["virtual_path"],
                            "evidence": source_call(qingyu_item, "AddPosNpc", "火精"),
                        },
                        "provider": providers["文清"],
                    },
                    "2": {
                        "kind": "finalize-team-at-provider",
                        "provider": providers["太公佑"],
                        "requires_both_source_variable": 2,
                    },
                },
            },
        },
    }


def moon_fragrance_role_branches(
    catalogue: dict,
    task_ir: dict,
    drops_by_task_item: dict[tuple[str, str], list[dict]],
    fixed_npcs: dict,
) -> dict:
    """Build the original two-actor 月色五香 ingredient workflow."""
    task = next(entry for entry in catalogue["tasks"] if entry["id"] == "月色五香")
    dialogue_providers = {
        provider["npc_name"]: {
            key: provider[key]
            for key in ("npc_name", "map", "x", "y", "spawn_id", "dialogue_source")
        }
        for provider in task.get("dialogue_candidates", [])
        if provider["npc_name"] in {"渔翁", "杜十娘"}
    }
    if set(dialogue_providers) != {"渔翁", "杜十娘"}:
        raise ValueError("月色五香 source providers drifted")
    yin_yang_rows = [
        {
            "npc_name": row["name"],
            "map": map_name,
            "x": row["x"],
            "y": row["y"],
            "spawn_id": row.get("spawn_id"),
            "dialogue_source": f"data/dialogues/maps/{map_name}/阴阳书生.json",
        }
        for map_name, rows in fixed_npcs.items()
        for row in rows
        if row.get("name") == "阴阳书生"
        and row.get("entity_kind") == "FriendlyNpc"
    ]
    if len(yin_yang_rows) != 1:
        raise ValueError(f"月色五香 expected one 阴阳书生 provider: {len(yin_yang_rows)}")
    yin_yang = yin_yang_rows[0]

    male_reward = source_script(task_ir, r"\Task\主线任务\杜十娘奖励.txt")
    female_reward = source_script(task_ir, r"\Task\主线任务\杜十娘奖励1.txt")
    team_reward = source_script(task_ir, r"\Task\主线任务\杜十娘奖励2.txt")
    purchase_reward = source_script(task_ir, r"\Task\主线任务\阴阳书生奖励.txt")
    completion_reward = source_script(task_ir, r"\Task\主线任务\月色五香奖励.txt")

    def drop_requirement(item_name: str) -> dict:
        targets = drops_by_task_item.get(("月色五香", item_name), [])
        if not targets:
            raise ValueError(f"月色五香/{item_name} source drop rows are absent")
        return {
            "item_name": item_name,
            "required": 1,
            "acquisition": {
                "kind": "task-drop",
                "targets": sorted(
                    targets,
                    key=lambda row: (row["monster"], row["source_line"]),
                ),
                "source": str(DROPS.relative_to(ROOT)),
            },
        }

    def actor_stages(first_stage: dict) -> dict:
        return {
            "1": {**first_stage, "actor_must_be_primary": True},
            "2": {
                "kind": "visit-provider-after-team-variable",
                "actor_must_be_primary": True,
                "provider": dialogue_providers["杜十娘"],
                "requires_both_source_variable": 2,
                "reward_evidence": source_call(team_reward, "GiveItem", "五香粉"),
            },
            "3": {
                "kind": "visit-provider",
                "actor_must_be_primary": True,
                "provider": dialogue_providers["渔翁"],
                "completion_evidence": source_call(
                    completion_reward,
                    "SetTaskLog",
                    "月色五香",
                    3,
                ),
            },
        }

    return {
        "task_id": "月色五香",
        "team_contract": {"member_count": 2, "opposite_sex": True},
        "actors": {
            "male": {
                "source_variables": actor_stages({
                    "kind": "collect-items-and-visit-provider",
                    "requirements": [
                        drop_requirement("闭香草"),
                        drop_requirement("月色丁香"),
                    ],
                    "provider": dialogue_providers["杜十娘"],
                    "consume_evidence": [
                        source_call(male_reward, "TakeItem", "闭香草"),
                        source_call(male_reward, "TakeItem", "月色丁香"),
                    ],
                }),
            },
            "female": {
                "source_variables": actor_stages({
                    "kind": "acquire-script-items-and-visit-provider",
                    "requirements": [
                        {"item_name": "紫罗兰蕊", "required": 1},
                        {"item_name": "幻梦晨露", "required": 1},
                    ],
                    "acquisition_provider": yin_yang,
                    "acquisition_offer": {
                        "task_id": "月色五香",
                        "accept_choice_index": 0,
                        "accept_choice_text": "当然要了!给你钱!",
                        "reject_choice_index": 1,
                        "choice_node_id": "Main_10",
                        "grant_node_id": "Main_14",
                        "evidence": {
                            "dialogue_source": yin_yang["dialogue_source"],
                            "grant_command": 'RunTask("\\Task\\主线任务\\阴阳书生奖励.txt")',
                            "grant_response_text": "好，东西给你，请收好!!!",
                        },
                    },
                    "cost": {"gold": 100},
                    "grant_evidence": [
                        source_call(purchase_reward, "GiveItem", "紫罗兰蕊"),
                        source_call(purchase_reward, "GiveItem", "幻梦晨露"),
                    ],
                    "provider": dialogue_providers["杜十娘"],
                    "consume_evidence": [
                        source_call(female_reward, "TakeItem", "紫罗兰蕊"),
                        source_call(female_reward, "TakeItem", "幻梦晨露"),
                    ],
                }),
            },
        },
    }


def main() -> None:
    catalogue = load(CATALOGUE)
    drops = load(DROPS)
    import sys as _sys
    _sys.path.insert(0, str(ROOT / "tools"))
    import script_ir  # noqa: E402
    task_ir = script_ir.load_scripts(TASK_IR)
    populations = load(POPULATIONS)
    fixed_npcs = load(FIXED_NPCS)
    crafting = load(CRAFTING)
    gathering = load(GATHERING)
    peeling = load(PEELING)
    pets = source_pet_names(SOURCE_ITEMS)
    execution_tasks = {task["id"]: {**task, "scope": "main-story"}
                       for task in catalogue["tasks"]}
    for task in catalogue["tasks"]:
        for prerequisite in task.get("prerequisite_tasks", []):
            execution_tasks.setdefault(
                prerequisite["id"],
                {**prerequisite, "scope": "prerequisite", "required_by": [task["id"]]},
            )
            if task["id"] not in execution_tasks[prerequisite["id"]].setdefault("required_by", []):
                execution_tasks[prerequisite["id"]]["required_by"].append(task["id"])
    execution_ids = set(execution_tasks)

    # Ordinary prerequisite tasks can intentionally supply another required
    # prerequisite.  洗心先贤 is the first source example: 东施借镜 awards the
    # three 止血散 consumed by 救死扶伤, while 消灭害虫 awards enough 清酒.  Keep
    # that dependency in the execution graph instead of seeding either item in
    # the test-world fixture or misclassifying it as an unresolved drop.
    prerequisite_reward_grants: dict[str, list[dict]] = defaultdict(list)
    for provider in execution_tasks.values():
        if provider["scope"] != "prerequisite":
            continue
        for script in task_ir["server_scripts"]:
            if not associated(script, provider["id"]):
                continue
            for instruction in script["instructions"]:
                if instruction.get("op") != "host_call" or instruction.get("host_name") != "GiveItem":
                    continue
                values = [argument_value(arg) for arg in instruction.get("arguments", [])]
                if not values or not isinstance(values[0], str):
                    continue
                quantity = values[1] if len(values) > 1 and isinstance(values[1], int) else 1
                prerequisite_reward_grants[values[0]].append({
                    "task_id": provider["id"],
                    "quantity": quantity,
                    "evidence": evidence(script, instruction),
                })

    pet_populations: dict[str, list[dict]] = defaultdict(list)
    combat_populations: dict[str, list[dict]] = defaultdict(list)
    for row in populations["rows"]:
        if row.get("entity_kind") == "Enemy":
            combat_populations[row["name"]].append({
                "map": row["map_name"],
                "monster": row["name"],
                "template_id": row["template_id"],
                "population_count": row["count"],
                "source_file": row["source_file"],
                "source_row": row["source_row"],
            })
        if row["name"] in pets and row.get("entity_kind") == "Enemy":
            pet_populations[row["name"]].append({
                "map": row["map_name"],
                "monster": row["name"],
                "template_id": row["template_id"],
                "population_count": row["count"],
                "source_file": row["source_file"],
                "source_row": row["source_row"],
            })

    drop_rows: dict[tuple[str, str], list[dict]] = defaultdict(list)
    for section in drops["task_sections"]:
        for row in section.get("rows", []):
            if row.get("task_name") in execution_ids:
                target = {
                    "monster": section["name"],
                    "denominator": row["denominator"],
                    "source_line": row["source_line"],
                    "populations": sorted(
                        combat_populations.get(section["name"], []),
                        key=lambda population: (population["map"], population["source_row"]),
                    ),
                }
                population_maps = sorted({
                    population["map"] for population in target["populations"]
                })
                if len(population_maps) == 1:
                    target["map"] = population_maps[0]
                drop_rows[(row["task_name"], row["item_name"])].append(target)

    ordinary_drop_rows: dict[str, list[dict]] = defaultdict(list)
    for section in drops["drop_sections"]:
        for row in section.get("rows", []):
            ordinary_drop_rows[row["item_name"]].append({
                "monster": section["name"],
                "denominator": row["denominator"],
                "source_line": row["source_line"],
                "populations": sorted(
                    combat_populations.get(section["name"], []),
                    key=lambda population: (population["map"], population["source_row"]),
                ),
            })

    crafting_by_output: dict[str, list[dict]] = defaultdict(list)
    for recipe in crafting["recipes"]:
        if recipe.get("available") is True and recipe.get("output", {}).get("available") is True:
            crafting_by_output[recipe["output"]["item_name"]].append(recipe)

    source_gathering_by_item: dict[str, dict] = {}
    gathering_sources: dict[str, list[dict]] = defaultdict(list)
    for category in gathering["categories"]:
        for table in category["tables"]:
            resource_populations = sorted([
                {
                    "map": row["map_name"],
                    "resource": row["name"],
                    "template_id": row["template_id"],
                    "population_count": row["count"],
                    "source_file": row["source_file"],
                    "source_row": row["source_row"],
                }
                for row in populations["rows"]
                if row.get("entity_kind") == "TaskObject" and row["name"] == table["name"]
            ], key=lambda row: (row["map"], row["source_row"]))
            if not resource_populations:
                continue
            for entry in table["entries"]:
                if entry["is_level"]:
                    continue
                gathering_sources[entry["name"]].append({
                    "interaction": category["interaction"].lower(),
                    "skill_id": category["skill_id"],
                    "ready_seconds": category["ready_seconds"],
                    "resource": table["name"],
                    "required_level": table["required_level"],
                    "reward_value": entry["value"],
                    "source_line": entry["source_line"],
                    "populations": resource_populations,
                })
    for item_name, sources in gathering_sources.items():
        source_gathering_by_item[item_name] = {
            "kind": "source-gather",
            "sources": sorted(
                sources,
                key=lambda source: (source["required_level"], source["resource"]),
            ),
            "source": str(GATHERING.relative_to(ROOT)),
        }

    source_peeling_by_item: dict[str, dict] = {}
    peeling_targets: dict[str, list[dict]] = defaultdict(list)
    peel_category = peeling["category"]
    for table in peel_category["tables"]:
        target_populations = sorted(
            combat_populations.get(table["name"], []),
            key=lambda row: (row["map"], row["source_row"]),
        )
        if not target_populations:
            continue
        for entry in table["entries"]:
            if entry["is_level"]:
                continue
            peeling_targets[entry["name"]].append({
                "monster": table["name"],
                "required_level": table["required_level"],
                "reward_value": entry["value"],
                "source_line": entry["source_line"],
                "populations": target_populations,
            })
    for item_name, targets in peeling_targets.items():
        source_peeling_by_item[item_name] = {
            "kind": "source-peel",
            "interaction": peel_category["interaction"].lower(),
            "skill_id": peel_category["skill_id"],
            "ready_seconds": peel_category["ready_seconds"],
            "targets": sorted(targets, key=lambda target: (target["required_level"], target["monster"])),
            "source": str(PEELING.relative_to(ROOT)),
        }

    item_scripts: dict[str, list[dict]] = defaultdict(list)
    for script in task_ir["server_scripts"]:
        path = PureWindowsPath(script["virtual_path"])
        if "物品" in path.parts:
            item_scripts[path.stem].append(script)

    requirements = []
    executable_graph: dict[str, dict[str, list[dict]]] = defaultdict(dict)
    implicit_combat = {}
    unresolved = []
    strategy_counts: dict[str, int] = defaultdict(int)

    for task in execution_tasks.values():
        gates = implicit_scripted_combat_gates(task_ir, task)
        if gates:
            implicit_combat[task["id"]] = gates
        scripted_spawns: dict[str, list[dict]] = defaultdict(list)
        for script in task_ir["server_scripts"]:
            if not associated(script, task["id"]):
                continue
            for instruction in script["instructions"]:
                if (
                    instruction.get("op") != "host_call"
                    or instruction.get("host_name") not in {
                        "AddNpc", "AddPosNpc", "AddMapNpc", "AddMapNpcPos"
                    }
                    or instruction.get("source_vm_reachable") is False
                ):
                    continue
                values = [argument_value(arg) for arg in instruction.get("arguments", [])]
                if values and isinstance(values[0], str):
                    scripted_spawns[values[0]].append(evidence(script, instruction))
        for step in task["steps"]:
            for requirement in step["requirements"]:
                name = requirement["name"]
                strategies = []
                if name in source_gathering_by_item:
                    strategies.append(source_gathering_by_item[name])
                if name in source_peeling_by_item:
                    strategies.append(source_peeling_by_item[name])
                rows = list(drop_rows.get((task["id"], name), []))
                # Some task actors use the ordinary DropItem table after an
                # exact task script creates the monster.  魔种慧清 is the
                # source example: 玲珑宝盒之怪 spawns it and DropItem grants
                # 玲珑盾 with denominator one.  No static population exists,
                # so join the spawn and ordinary drop instead of mistaking an
                # unreachable fallback GiveItem for the acquisition source.
                for ordinary in ordinary_drop_rows.get(name, []):
                    spawn_evidence = scripted_spawns.get(ordinary["monster"], [])
                    if not spawn_evidence:
                        continue
                    providers = scripted_spawn_providers(task, spawn_evidence, step)
                    rows.append({
                        **ordinary,
                        "scripted_spawn_evidence": spawn_evidence,
                        **({"scripted_spawn_providers": providers} if providers else {}),
                    })
                if rows:
                    strategies.append({
                        "kind": "task-drop",
                        "targets": sorted(rows, key=lambda row: (row["monster"], row["source_line"])),
                        "source": "data/monsters/source_drops.json",
                    })
                if pet_populations.get(name):
                    strategies.append({
                        "kind": "capture-pet",
                        "skill_id": "生活/捕捉",
                        "health_gate": "at-or-below-half",
                        "targets": sorted(
                            pet_populations[name],
                            key=lambda row: (row["map"], row["source_row"]),
                        ),
                        "sources": [
                            str(SOURCE_ITEMS.relative_to(ROOT.parent)),
                            str(POPULATIONS.relative_to(ROOT)),
                        ],
                    })
                recipes = crafting_by_output.get(name, [])
                if len(recipes) == 1:
                    recipe = recipes[0]
                    ingredients = []
                    for ingredient in recipe["ingredients"]:
                        ingredient_rows = drop_rows.get(
                            (task["id"], ingredient["item_name"]),
                            [],
                        )
                        if not ingredient_rows:
                            ingredients = []
                            break
                        ingredients.append({
                            "item_name": ingredient["item_name"],
                            "required": ingredient["quantity"],
                            "acquisition": {
                                "kind": "task-drop",
                                "targets": sorted(
                                    ingredient_rows,
                                    key=lambda row: (row["monster"], row["source_line"]),
                                ),
                                "source": "data/monsters/source_drops.json",
                            },
                        })
                    if ingredients:
                        strategies.append({
                            "kind": "craft-item",
                            "operation": recipe["operation"],
                            "action": recipe["action"],
                            "source_section": recipe["source_section"],
                            "source_line": recipe["source_line"],
                            "output": {
                                "item_name": recipe["output"]["item_name"],
                                "quantity": recipe["output"]["quantity"],
                            },
                            "ingredients": ingredients,
                            "source": str(CRAFTING.relative_to(ROOT)),
                        })

                calls: dict[str, list[dict]] = defaultdict(list)
                task_item_grants: list[dict] = []
                for script in task_ir["server_scripts"]:
                    if not associated(script, task["id"]):
                        continue
                    for instruction in script["instructions"]:
                        if (
                            instruction.get("op") != "host_call"
                            or instruction.get("source_vm_reachable") is False
                        ):
                            continue
                        values = [argument_value(arg) for arg in instruction.get("arguments", [])]
                        if instruction["host_name"] == "GiveItem":
                            task_item_grants.append({
                                "item_name": values[0] if values and isinstance(values[0], str) else None,
                                "evidence": evidence(script, instruction),
                            })
                        if name in values:
                            calls[instruction["host_name"]].append(evidence(script, instruction))

                if calls.get("GiveItem"):
                    strategy = {"kind": "script-grant", "triggers": calls["GiveItem"]}
                    use_effects = [
                        effect
                        for item_script in item_scripts.get(name, [])
                        if (effect := source_item_teleport_effect(item_script)) is not None
                    ]
                    if len(use_effects) == 1:
                        strategy["use_effect"] = use_effects[0]
                    strategies.append(strategy)
                kill_evidence = calls.get("SetKillNum", []) + calls.get("AddNpc", []) + calls.get("AddPosNpc", [])
                if kill_evidence:
                    spawn_items = []
                    for grant_row in task_item_grants:
                        granted_item = grant_row["item_name"]
                        grant = grant_row["evidence"]
                        if not granted_item:
                            continue
                        for item_script in item_scripts.get(granted_item, []):
                            spawns = []
                            source_map = source_map_from_handoff(item_script)
                            for instruction in item_script["instructions"]:
                                if instruction.get("op") != "host_call" or instruction.get("host_name") not in {
                                    "AddNpc", "AddPosNpc", "AddMapNpc", "AddMapNpcPos"
                                }:
                                    continue
                                values = [argument_value(arg) for arg in instruction.get("arguments", [])]
                                if not values or values[0] != name:
                                    continue
                                spawn = {
                                    "monster": name,
                                    "evidence": evidence(item_script, instruction),
                                }
                                if instruction.get("host_name") == "AddPosNpc" and len(values) >= 3:
                                    spawn.update({"x": values[1], "y": values[2]})
                                if source_map:
                                    spawn["map"] = source_map
                                spawns.append(spawn)
                            if spawns:
                                spawn_items.append({
                                    "item_name": granted_item,
                                    "grant": grant,
                                    "item_script": item_script["virtual_path"],
                                    "spawns": spawns,
                                })
                    strategy = {"kind": "scripted-combat", "triggers": kill_evidence}
                    if spawn_items:
                        strategy["spawn_items"] = spawn_items
                    spawn_dialogues = dialogue_spawn_sources(
                        task_ir,
                        populations,
                        task["id"],
                        name,
                    )
                    if spawn_dialogues:
                        strategy["spawn_dialogues"] = spawn_dialogues
                    strategies.append(strategy)
                positive_vars = [entry for entry in calls.get("SetTaskVar", [])
                                 if not entry["raw"].rstrip().endswith(",0)")]
                if positive_vars:
                    strategies.append({"kind": "world-interaction", "triggers": positive_vars})

                reward_providers = [
                    provider for provider in prerequisite_reward_grants.get(name, [])
                    if provider["task_id"] != task["id"]
                    and provider["quantity"] >= requirement["required"]
                    and set(execution_tasks[provider["task_id"]].get("required_by", []))
                    & set(task.get("required_by", []))
                ]
                if task["scope"] == "prerequisite" and reward_providers:
                    strategies.append({
                        "kind": "prerequisite-task-reward",
                        "providers": sorted(
                            reward_providers,
                            key=lambda provider: (provider["task_id"], provider["evidence"]["source_line"]),
                        ),
                    })

                for strategy in strategies:
                    strategy_counts[strategy["kind"]] += 1
                record = {
                    "task_id": task["id"],
                    "scope": task["scope"],
                    "step_index": step["index"],
                    "target": name,
                    "required": requirement["required"],
                    "strategies": strategies,
                }
                requirements.append(record)
                # The runtime objective kind selects the matching strategy.  Repeated
                # presentation steps intentionally share the same target strategies.
                executable_graph[task["id"]][name] = strategies
                if not strategies:
                    unresolved.append({key: record[key] for key in ("task_id", "step_index", "target", "required")})

    payload = {
        "schema_version": 1,
        "contract": "review-only main-story E2E acquisition evidence; never served as game data",
        "sources": {
            "main_story_catalogue": str(CATALOGUE.relative_to(ROOT)),
            "main_story_catalogue_sha256": hashlib.sha256(CATALOGUE.read_bytes()).hexdigest(),
            "source_drops": str(DROPS.relative_to(ROOT)),
            "source_drops_sha256": hashlib.sha256(DROPS.read_bytes()).hexdigest(),
            "task_ir": str(TASK_IR.relative_to(ROOT)),
            "task_ir_sha256": hashlib.sha256(TASK_IR.read_bytes()).hexdigest(),
            "populations": str(POPULATIONS.relative_to(ROOT)),
            "populations_sha256": hashlib.sha256(POPULATIONS.read_bytes()).hexdigest(),
            "fixed_npcs": str(FIXED_NPCS.relative_to(ROOT)),
            "fixed_npcs_sha256": hashlib.sha256(FIXED_NPCS.read_bytes()).hexdigest(),
            "crafting": str(CRAFTING.relative_to(ROOT)),
            "crafting_sha256": hashlib.sha256(CRAFTING.read_bytes()).hexdigest(),
            "gathering": str(GATHERING.relative_to(ROOT)),
            "gathering_sha256": hashlib.sha256(GATHERING.read_bytes()).hexdigest(),
            "peeling": str(PEELING.relative_to(ROOT)),
            "peeling_sha256": hashlib.sha256(PEELING.read_bytes()).hexdigest(),
            "source_items": str(SOURCE_ITEMS.relative_to(ROOT.parent)),
            "source_items_sha256": hashlib.sha256(SOURCE_ITEMS.read_bytes()).hexdigest(),
        },
        "summary": {
            "requirement_count": len(requirements),
            "main_story_requirement_count": sum(
                requirement["scope"] == "main-story" for requirement in requirements
            ),
            "prerequisite_requirement_count": sum(
                requirement["scope"] == "prerequisite" for requirement in requirements
            ),
            "prerequisite_task_count": sum(
                task["scope"] == "prerequisite" for task in execution_tasks.values()
            ),
            "resolved_requirement_count": len(requirements) - len(unresolved),
            "unresolved_requirement_count": len(unresolved),
            "strategy_counts": dict(sorted(strategy_counts.items())),
        },
        "graph": dict(executable_graph),
        "implicit_combat": implicit_combat,
        "role_branches": {
            "青炔火玉": qinghuo_role_branches(
                catalogue,
                task_ir,
                drop_rows,
                populations,
                gathering,
            ),
            "月色五香": moon_fragrance_role_branches(
                catalogue,
                task_ir,
                drop_rows,
                fixed_npcs,
            ),
        },
        "requirements": requirements,
        "unresolved": unresolved,
    }
    OUTPUT.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"wrote {OUTPUT}: {len(requirements)} requirements, {len(unresolved)} unresolved")


if __name__ == "__main__":
    main()
