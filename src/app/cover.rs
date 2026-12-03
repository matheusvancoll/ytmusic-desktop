//! Capas geradas para as playlists locais: degradê com cantos arredondados e uma nota
//! musical, desenhados em vetor (nítidos em qualquer tamanho, sem arquivo de imagem).

use super::*;
use egui::epaint::{PathShape, PathStroke};

/// Marcador no campo `thumb` para "desenhe a capa gerada de número N".
const COVER_PREFIX: &str = "cover:";

pub(super) type Colors = (Color32, Color32);

/// Cores que o usuário pode escolher para a capa.
pub(super) const PALETTES: [Colors; 6] = [
    (Color32::from_rgb(0xff, 0x41, 0x6c), Color32::from_rgb(0xff, 0x9f, 0x43)), // pôr do sol
    (Color32::from_rgb(0x6a, 0x11, 0xcb), Color32::from_rgb(0xe1, 0x4e, 0xea)), // violeta
    (Color32::from_rgb(0x1b, 0x4d, 0xe4), Color32::from_rgb(0x12, 0xc6, 0xdf)), // oceano
    (Color32::from_rgb(0x0b, 0x7a, 0x6b), Color32::from_rgb(0x5c, 0xdb, 0x7f)), // floresta
    (Color32::from_rgb(0xc3, 0x14, 0x32), Color32::from_rgb(0x4a, 0x0b, 0x2e)), // vinho
    (Color32::from_rgb(0x23, 0x25, 0x33), Color32::from_rgb(0x6b, 0x74, 0x8f)), // grafite
];

pub(super) fn palette(n: u8) -> Colors {
    PALETTES[n as usize % PALETTES.len()]
}

pub(super) fn cover_thumb(n: u8) -> String {
    format!("{COVER_PREFIX}{n}")
}

/// As cores, se `thumb` pede uma capa gerada.
pub(super) fn generated_cover(thumb: &str) -> Option<Colors> {
    thumb.strip_prefix(COVER_PREFIX).map(|n| palette(n.parse().unwrap_or(0)))
}

/// Contorno de um retângulo arredondado, no sentido horário.
fn rounded_outline(rect: Rect, radius: f32) -> Vec<Pos2> {
    const STEPS: usize = 8;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -0.25_f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 0.25),
        (pos2(rect.left() + r, rect.top() + r), 0.5),
    ];
    let mut points = Vec::with_capacity(4 * (STEPS + 1));
    for (center, start) in corners {
        for i in 0..=STEPS {
            let a = (start + 0.25 * i as f32 / STEPS as f32) * std::f32::consts::TAU;
            points.push(center + vec2(a.cos(), a.sin()) * r);
        }
    }
    points
}

/// Degradê diagonal (canto superior esquerdo → inferior direito).
pub(super) fn paint_gradient(p: &egui::Painter, rect: Rect, radius: f32, (from, to): Colors) {
    let color = move |bounds: Rect, at: Pos2| {
        let t = ((at.x - bounds.left()) / bounds.width() + (at.y - bounds.top()) / bounds.height()) / 2.0;
        from.lerp_to_gamma(to, t.clamp(0.0, 1.0))
    };
    let points = rounded_outline(rect, radius);
    let mut mesh = egui::Mesh::default();
    mesh.colored_vertex(rect.center(), color(rect, rect.center()));
    for &at in &points {
        mesh.colored_vertex(at, color(rect, at));
    }
    let n = points.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(egui::Shape::mesh(mesh));
    // A malha não tem suavização de borda; o contorno de 1px resolve.
    p.add(PathShape { points, closed: true, fill: Color32::TRANSPARENT, stroke: PathStroke::new_uv(1.0, color) });
}

/// Capa completa: degradê, anéis de "disco" e duas colcheias.
pub(super) fn paint_art(p: &egui::Painter, rect: Rect, radius: f32, colors: Colors) {
    paint_gradient(p, rect, radius, colors);
    let (c, w) = (rect.center(), rect.width());
    p.circle_filled(c, w * 0.29, Color32::from_white_alpha(20));
    p.circle_stroke(c, w * 0.39, Stroke::new((w * 0.007).max(1.0), Color32::from_white_alpha(28)));

    let u = w * 0.055;
    let ink = Color32::from_white_alpha(240);
    let (left, right) = (c + vec2(-1.7 * u, 1.8 * u), c + vec2(1.7 * u, 1.2 * u));
    let (left_top, right_top) = (c + vec2(-0.9 * u, -1.9 * u), c + vec2(2.5 * u, -2.5 * u));
    for (head, top) in [(left, left_top), (right, right_top)] {
        p.circle_filled(head, u, ink);
        p.line_segment([pos2(top.x, head.y), top], Stroke::new(u * 0.42, ink));
    }
    let edge = vec2(u * 0.21, 0.0);
    p.add(egui::Shape::convex_polygon(
        vec![left_top - edge, right_top + edge, right_top + edge + vec2(0.0, u), left_top - edge + vec2(0.0, u)],
        ink,
        Stroke::NONE,
    ));
}
