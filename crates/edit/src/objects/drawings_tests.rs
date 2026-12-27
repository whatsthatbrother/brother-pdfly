use super::super::{EditableObject, ObjectKind, ObjectTarget, copy_objects, editable_objects, move_objects, paste_objects};
use super::*;

fn page(content: &str) -> Document {
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".into(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 200] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>".into(),
        format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()),
    ];
    let mut out = b"%PDF-1.7\n".to_vec();
    for (i, o) in objects.iter().enumerate() {
        out.extend(format!("{} 0 obj\n{o}\nendobj\n", i + 1).bytes());
    }
    out.extend(b"trailer\n<< /Size 5 /Root 1 0 R >>\n%%EOF".iter());
    Document::open(std::sync::Arc::new(out)).unwrap()
}

fn drawn(doc: &Document) -> Vec<EditableObject> {
    editable_objects(doc, 0).unwrap().into_iter().filter(|o| o.target.kind == ObjectKind::Drawing).collect()
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.01)
}

const TABLE: &str = "1 1 1 rg 0 0 200 200 re f 0 0 0 RG 2 w 20 20 100 60 re S q 2 0 0 2 0 0 cm 10 25 m 60 25 l S Q \
                     1 0 0 rg 150 150 20 20 re f BT /F1 10 Tf 30 60 Td (Cell) Tj ET q 0 0 50 200 re W n 10 100 m 40 100 l S Q";

#[test]
fn a_pages_lines_and_shapes_are_objects_but_not_its_background_or_clips() {
    let doc = page(TABLE);
    let boxes: Vec<_> = drawn(&doc).iter().map(|o| o.rect).collect();
    assert_eq!(boxes.len(), 4, "{boxes:?}");
    assert!(near(boxes[0], [19.0, 19.0, 121.0, 81.0]), "with the line's thickness: {boxes:?}");
    assert!(near(boxes[2], [150.0, 150.0, 170.0, 170.0]));
    let frame = drawn(&doc)[0].shape.clone().unwrap();
    assert!(frame.hit([20.0, 50.0], 1.0) && !frame.hit([70.0, 40.0], 1.0), "a frame is taken by its line, not its inside");
    assert!(drawn(&doc)[2].shape.clone().unwrap().hit([160.0, 160.0], 0.0), "a filled shape by its inside");
}

#[test]
fn a_moved_drawing_leaves_everything_else_and_moves_again_without_growing_the_page() {
    let mut doc = page(TABLE);
    let before = editable_objects(&doc, 0).unwrap();
    let line = ObjectTarget { kind: ObjectKind::Drawing, index: 1 };
    move_objects(&mut doc, 0, &[line], [10.0, -20.0]).unwrap();
    let once = editable_objects(&doc, 0).unwrap();
    for (old, new) in before.iter().zip(&once) {
        let by = if old.target == line { [10.0, -20.0] } else { [0.0; 2] };
        let to = [old.rect[0] + by[0], old.rect[1] + by[1], old.rect[2] + by[0], old.rect[3] + by[1]];
        assert!(near(new.rect, to), "{old:?} is at {:?}", new.rect);
    }
    let length = |doc: &Document| super::super::checked_streams(doc, 0).unwrap()[0].data.len();
    let grown = length(&doc);
    move_objects(&mut doc, 0, &[line], [-10.0, 20.0]).unwrap();
    assert!(near(drawn(&doc)[1].rect, before.iter().find(|o| o.target == line).unwrap().rect));
    assert!(length(&doc) <= grown + 8, "the second move changes the first");
}

#[test]
fn a_drawing_a_clip_would_cut_off_does_not_move_there() {
    let mut doc = page(TABLE);
    let clipped = ObjectTarget { kind: ObjectKind::Drawing, index: 3 };
    assert!(move_objects(&mut doc, 0, &[clipped], [100.0, 0.0]).is_err());
    move_objects(&mut doc, 0, &[clipped], [5.0, 0.0]).unwrap();
}

#[test]
fn deleted_drawings_go_alone_and_copied_ones_paste() {
    let mut doc = page(TABLE);
    let copy = copy_objects(&doc, 0, &[drawn(&doc)[2].target]).unwrap();
    delete_drawings(&mut doc, 0, &[0, 2]).unwrap();
    assert_eq!(drawn(&doc).len(), 2);
    let text = editable_objects(&doc, 0).unwrap().into_iter().find(|o| o.target.kind == ObjectKind::Text).unwrap();
    assert_eq!(text.text.as_deref(), Some("Cell"));
    assert!(delete_drawings(&mut doc, 0, &[7]).is_err(), "a stale index");
    paste_objects(&mut doc, 0, &copy, [-100.0, 0.0]).unwrap();
    assert!(drawn(&doc).iter().any(|o| near(o.rect, [50.0, 150.0, 70.0, 170.0])), "{:?}", drawn(&doc));
}
