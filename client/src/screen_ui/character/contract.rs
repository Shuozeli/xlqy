//! Original-client geometry contract for the egui-owned character panel.
//!
//! Coordinates come from `KmState::Init`. Native image sizes come from the
//! selected character-team asset manifest. They intentionally remain separate:
//! the original client did not stretch an image to its mouse hit rectangle.

use xlqy_testkit::{
    ClipExpectation, ContractProvenance, GeometryExpectation, LogicalPoint, LogicalRect,
    SourceGeometryContract, SourceGeometryNode,
};

const ORIGIN_X: f32 = 0.0;
const ORIGIN_Y: f32 = 18.0;

fn rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
    LogicalRect::from_f32(ORIGIN_X + x, ORIGIN_Y + y, width, height)
}

fn fixed_node(id: impl Into<String>, value: LogicalRect) -> SourceGeometryNode {
    let mut node = SourceGeometryNode::new(id, ContractProvenance::OriginalClient);
    node.anchor = GeometryExpectation::Exact(LogicalPoint {
        x: value.x,
        y: value.y,
    });
    node.layout_rect = GeometryExpectation::Exact(value);
    node.clip_rect = ClipExpectation::CanvasOnly;
    node
}

fn image(
    id: &str,
    layout: LogicalRect,
    paint: LogicalRect,
    native_size: [u32; 2],
) -> SourceGeometryNode {
    let mut node = fixed_node(id, layout);
    node.provenance = ContractProvenance::OriginalManifest;
    node.paint_rect = GeometryExpectation::Exact(paint);
    node.hit_rect = GeometryExpectation::Absent;
    node.asset_canvas_size = GeometryExpectation::Exact(native_size);
    node
}

fn button(
    id: &str,
    hit: LogicalRect,
    paint: LogicalRect,
    native_size: [u32; 2],
) -> SourceGeometryNode {
    let mut node = image(id, hit, paint, native_size);
    node.hit_rect = GeometryExpectation::Exact(hit);
    node
}

fn text(id: impl Into<String>, value: LogicalRect) -> SourceGeometryNode {
    let mut node = fixed_node(id, value);
    // The label width is a source bitmap-font wrapping allowance, not the
    // painted glyph bounds. Exact glyph paint depends on the current value and
    // belongs to the future bitmap-font trace, so this contract does not invent
    // a full-width painted rectangle.
    node.paint_rect = GeometryExpectation::Ignore;
    node.hit_rect = GeometryExpectation::Absent;
    node
}

pub fn source_geometry_contract() -> SourceGeometryContract {
    let mut nodes = Vec::new();

    let mut window = fixed_node("window.Character", rect(0.0, 0.0, 320.0, 400.0));
    // KmState consumes pointer-down events anywhere in its 320x400 hit box,
    // independently of the 309x376 panel image painted at the same anchor.
    window.hit_rect = GeometryExpectation::Exact(rect(0.0, 0.0, 320.0, 400.0));
    nodes.push(window);
    nodes.push(image(
        "character.panel",
        rect(0.0, 0.0, 309.0, 376.0),
        rect(0.0, 0.0, 309.0, 376.0),
        [309, 376],
    ));
    nodes.push(image(
        "character.portrait",
        rect(20.0, 33.0, 100.0, 125.0),
        rect(20.0, 33.0, 100.0, 125.0),
        [100, 125],
    ));

    nodes.push(button(
        "character.portrait.previous",
        rect(95.0, 34.0, 11.0, 11.0),
        rect(95.0, 34.0, 12.0, 11.0),
        [12, 11],
    ));
    nodes.push(button(
        "character.portrait.next",
        rect(107.0, 34.0, 11.0, 11.0),
        rect(107.0, 34.0, 12.0, 11.0),
        [12, 11],
    ));
    nodes.push(button(
        "window.Character.close",
        rect(289.0, 10.0, 15.0, 15.0),
        rect(289.0, 10.0, 15.0, 15.0),
        [15, 15],
    ));
    for (key, y) in [
        ("strength", 163.0),
        ("celerity", 182.0),
        ("body", 200.0),
        ("soul", 218.0),
    ] {
        nodes.push(button(
            &format!("character.add.{key}"),
            rect(107.0, y, 18.0, 17.0),
            rect(107.0, y, 18.0, 17.0),
            [18, 17],
        ));
    }
    nodes.push(button(
        "character.confirm",
        rect(21.0, 237.0, 52.0, 16.0),
        rect(21.0, 237.0, 51.0, 16.0),
        [51, 16],
    ));
    nodes.push(button(
        "character.cancel",
        rect(73.0, 237.0, 52.0, 16.0),
        rect(73.0, 237.0, 51.0, 16.0),
        [51, 16],
    ));

    for (key, x, y, width) in [
        ("name", 168.0, 37.0, 120.0),
        ("profession", 169.0, 55.0, 120.0),
        ("level", 168.0, 73.0, 120.0),
        ("experience", 168.0, 91.0, 200.0),
        ("numen", 168.0, 109.0, 120.0),
        ("fame", 168.0, 127.0, 120.0),
        ("rank", 168.0, 145.0, 120.0),
        ("rota", 168.0, 163.0, 120.0),
        ("consort-label", 135.0, 181.0, 120.0),
        ("partner", 168.0, 181.0, 120.0),
        ("favor", 168.0, 199.0, 120.0),
        ("teacher-label", 135.0, 217.0, 120.0),
        ("teacher", 168.0, 217.0, 120.0),
        ("attack-wuxing", 200.0, 239.0, 120.0),
        ("physical", 200.0, 257.0, 66.0),
        ("magic", 200.0, 275.0, 66.0),
        ("fire", 200.0, 293.0, 66.0),
        ("thunder", 200.0, 311.0, 66.0),
        ("ice", 200.0, 329.0, 66.0),
        ("poison", 200.0, 347.0, 66.0),
        ("strength", 60.0, 167.0, 66.0),
        ("celerity", 60.0, 185.0, 66.0),
        ("body", 60.0, 203.0, 66.0),
        ("soul", 60.0, 221.0, 66.0),
        ("potential", 60.0, 257.0, 66.0),
        ("accuracy", 60.0, 275.0, 120.0),
        ("dodge", 60.0, 293.0, 120.0),
        ("life", 60.0, 311.0, 120.0),
        ("thew", 60.0, 329.0, 120.0),
        ("mana", 60.0, 347.0, 120.0),
    ] {
        nodes.push(text(
            format!("character.value.{key}"),
            rect(x, y, width, 12.0),
        ));
    }

    SourceGeometryContract {
        id: "character/original-source-geometry".into(),
        logical_size: [800, 600],
        nodes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_preserves_independent_source_geometry_channels() {
        let contract = source_geometry_contract();
        assert_eq!(contract.nodes.len(), 42);

        let portrait = contract
            .nodes
            .iter()
            .find(|node| node.id == "character.portrait")
            .unwrap();
        assert_eq!(
            portrait.layout_rect,
            GeometryExpectation::Exact(rect(20.0, 33.0, 100.0, 125.0))
        );

        let confirm = contract
            .nodes
            .iter()
            .find(|node| node.id == "character.confirm")
            .unwrap();
        assert_eq!(
            confirm.hit_rect,
            GeometryExpectation::Exact(rect(21.0, 237.0, 52.0, 16.0))
        );
        assert_eq!(
            confirm.paint_rect,
            GeometryExpectation::Exact(rect(21.0, 237.0, 51.0, 16.0))
        );
    }
}
