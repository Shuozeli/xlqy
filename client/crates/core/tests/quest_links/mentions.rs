//! The quests and dialogues of `data/`, as the audit reads them.

use std::path::{Path, PathBuf};

use serde_json::Value;
use xlqy_core::wayfinding::links::cell_of;
use xlqy_core::wayfinding::{places, LinkKind, QuestText};

pub fn data() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

pub fn read_json(name: &str) -> Value {
    let path = data().join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{name}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{name}: {error}"))
}

pub struct Step {
    pub quest: String,
    pub index: i64,
    pub npc_names: Vec<String>,
    pub npc: String,
    pub requirement: String,
    pub description: String,
    pub items: Vec<String>,
}

impl Step {
    pub fn text(&self) -> QuestText<'_> {
        QuestText {
            quest: &self.quest,
            npc: &self.npc,
            requirement: &self.requirement,
            description: &self.description,
        }
    }
}

pub struct Task {
    pub id: String,
    pub main: bool,
    pub chapter: String,
    pub steps: Vec<Step>,
}

/// Where the chapter plays.
pub fn chapter_map(task: &Task) -> &'static str {
    if task.chapter.contains("第二章") { "江陵府" } else { "杭州城" }
}

pub fn tasks() -> Vec<Task> {
    let objectives = read_json("tasks/task_objectives.json");
    let presentation = read_json("tasks/task_presentation.json");
    let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
    let names = |value: &Value| {
        value.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
    };
    let parents = |id: &Value| -> Vec<String> {
        presentation["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|task| task["id"] == *id)
            .into_iter()
            .flat_map(|task| task["hierarchy"].as_array().unwrap())
            .map(|row| text(&row["value"]))
            .collect()
    };
    objectives["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|task| {
            let parents = parents(&task["id"]);
            let id = text(&task["id"]).trim().to_owned();
            Task {
                main: parents.iter().any(|parent| parent == "主线任务"),
                chapter: format!("{}{}", text(&task["task_type"]), parents.concat()),
                steps: task["steps"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|step| {
                        let npc_names: Vec<String> = names(&step["npc_names"]);
                        Step {
                            quest: id.clone(),
                            index: step["index"].as_i64().unwrap(),
                            npc: npc_names.join("、"),
                            npc_names,
                            requirement: text(&step["requirement_text"]),
                            description: text(&step["description"]),
                            items: step["requirements"]
                                .as_array()
                                .unwrap()
                                .iter()
                                .map(|row| text(&row["name"]))
                                .collect(),
                        }
                    })
                    .collect(),
                id,
            }
        })
        .collect()
}

/// The text without colour markup and line breaks.
pub fn strip(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let end = start + rest[start..].find('>').expect("a closed tag");
        let tag = &rest[start + 1..end];
        if !(tag.starts_with("color=") || tag == "/color" || tag.eq_ignore_ascii_case("br")) {
            out.push_str(&rest[start..=end]);
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

/// How many `name[x,y]` the talk scripts hold, and those with nobody there.
pub fn dialogue_cells() -> (usize, Vec<String>) {
    let mut files = Vec::new();
    let mut open = vec![data().join("dialogues/maps")];
    while let Some(folder) = open.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|kind| kind == "json") {
                files.push(path);
            }
        }
    }
    files.sort();
    let (mut total, mut wrong) = (0, Vec::new());
    for path in files {
        let script: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut texts = Vec::new();
        strings(&script, &mut texts);
        for text in texts {
            let quest = QuestText { requirement: text, ..Default::default() };
            for link in quest.requirement_lines().into_iter().flatten().filter_map(|run| run.link) {
                let Some(cell) = link.cell.filter(|_| link.kind == LinkKind::Person) else {
                    continue;
                };
                total += 1;
                let near = places::npc_places(&link.name).iter().any(|place| {
                    let (x, y) = place.point.map(cell_of).unwrap_or((-99, -99));
                    (x - cell.0).abs() <= 3 && (y - cell.1).abs() <= 3
                });
                if !near {
                    wrong.push(format!("{}: {text}", path.file_stem().unwrap().to_string_lossy()));
                }
            }
        }
    }
    (total, wrong)
}

fn strings<'a>(value: &'a Value, out: &mut Vec<&'a str>) {
    match value {
        Value::String(text) => out.push(text),
        Value::Array(rows) => rows.iter().for_each(|row| strings(row, out)),
        Value::Object(rows) => rows.values().for_each(|row| strings(row, out)),
        _ => {}
    }
}
