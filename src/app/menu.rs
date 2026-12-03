//! Menu ⋯ ao lado da faixa que está tocando, no estilo do YouTube Music (ícone + texto).

use super::*;

const MENU_W: f32 = 230.0;
const ITEM_H: f32 = 40.0;

#[derive(Clone, Copy)]
enum Glyph {
    Mix,
    Like,
    Save,
    Copy,
}

#[derive(Clone, Copy)]
enum Choice {
    Mix,
    ToggleLike,
    AddToPlaylist,
    CopyLink,
}

impl App {
    pub(super) fn current_track_menu(&mut self, ui: &mut egui::Ui, track: &Track) {
        let liked = self.liked_ids.contains(&track.video_id);
        let btn = icon_button_color(ui, Icon::More, 34.0, Color32::from_gray(225)).on_hover_text(tr!("menu.more"));
        let mut choice = None;
        // A barra fica no rodapé: o menu abre para cima.
        egui::Popup::menu(&btn).align(egui::RectAlign::TOP).show(|ui| {
            ui.set_width(MENU_W);
            ui.spacing_mut().item_spacing.y = 0.0;
            if menu_item(ui, Glyph::Mix, tr!("menu.create_mix")) {
                choice = Some(Choice::Mix);
            }
            if menu_item(ui, Glyph::Like, if liked { tr!("liked.remove") } else { tr!("liked.like") }) {
                choice = Some(Choice::ToggleLike);
            }
            if menu_item(ui, Glyph::Save, tr!("playlists.save_to")) {
                choice = Some(Choice::AddToPlaylist);
            }
            if menu_item(ui, Glyph::Copy, tr!("menu.copy_link")) {
                choice = Some(Choice::CopyLink);
            }
        });

        let ctx = ui.ctx().clone();
        match choice {
            Some(Choice::Mix) => self.mix_from_current(&ctx),
            Some(Choice::ToggleLike) => self.toggle_like(track, &ctx),
            Some(Choice::AddToPlaylist) => self.open_add_to(track.clone(), &ctx),
            Some(Choice::CopyLink) => {
                ctx.copy_text(format!("https://music.youtube.com/watch?v={}", track.video_id));
                self.set_info(&ctx, tr!("menu.link_copied"));
            }
            None => {}
        }
    }
}

fn menu_item(ui: &mut egui::Ui, glyph: Glyph, label: &str) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ITEM_H), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 6.0, Color32::from_white_alpha(20));
    }
    paint_glyph(ui.painter(), glyph, pos2(rect.left() + 20.0, rect.center().y), Color32::WHITE);
    ui.painter().text(pos2(rect.left() + 46.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.0), Color32::WHITE);
    resp.clicked()
}

/// Ícones desenhados com formas, como os dos botões do player.
fn paint_glyph(p: &egui::Painter, glyph: Glyph, c: Pos2, color: Color32) {
    let stroke = Stroke::new(1.6, color);
    match glyph {
        // Ponto central com ondas dos dois lados.
        Glyph::Mix => {
            p.circle_filled(c, 2.2, color);
            for r in [5.5, 9.0] {
                arc(p, c, r, -0.8, 0.8, stroke);
                arc(p, c, r, std::f32::consts::PI - 0.8, std::f32::consts::PI + 0.8, stroke);
            }
        }
        Glyph::Like => {
            p.text(c, Align2::CENTER_CENTER, "♥", FontId::proportional(18.0), color);
        }
        // Linhas de lista com um "+".
        Glyph::Save => {
            for (dy, right) in [(-6.0, 8.0), (0.0, 8.0), (6.0, -1.0)] {
                p.line_segment([c + vec2(-8.0, dy), c + vec2(right, dy)], stroke);
            }
            p.line_segment([c + vec2(2.0, 6.0), c + vec2(10.0, 6.0)], stroke);
            p.line_segment([c + vec2(6.0, 2.0), c + vec2(6.0, 10.0)], stroke);
        }
        // Duas folhas sobrepostas.
        Glyph::Copy => {
            p.add(egui::Shape::closed_line(vec![c + vec2(-3.0, -3.0), c + vec2(8.0, -3.0), c + vec2(8.0, 8.0), c + vec2(-3.0, 8.0)], stroke));
            p.add(egui::Shape::line(vec![c + vec2(-3.0, 3.0), c + vec2(-8.0, 3.0), c + vec2(-8.0, -8.0), c + vec2(3.0, -8.0), c + vec2(3.0, -3.0)], stroke));
        }
    }
}
