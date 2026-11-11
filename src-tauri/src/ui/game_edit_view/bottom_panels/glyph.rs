//! Small native stroke icons; no filesystem asset lookup in the render path.
use gpui::{Hsla, IntoElement, ParentElement, PathBuilder, Styled, canvas, div, point, px};

#[derive(Clone, Copy)]
pub(super) enum Glyph {
    Trash,
    Copy,
    Terminal,
    Plus,
    Info,
    Chevron,
}

pub(super) fn glyph(kind: Glyph, color: Hsla) -> impl IntoElement {
    let paths: &[&[(f32, f32)]] = match kind {
        Glyph::Trash => &[
            &[(2., 4.), (14., 4.)],
            &[(5., 4.), (5., 2.), (11., 2.), (11., 4.)],
            &[(3., 4.), (4., 14.), (12., 14.), (13., 4.)],
            &[(6., 6.), (6., 12.)],
            &[(10., 6.), (10., 12.)],
        ],
        Glyph::Copy => &[
            &[(5., 5.), (14., 5.), (14., 14.), (5., 14.), (5., 5.)],
            &[(11., 3.), (11., 1.), (1., 1.), (1., 11.), (3., 11.)],
        ],
        Glyph::Terminal => &[
            &[(1., 2.), (15., 2.), (15., 14.), (1., 14.), (1., 2.)],
            &[(4., 5.), (7., 8.), (4., 11.)],
            &[(9., 11.), (12., 11.)],
        ],
        Glyph::Plus => &[&[(8., 2.), (8., 14.)], &[(2., 8.), (14., 8.)]],
        Glyph::Info => &[
            &[
                (8., 1.),
                (13., 3.),
                (15., 8.),
                (13., 13.),
                (8., 15.),
                (3., 13.),
                (1., 8.),
                (3., 3.),
                (8., 1.),
            ],
            &[(8., 7.), (8., 12.)],
            &[(8., 4.), (8., 5.)],
        ],
        Glyph::Chevron => &[&[(3., 6.), (8., 11.), (13., 6.)]],
    };
    div().size(px(16.)).flex_shrink_0().child(
        canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                for points in paths {
                    let mut builder = PathBuilder::stroke(px(1.3));
                    for (index, (x, y)) in points.iter().enumerate() {
                        let p = bounds.origin + point(px(*x), px(*y));
                        if index == 0 {
                            builder.move_to(p);
                        } else {
                            builder.line_to(p);
                        }
                    }
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
            },
        )
        .size_full(),
    )
}
