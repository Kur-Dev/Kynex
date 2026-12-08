use gpui::{
    Animation, AnimationExt, AnyElement, ElementId, PathBuilder, Pixels, Point, canvas, div, point,
    prelude::*, px, rgb,
};
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LucideIcon {
    Plus,
    FolderPlus,
    FolderOpen,
    Trash2,
    Shuffle,
    Repeat,
    Repeat1,
    Play,
    Pause,
    SkipBack,
    SkipForward,
    RotateCcw,
    RotateCw,
    ListVideo,
    Palette,
    Captions,
    Volume2,
    VolumeX,
    Maximize2,
    Minimize2,
    Link,
    X,
    SlidersHorizontal,
    MessageSquare,
}

fn paint_strokes(
    window: &mut gpui::Window,
    ox: f32,
    oy: f32,
    sx: f32,
    sy: f32,
    stroke_w: f32,
    color: u32,
    segments: &[&[(f32, f32)]],
) {
    let pt = |x: f32, y: f32| -> Point<Pixels> { point(px(ox + x * sx), px(oy + y * sy)) };

    for seg in segments {
        if seg.len() < 2 {
            continue;
        }
        let mut builder = PathBuilder::stroke(px(stroke_w));
        builder.move_to(pt(seg[0].0, seg[0].1));
        for &(x, y) in &seg[1..] {
            builder.line_to(pt(x, y));
        }
        if let Ok(path) = builder.build() {
            window.paint_path(path, rgb(color));
        }
    }
}

/// Dibuja un ícono vectorial de línea limpia estilo Lucide (viewBox 24x24).
pub fn lucide_icon(icon: LucideIcon, size: f32, color: u32) -> AnyElement {
    let stroke_w = (size / 14.0 * 1.5).clamp(1.25, 2.0);

    canvas(
        |_bounds, _window, _cx| {},
        move |bounds, _, window, _cx| {
            let ox = f32::from(bounds.origin.x);
            let oy = f32::from(bounds.origin.y);
            let sx = f32::from(bounds.size.width) / 24.0;
            let sy = f32::from(bounds.size.height) / 24.0;

            match icon {
                LucideIcon::Plus => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[&[(5.0, 12.0), (19.0, 12.0)], &[(12.0, 5.0), (12.0, 19.0)]],
                    );
                }
                LucideIcon::FolderPlus => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (3.0, 6.0),
                                (9.0, 6.0),
                                (11.0, 8.0),
                                (21.0, 8.0),
                                (21.0, 19.0),
                                (3.0, 19.0),
                                (3.0, 6.0),
                            ],
                            &[(12.0, 11.0), (12.0, 16.0)],
                            &[(9.5, 13.5), (14.5, 13.5)],
                        ],
                    );
                }
                LucideIcon::FolderOpen => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (3.0, 19.0),
                                (3.0, 6.0),
                                (9.0, 6.0),
                                (11.0, 8.0),
                                (19.0, 8.0),
                                (19.0, 11.0),
                            ],
                            &[
                                (3.0, 19.0),
                                (6.0, 11.0),
                                (21.0, 11.0),
                                (18.0, 19.0),
                                (3.0, 19.0),
                            ],
                        ],
                    );
                }
                LucideIcon::Trash2 => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 6.0), (21.0, 6.0)],
                            &[(8.0, 6.0), (8.0, 4.0), (16.0, 4.0), (16.0, 6.0)],
                            &[(19.0, 6.0), (18.0, 20.0), (6.0, 20.0), (5.0, 6.0)],
                            &[(10.0, 11.0), (10.0, 16.0)],
                            &[(14.0, 11.0), (14.0, 16.0)],
                        ],
                    );
                }
                LucideIcon::Shuffle => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 18.0), (8.0, 18.0), (16.0, 6.0), (21.0, 6.0)],
                            &[(18.0, 3.0), (21.0, 6.0), (18.0, 9.0)],
                            &[(3.0, 6.0), (8.0, 6.0), (10.5, 9.75)],
                            &[(13.5, 14.25), (16.0, 18.0), (21.0, 18.0)],
                            &[(18.0, 15.0), (21.0, 18.0), (18.0, 21.0)],
                        ],
                    );
                }
                LucideIcon::Repeat => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 11.0), (3.0, 7.0), (21.0, 7.0)],
                            &[(18.0, 4.0), (21.0, 7.0), (18.0, 10.0)],
                            &[(21.0, 13.0), (21.0, 17.0), (3.0, 17.0)],
                            &[(6.0, 14.0), (3.0, 17.0), (6.0, 20.0)],
                        ],
                    );
                }
                LucideIcon::Repeat1 => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 11.0), (3.0, 7.0), (21.0, 7.0)],
                            &[(18.0, 4.0), (21.0, 7.0), (18.0, 10.0)],
                            &[(21.0, 13.0), (21.0, 17.0), (3.0, 17.0)],
                            &[(6.0, 14.0), (3.0, 17.0), (6.0, 20.0)],
                            &[(10.8, 10.8), (12.2, 9.5), (12.2, 14.8)],
                        ],
                    );
                }
                LucideIcon::Play => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[&[(6.0, 4.0), (20.0, 12.0), (6.0, 20.0), (6.0, 4.0)]],
                    );
                }
                LucideIcon::Pause => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (7.0, 5.0),
                                (10.0, 5.0),
                                (10.0, 19.0),
                                (7.0, 19.0),
                                (7.0, 5.0),
                            ],
                            &[
                                (14.0, 5.0),
                                (17.0, 5.0),
                                (17.0, 19.0),
                                (14.0, 19.0),
                                (14.0, 5.0),
                            ],
                        ],
                    );
                }
                LucideIcon::SkipBack => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(19.0, 20.0), (9.0, 12.0), (19.0, 4.0), (19.0, 20.0)],
                            &[(5.0, 19.0), (5.0, 5.0)],
                        ],
                    );
                }
                LucideIcon::SkipForward => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(5.0, 4.0), (15.0, 12.0), (5.0, 20.0), (5.0, 4.0)],
                            &[(19.0, 5.0), (19.0, 19.0)],
                        ],
                    );
                }
                LucideIcon::RotateCcw => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 12.0), (3.0, 7.0), (8.0, 7.0)],
                            &[
                                (3.5, 9.0),
                                (6.5, 5.5),
                                (12.0, 4.5),
                                (17.5, 6.5),
                                (19.5, 12.0),
                                (17.5, 17.5),
                                (12.0, 19.5),
                                (6.5, 17.5),
                                (4.5, 14.5),
                            ],
                        ],
                    );
                }
                LucideIcon::RotateCw => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(21.0, 12.0), (21.0, 7.0), (16.0, 7.0)],
                            &[
                                (20.5, 9.0),
                                (17.5, 5.5),
                                (12.0, 4.5),
                                (6.5, 6.5),
                                (4.5, 12.0),
                                (6.5, 17.5),
                                (12.0, 19.5),
                                (17.5, 17.5),
                                (19.5, 14.5),
                            ],
                        ],
                    );
                }
                LucideIcon::ListVideo => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 6.0), (15.0, 6.0)],
                            &[(3.0, 12.0), (12.0, 12.0)],
                            &[(3.0, 18.0), (12.0, 18.0)],
                            &[(16.0, 12.0), (21.0, 15.0), (16.0, 18.0), (16.0, 12.0)],
                        ],
                    );
                }
                LucideIcon::Palette => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (12.0, 3.0),
                                (17.0, 4.5),
                                (20.5, 8.5),
                                (20.5, 13.0),
                                (17.5, 14.5),
                                (15.0, 14.5),
                                (14.0, 17.0),
                                (15.5, 19.5),
                                (13.0, 21.0),
                                (8.0, 20.0),
                                (4.0, 16.0),
                                (3.0, 11.0),
                                (5.0, 6.0),
                                (9.0, 3.5),
                                (12.0, 3.0),
                            ],
                            &[(8.2, 9.5), (9.5, 9.5)],
                            &[(12.2, 7.5), (13.5, 7.5)],
                            &[(15.8, 10.0), (17.0, 10.0)],
                            &[(7.5, 13.5), (8.8, 13.5)],
                        ],
                    );
                }
                LucideIcon::Captions => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (3.0, 6.0),
                                (21.0, 6.0),
                                (21.0, 18.0),
                                (3.0, 18.0),
                                (3.0, 6.0),
                            ],
                            &[(7.0, 11.0), (11.0, 11.0)],
                            &[(13.0, 11.0), (17.0, 11.0)],
                            &[(7.0, 14.5), (13.0, 14.5)],
                            &[(15.0, 14.5), (17.0, 14.5)],
                        ],
                    );
                }
                LucideIcon::Volume2 => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (11.0, 5.0),
                                (6.0, 9.0),
                                (2.0, 9.0),
                                (2.0, 15.0),
                                (6.0, 15.0),
                                (11.0, 19.0),
                                (11.0, 5.0),
                            ],
                            &[(15.5, 8.5), (17.0, 10.5), (17.0, 13.5), (15.5, 15.5)],
                            &[(18.5, 6.0), (21.0, 9.5), (21.0, 14.5), (18.5, 18.0)],
                        ],
                    );
                }
                LucideIcon::VolumeX => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (11.0, 5.0),
                                (6.0, 9.0),
                                (2.0, 9.0),
                                (2.0, 15.0),
                                (6.0, 15.0),
                                (11.0, 19.0),
                                (11.0, 5.0),
                            ],
                            &[(21.0, 9.0), (15.0, 15.0)],
                            &[(15.0, 9.0), (21.0, 15.0)],
                        ],
                    );
                }
                LucideIcon::Maximize2 => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(15.0, 4.0), (20.0, 4.0), (20.0, 9.0)],
                            &[(20.0, 4.0), (14.0, 10.0)],
                            &[(9.0, 20.0), (4.0, 20.0), (4.0, 15.0)],
                            &[(4.0, 20.0), (10.0, 14.0)],
                        ],
                    );
                }
                LucideIcon::Minimize2 => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(14.0, 5.0), (14.0, 10.0), (19.0, 10.0)],
                            &[(20.0, 4.0), (14.0, 10.0)],
                            &[(10.0, 19.0), (10.0, 14.0), (5.0, 14.0)],
                            &[(4.0, 20.0), (10.0, 14.0)],
                        ],
                    );
                }
                LucideIcon::Link => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[
                                (10.0, 13.0),
                                (14.0, 9.0),
                                (17.0, 9.0),
                                (19.0, 11.0),
                                (19.0, 14.0),
                                (16.0, 17.0),
                                (13.0, 17.0),
                            ],
                            &[
                                (14.0, 11.0),
                                (10.0, 15.0),
                                (7.0, 15.0),
                                (5.0, 13.0),
                                (5.0, 10.0),
                                (8.0, 7.0),
                                (11.0, 7.0),
                            ],
                        ],
                    );
                }
                LucideIcon::X => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[&[(18.0, 6.0), (6.0, 18.0)], &[(6.0, 6.0), (18.0, 18.0)]],
                    );
                }
                LucideIcon::SlidersHorizontal => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[
                            &[(3.0, 6.0), (9.0, 6.0)],
                            &[(13.0, 6.0), (21.0, 6.0)],
                            &[(11.0, 3.5), (11.0, 8.5)],
                            &[(3.0, 12.0), (15.0, 12.0)],
                            &[(19.0, 12.0), (21.0, 12.0)],
                            &[(17.0, 9.5), (17.0, 14.5)],
                            &[(3.0, 18.0), (7.0, 18.0)],
                            &[(11.0, 18.0), (21.0, 18.0)],
                            &[(9.0, 15.5), (9.0, 20.5)],
                        ],
                    );
                }
                LucideIcon::MessageSquare => {
                    paint_strokes(
                        window,
                        ox,
                        oy,
                        sx,
                        sy,
                        stroke_w,
                        color,
                        &[&[
                            (21.0, 15.0),
                            (21.0, 6.0),
                            (3.0, 6.0),
                            (3.0, 21.0),
                            (7.5, 16.5),
                            (19.5, 16.5),
                            (21.0, 15.0),
                        ]],
                    );
                }
            }
        },
    )
    .w(px(size))
    .h(px(size))
    .into_any_element()
}

/// Envuelve un ícono Lucide con una micro-animación suave al cambiar `anim_id`.
pub fn animated_lucide_icon(
    anim_id: impl Into<ElementId>,
    icon: LucideIcon,
    size: f32,
    color: u32,
) -> AnyElement {
    div()
        .w(px(size))
        .h(px(size))
        .flex()
        .items_center()
        .justify_center()
        .child(lucide_icon(icon, size, color))
        .with_animation(
            anim_id,
            Animation::new(Duration::from_millis(220)),
            |el, delta| {
                let eased = 1.0 - (1.0 - delta).powi(3);
                let lift = (eased * std::f32::consts::PI).sin() * 1.5;
                el.opacity(0.65 + 0.35 * eased).mt(px(-lift))
            },
        )
        .into_any_element()
}
