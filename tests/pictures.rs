//! Reads and draws whole pictures.

use std::path::Path;

use lisa::read::Reader;
use lisa::render::{only, parts, render};
use lisa::scene::Scene;
use tiny_skia::Pixmap;

fn read(text: &str) -> Result<Scene, String> {
    let mut reader = Reader::new(Path::new("examples"));
    let scene = reader.read("test.lconf", text.into());
    scene.map_err(|e| e.show(&reader.sources))
}

fn draw(text: &str) -> Pixmap {
    let scene = read(&format!("canvas: 100, 100; origin: center\n{text}"));
    let scene = scene.unwrap_or_else(|e| panic!("{e}"));
    render(&scene, scene.whole(100.0)).expect("it fits")
}

/// Red, green, blue and alpha, seen from the center.
fn at(picture: &Pixmap, x: i32, y: i32) -> [u8; 4] {
    let p = picture.pixel((x + 50) as u32, (y + 50) as u32);
    let c = p.expect("on the canvas").demultiply();
    [c.red(), c.green(), c.blue(), c.alpha()]
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const CLEAR: [u8; 4] = [0, 0, 0, 0];

#[test]
fn examples_can_be_drawn() {
    for entry in std::fs::read_dir("examples").expect("a folder") {
        let path = entry.expect("a file").path();
        if path.extension().is_some_and(|e| e == "lconf") {
            let text = std::fs::read_to_string(&path).expect("text");
            let scene = read(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            render(&scene, scene.whole(64.0)).expect("it fits");
        }
    }
}

#[test]
fn everything_in_the_docs_works() {
    for file in ["docs/lconf.md", "README.md"] {
        let text = std::fs::read_to_string(file).expect("the docs");
        let blocks: Vec<&str> = text
            .split("```lconf\n")
            .skip(1)
            .filter_map(|b| b.split("```").next())
            .collect();
        assert!(!blocks.is_empty());
        for block in blocks {
            let scene = read(block).unwrap_or_else(|e| panic!("{file}: {e}"));
            let picture = render(&scene, scene.whole(64.0)).expect("it fits");
            assert!(picture.pixels().iter().any(|p| p.alpha() > 0), "{block}");
        }
    }
}

#[test]
fn shapes_sit_around_their_center() {
    let picture = draw("rect { size: 40, 20; at: 10, 0; fill: #f00 }");
    assert_eq!(at(&picture, 10, 0), RED);
    assert_eq!(at(&picture, 28, 8), RED);
    assert_eq!(at(&picture, -12, 0), CLEAR);
    assert_eq!(at(&picture, 10, 12), CLEAR);
}

#[test]
fn things_in_a_shape_stay_inside() {
    let picture =
        draw("circle { r: 20; fill: #f00; rect { size: 90, 90; at: 45, 0; fill: #00f } }");
    assert_eq!(at(&picture, -10, 0), RED);
    assert_eq!(at(&picture, 10, 0), BLUE);
    assert_eq!(at(&picture, 30, 0), CLEAR);
}

#[test]
fn groups_can_cut_mask_and_paint_inside() {
    let square = "rect { size: 60, 60; fill: #f00 }";
    let half = "rect { size: 50, 100; at: 25, 0; fill: #00f }";
    let cut = draw(&format!("group {{ {square}; cut {{ {half} }} }}"));
    assert_eq!((at(&cut, -10, 0), at(&cut, 10, 0)), (RED, CLEAR));
    let mask = draw(&format!("group {{ {square}; mask {{ {half} }} }}"));
    assert_eq!((at(&mask, -10, 0), at(&mask, 10, 0)), (CLEAR, RED));
    let inside = draw(&format!("group {{ {square}; inside {{ {half} }} }}"));
    assert_eq!((at(&inside, 10, 0), at(&inside, 40, 0)), (BLUE, CLEAR));
}

#[test]
fn a_group_with_a_fill_is_one_shape() {
    let picture = draw(
        "group { fill: #f00; circle { r: 10; at: -10, 0 }; circle { r: 10; at: 10, 0; fill: #0f0 } }",
    );
    assert_eq!((at(&picture, -10, 0), at(&picture, 10, 0)), (RED, RED));
}

#[test]
fn copies_go_around_the_center() {
    let picture = draw("circle { r: 6; at: 30, 0; fill: #f00; repeat: 4, rotate=90 }");
    for (x, y) in [(30, 0), (0, 30), (-30, 0), (0, -30)] {
        assert_eq!(at(&picture, x, y), RED);
    }
    let picture = draw("circle { r: 6; at: 30, 20; fill: #f00; mirror: x }");
    assert_eq!((at(&picture, -30, 20), at(&picture, 30, -20)), (RED, CLEAR));
}

#[test]
fn effects_go_past_the_edge() {
    let square = "rect { size: 40, 40; fill: #f00;";
    let picture = draw(&format!("{square} outline: 10, #00f }}"));
    assert_eq!(at(&picture, 0, 0), RED);
    assert_eq!(at(&picture, 25, 0), BLUE);
    assert_eq!(at(&picture, 35, 0), CLEAR);
    let picture = draw(&format!("{square} shadow: 0, 15, 0, #00f }}"));
    assert_eq!((at(&picture, 0, 30), at(&picture, 0, -30)), (BLUE, CLEAR));
    let picture = draw(&format!("{square} extrude: 0, 15, #00f }}"));
    assert_eq!((at(&picture, 0, 30), at(&picture, 0, 40)), (BLUE, CLEAR));
}

#[test]
fn outlines_stay_out_of_glass() {
    let picture = draw("rect { size: 40, 40; fill: #ff000040; outline: 10, #00f }");
    assert_eq!(at(&picture, 25, 0), BLUE);
    let [red, _, blue, alpha] = at(&picture, 0, 0);
    assert!(red > 250 && blue < 5 && (60..70).contains(&alpha));
}

#[test]
fn a_bevel_is_light_where_the_light_comes_from() {
    let picture = draw("rect { size: 60, 60; fill: #808080; bevel: 12, angle=-90 }");
    let [top, middle, bottom] = [-26, 0, 26].map(|y| at(&picture, 0, y)[0]);
    assert!(top > middle && middle > bottom, "{top} {middle} {bottom}");
}

#[test]
fn objects_keep_their_values_apart() {
    let picture = draw(
        "object dot { color = #f00; circle { r: 8; fill: color } }
         dot { at: -20, 0 }
         dot { at: 20, 0; color = #00f }",
    );
    assert_eq!((at(&picture, -20, 0), at(&picture, 20, 0)), (RED, BLUE));
}

#[test]
fn sprites_have_hard_edges() {
    let picture = draw("sprite { pixel: 20; colors: r=#f00, b=#00f; rows: \"rb\", \".r\" }");
    assert_eq!(at(&picture, -1, -5), RED);
    assert_eq!(at(&picture, 0, -5), BLUE);
    assert_eq!(at(&picture, -5, 5), CLEAR);
}

#[test]
fn values_can_be_set_from_outside() {
    let mut reader = Reader::new(Path::new("examples"));
    reader.set("color=#00f").expect("a value");
    let text = "canvas: 100, 100; color = #f00; background: color";
    let scene = reader.read("test.lconf", text.into()).expect("a picture");
    let picture = render(&scene, scene.whole(100.0)).expect("it fits");
    assert_eq!(at(&picture, 0, 0), BLUE);
}

#[test]
fn parts_know_where_they_are() {
    let text = "group a { at: 200, 300; circle b { r: 50; at: 100, 0 } }";
    let mut scene = read(text).expect("a picture");
    let found = parts(&scene);
    let names: Vec<&str> = found.iter().map(|p| p.path.as_str()).collect();
    assert_eq!(names, ["a", "a.b"]);
    let b = found[1].bounds.expect("it can be seen");
    assert!(
        (b.x - 250.0).abs() < 4.0 && (b.w - 100.0).abs() < 6.0,
        "{b:?}"
    );
    only(&mut scene.items, "a.b", "");
    assert_eq!(scene.items[0].items.len(), 1);
}

#[test]
fn mistakes_are_explained() {
    for (text, message) in [
        ("circel { r: 5 }", "did you mean `circle`?"),
        (
            "circle { r: 5; colour: #f00 }",
            "`circle` has no setting `colour`",
        ),
        ("circle { }", "needs `r`"),
        ("circle { r: 5; fill: gold }", "nothing is called `gold`"),
        (
            "circle { r: 5; shadow: colr=#f00 }",
            "did you mean `color`?",
        ),
        ("circle { r: 5", "never closed"),
        ("circle { r: 5 fill: #f00 }", "Values need a `,`"),
        ("object a { a { } }\na { }", "contain itself"),
        ("use \"../secret.lconf\"", "same folder"),
        ("export: \"../../x.png\"", "in this folder"),
        ("image { file: \"/etc/passwd\" }", "same folder"),
        ("canvas: 99999, 5", "a canvas goes from"),
        ("rect { size: 0, 5 }", "has no area"),
    ] {
        let error = read(text).expect_err(text);
        assert!(error.contains(message), "{text}\n{error}");
        assert!(error.contains("--> "), "it says where: {error}");
    }
}

#[test]
fn odd_input_never_crashes() {
    let text = std::fs::read_to_string("examples/gems.lconf").expect("text");
    let chars: Vec<char> = text.chars().collect();
    for i in 0..chars.len() {
        let cut: String = chars[..i].iter().collect();
        let without: String = chars[..i].iter().chain(&chars[i + 1..]).collect();
        let _ = read(&cut);
        let _ = read(&without);
    }
    let _ = read(&"group {".repeat(5000));
    let _ = read(&format!("fill: {}", "(".repeat(5000)));
}
