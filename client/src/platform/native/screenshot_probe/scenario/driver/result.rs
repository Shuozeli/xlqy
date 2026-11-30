use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use super::super::Position;

pub(super) struct FreshResult {
    character: String,
    finish: Position,
}

pub(super) fn write_fresh(
    path: &Path,
    character: &str,
    start: &Position,
    finish: &Position,
) -> Result<(), String> {
    if start.map != finish.map || (start.x == finish.x && start.y == finish.y) {
        return Err("native E2E did not confirm a same-map position change".into());
    }
    write_new(
        path,
        &format!(
            "character={character}\nmap={}\nstart_x={}\nstart_y={}\nend_x={}\nend_y={}\n",
            finish.map, start.x, start.y, finish.x, finish.y
        ),
    )
}

pub(super) fn write_resume(path: &Path, actual: &Position) -> Result<(), String> {
    write_new(
        path,
        &format!(
            "map={}\nloaded_x={}\nloaded_y={}\n",
            actual.map, actual.x, actual.y
        ),
    )
}

pub(super) fn read_fresh(path: &Path) -> Result<FreshResult, String> {
    let contents = std::fs::read_to_string(path)
        .map_err(|error| format!("read {}: {error}", path.display()))?;
    let get = |key| {
        contents
            .lines()
            .find_map(|line| {
                line.split_once('=')
                    .filter(|(name, _)| *name == key)
                    .map(|(_, value)| value)
            })
            .ok_or_else(|| format!("{} has no {key}", path.display()))
    };
    let parse_coordinate = |key| -> Result<u16, String> {
        get(key)?
            .parse::<u16>()
            .map_err(|error| format!("{} invalid {key}: {error}", path.display()))
    };
    Ok(FreshResult {
        character: get("character")?.to_owned(),
        finish: Position {
            map: get("map")?.to_owned(),
            x: parse_coordinate("end_x")?,
            y: parse_coordinate("end_y")?,
        },
    })
}

pub(super) fn verify_resume(
    prior: &FreshResult,
    character: &str,
    actual: &Position,
) -> Result<(), String> {
    if prior.character != character || prior.finish.map != actual.map {
        return Err("native E2E restart loaded a different character or map".into());
    }
    let dx = i32::from(prior.finish.x) - i32::from(actual.x);
    let dy = i32::from(prior.finish.y) - i32::from(actual.y);
    if dx.abs() > 2 || dy.abs() > 2 {
        return Err(format!(
            "native E2E position not persisted: saved {},{}, loaded {},{}",
            prior.finish.x, prior.finish.y, actual.x, actual.y
        ));
    }
    Ok(())
}

fn write_new(path: &Path, body: &str) -> Result<(), String> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|error| format!("create {}: {error}", path.display()))?;
    file.write_all(body.as_bytes())
        .map_err(|error| format!("write {}: {error}", path.display()))?;
    file.sync_all()
        .map_err(|error| format!("sync {}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_rejects_position_drift_outside_rounding_tolerance() {
        // Arrange
        let prior = FreshResult {
            character: "Hero".into(),
            finish: Position {
                map: "杭州城".into(),
                x: 200,
                y: 100,
            },
        };
        let near = Position {
            map: "杭州城".into(),
            x: 201,
            y: 99,
        };
        let far = Position {
            map: "杭州城".into(),
            x: 205,
            y: 100,
        };

        // Act
        let near_result = verify_resume(&prior, "Hero", &near);
        let far_result = verify_resume(&prior, "Hero", &far);

        // Assert
        assert!(near_result.is_ok());
        assert!(far_result.is_err());
    }
}
