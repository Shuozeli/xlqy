//! Every number that a script draws must be looked at.

use super::*;

/// What a program does with the drawn number, first thing.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Fate {
    Looked,
    Drawn,
    Forgotten,
}

struct Line {
    number: u32,
    op: String,
    name: String,
    raw: String,
    reads: Vec<String>,
}

impl Line {
    fn mentions_var(&self, variable: &str) -> bool {
        self.reads.iter().any(|r| r == variable) || mentions(&self.raw, variable)
    }
}

/// Whether `raw` reads `$variable`, and not one that only begins like it.
fn mentions(raw: &str, variable: &str) -> bool {
    raw.split('$').skip(1).any(|rest| {
        rest.strip_prefix(variable).is_some_and(|after| {
            !after.starts_with(|next: char| next.is_alphanumeric() || next == '_')
        })
    })
}

/// The variable that `raw`, a `Random($R,3)`, draws into.
fn drawn_variable(raw: &str) -> &str {
    let after = raw.split_once('$').map_or("", |(_, after)| after);
    after
        .split([',', ')', ' ', '\t'])
        .next()
        .unwrap_or_default()
}

/// What becomes of `variable` in the procedure behind line `from`, and in the
/// procedures that it calls.
fn fate(lines: &[Line], from: usize, variable: &str, inside: &mut Vec<String>) -> Fate {
    for line in &lines[from..] {
        match line.op.as_str() {
            "comment" => {}
            "end_proc" => return Fate::Forgotten,
            "call" => {
                let begins = lines
                    .iter()
                    .position(|other| other.op == "proc" && other.name == line.name);
                if let Some(begins) = begins.filter(|_| !inside.contains(&line.name)) {
                    inside.push(line.name.clone());
                    let there = fate(lines, begins + 1, variable, inside);
                    inside.pop();
                    if there == Fate::Looked {
                        return there;
                    }
                }
            }
            _ if line.name == "Random" && drawn_variable(&line.raw) == variable => {
                return Fate::Drawn
            }
            _ if line.mentions_var(variable) => return Fate::Looked,
            _ => {}
        }
    }
    Fate::Forgotten
}

/// The draws of `lines` that nobody looks at.
fn unused(lines: &[Line]) -> Vec<(u32, String)> {
    (0..lines.len())
        .filter(|at| lines[*at].op != "comment" && lines[*at].name == "Random")
        .filter(|at| {
            let variable = drawn_variable(&lines[*at].raw);
            fate(lines, at + 1, variable, &mut Vec::new()) != Fate::Looked
        })
        .map(|at| (lines[at].number, lines[at].raw.trim().to_owned()))
        .collect()
}

fn of_the_catalogue(script: &IrScript) -> Vec<Line> {
    let lines = script.instructions.iter();
    lines
        .map(|line| {
            let mut reads = Vec::new();
            for operand in [&line.left, &line.right, &line.value] {
                if operand.kind == "variable" && !operand.name.is_empty() {
                    reads.push(operand.name.clone());
                }
            }
            if line.op != "let" && line.target.kind == "variable" && !line.target.name.is_empty() {
                reads.push(line.target.name.clone());
            }
            for arg in &line.arguments {
                if arg.kind == "variable" && !arg.name.is_empty() {
                    reads.push(arg.name.clone());
                }
            }
            Line {
                number: line.source_line,
                op: line.op.clone(),
                name: match line.op.as_str() {
                    "call" => line.target.name.clone(),
                    "proc" => line.name.clone(),
                    _ => line.host_name.clone(),
                },
                raw: line.raw.clone(),
                reads,
            }
        })
        .collect()
}

fn data() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

#[test]
fn no_script_draws_a_number_and_forgets_it() {
    // Arrange
    // Audits `Random(...)` calls across all compiled scripts in `scripts.fbs`.
    let catalogue = TaskIrCatalogue::load(&data()).expect("task IR");
    let scripts: Vec<_> = catalogue
        .server_scripts
        .iter()
        .chain(&catalogue.client_scripts)
        .map(|script| (script.id.as_str(), of_the_catalogue(script)))
        .collect();
    let draws = scripts
        .iter()
        .flat_map(|(_, lines)| lines)
        .filter(|line| line.name == "Random")
        .count();

    // Act
    let forgotten: Vec<_> = scripts
        .iter()
        .flat_map(|(id, lines)| {
            let unused = unused(lines).into_iter();
            unused.map(move |(line, raw)| format!("{id} {line}: {raw}"))
        })
        .collect();

    // Assert
    assert!(draws > 1_000, "only {draws} draws were seen");
    assert!(forgotten.is_empty(), "{forgotten:#?}");
}

#[test]
fn no_death_script_draws_a_number_and_forgets_it() {
    // Arrange
    let catalogue = crate::death_scripts::SourceDeathScriptCatalogue::load(&data()).unwrap();
    let scripts: Vec<(String, Vec<Line>)> = catalogue
        .programs()
        .into_iter()
        .map(|(id, lines)| {
            let lines = lines.into_iter();
            let lines = lines.map(|(number, [op, name, raw])| Line {
                number,
                op,
                name,
                raw,
                reads: Vec::new(),
            });
            (id, lines.collect())
        })
        .collect();

    // Act
    let forgotten: Vec<_> = scripts
        .iter()
        .flat_map(|(id, lines)| {
            let unused = unused(lines).into_iter();
            unused.map(move |(line, raw)| format!("{id} {line}: {raw}"))
        })
        .collect();

    // Assert
    let draws = scripts.iter().flat_map(|(_, lines)| lines);
    assert!(draws.filter(|line| line.name == "Random").count() > 50);
    assert!(forgotten.is_empty(), "{forgotten:#?}");
}

#[test]
fn a_forgotten_draw_is_found() {
    // Arrange
    let line = |number, op: &str, name: &str, raw: &str| Line {
        number,
        op: op.into(),
        name: name.into(),
        raw: raw.into(),
        reads: Vec::new(),
    };
    let lines = [
        line(1, "proc", "Main", "ProcMain"),
        line(2, "host_call", "Random", "Random($R,10)"),
        line(3, "if", "", "If($R == 1)"),
        line(4, "end_if", "", "EndIf"),
        line(5, "host_call", "Random", "Random($R,3)"),
        line(6, "host_call", "GiveItem", "GiveItem(\"强化宝石\",1,1)"),
        line(7, "host_call", "Random", "Random($R,5)"),
        line(8, "call", "A", "Call A"),
        line(9, "end_proc", "", "EndProc"),
        line(10, "proc", "A", "Proc A"),
        line(11, "if", "", "If($Rest == 1)"),
        line(12, "if", "", "If($R == 1)"),
        line(13, "end_proc", "", "EndProc"),
    ];

    // Act
    let unused = unused(&lines);

    // Assert
    assert_eq!(unused, [(5, "Random($R,3)".to_owned())]);
}
