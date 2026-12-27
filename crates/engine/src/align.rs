//! Aligning and spacing out objects of a page selected together.

use crate::{Document, Edit, EditableObject, ObjectTarget};

/// Where the objects line up, as the page is displayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
    Top,
    Middle,
    Bottom,
    /// The same space between them, from the leftmost to the rightmost.
    SpaceAcross,
    /// The same space between them, from the topmost to the lowest.
    SpaceDown,
}

impl Align {
    pub const ALL: [Align; 8] =
        [Align::Left, Align::Center, Align::Right, Align::Top, Align::Middle, Align::Bottom, Align::SpaceAcross, Align::SpaceDown];

    pub fn name(self) -> &'static str {
        match self {
            Align::Left => "left",
            Align::Center => "center",
            Align::Right => "right",
            Align::Top => "top",
            Align::Middle => "middle",
            Align::Bottom => "bottom",
            Align::SpaceAcross => "space_across",
            Align::SpaceDown => "space_down",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == name)
    }

    /// Whether it moves them sideways, not up and down.
    fn across(self) -> bool {
        matches!(self, Align::Left | Align::Center | Align::Right | Align::SpaceAcross)
    }

    /// How many objects it takes.
    fn least(self) -> usize {
        if matches!(self, Align::SpaceAcross | Align::SpaceDown) { 3 } else { 2 }
    }
}

/// How far along its axis each of `spans` (start, end) moves.
fn moves(align: Align, spans: &[(f64, f64)]) -> Vec<f64> {
    let start = spans.iter().map(|s| s.0).fold(f64::INFINITY, f64::min);
    let end = spans.iter().map(|s| s.1).fold(f64::NEG_INFINITY, f64::max);
    match align {
        // The axes run right and up.
        Align::Left | Align::Bottom => spans.iter().map(|s| start - s.0).collect(),
        Align::Right | Align::Top => spans.iter().map(|s| end - s.1).collect(),
        Align::Center | Align::Middle => spans.iter().map(|s| (start + end - s.0 - s.1) / 2.0).collect(),
        Align::SpaceAcross | Align::SpaceDown => {
            let mut order: Vec<usize> = (0..spans.len()).collect();
            let middle = |i: &usize| spans.get(*i).map_or(0.0, |s| s.0 + s.1);
            order.sort_by(|a, b| middle(a).total_cmp(&middle(b)));
            let filled: f64 = spans.iter().map(|s| s.1 - s.0).sum();
            let gap = (end - start - filled) / spans.len().saturating_sub(1).max(1) as f64;
            let mut out = vec![0.0; spans.len()];
            let mut at = start;
            for i in order {
                let (Some(s), Some(o)) = (spans.get(i), out.get_mut(i)) else { continue };
                *o = at - s.0;
                at += s.1 - s.0 + gap;
            }
            out
        }
    }
}

impl Document {
    /// The edit that lines up or spaces out the objects `targets` of `page`: each keeps its size and its other
    /// coordinate. Why not, when there are too few or they already are where they would go.
    pub fn align_objects(&self, page: usize, targets: &[ObjectTarget], align: Align) -> Result<Edit, String> {
        let all = self.editable_objects(page).map_err(|e| e.to_string())?;
        let find = |t: &ObjectTarget| all.iter().find(|o| o.target == *t).ok_or("a selected object no longer exists; select the objects again");
        let objects: Vec<&EditableObject> = targets.iter().map(find).collect::<Result<_, _>>()?;
        if objects.len() < align.least() {
            return Err(format!("select at least {} objects", align.least()));
        }
        let rotation = self.info.pages.get(page).map_or(0, |p| i64::from(p.rotation));
        let [a, b, c, d, ..] = pdfcraft_model::view_matrix_for(rotation, [0.0; 4]);
        let axis = if align.across() { [a, b] } else { [c, d] };
        let span = |o: &&EditableObject| {
            let [x0, y0, x1, y1] = o.rect;
            let (p, q) = (x0 * axis[0] + y0 * axis[1], x1 * axis[0] + y1 * axis[1]);
            (p.min(q), p.max(q))
        };
        let by = moves(align, &objects.iter().map(span).collect::<Vec<_>>());
        let moves: Vec<_> =
            objects.iter().zip(by).filter(|(_, by)| by.abs() > 0.01).map(|(o, by)| (o.target, [axis[0] * by, axis[1] * by])).collect();
        if moves.is_empty() {
            return Err("the objects already line up".into());
        }
        Ok(Edit::AlignObjects { page, moves })
    }
}

#[cfg(test)]
mod tests {
    use super::{Align, moves};

    #[test]
    fn objects_line_up_or_get_the_same_space_between_them() {
        let spans = [(10.0, 20.0), (50.0, 90.0), (25.0, 30.0)];
        assert_eq!(moves(Align::Left, &spans), [0.0, -40.0, -15.0]);
        assert_eq!(moves(Align::Right, &spans), [70.0, 0.0, 60.0]);
        assert_eq!(moves(Align::Center, &spans), [35.0, -20.0, 22.5]);
        let by = moves(Align::SpaceAcross, &spans);
        let at = |i: usize| (spans[i].0 + by[i], spans[i].1 + by[i]);
        assert_eq!((at(0), at(1)), (spans[0], spans[1]), "the outer two stay");
        assert_eq!(at(2).0 - at(0).1, at(1).0 - at(2).1, "the third stands between them");
    }
}
