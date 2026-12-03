//! Aba "Início": prateleiras horizontais de sugestões, como na home do YouTube Music.
//! Sem conta conectada, mostra temas sorteados a cada abertura (e o botão "Outras
//! sugestões" sorteia de novo); com conta, a home personalizada dela.

use super::*;

const CARD_GAP: f32 = 16.0;

impl App {
    pub(super) fn home_view(&mut self, ui: &mut egui::Ui, wide: bool) {
        let ctx = ui.ctx().clone();
        let logged = self.client.is_logged_in();

        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Início").size(if wide { 28.0 } else { 22.0 }).strong());
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pill_button(ui, if logged { "Atualizar" } else { "Outras sugestões" }, false).clicked() {
                    self.home = None;
                    self.ensure_home(&ctx);
                }
            });
        });
        ui.add_space(10.0);

        if !logged {
            egui::Frame::new().fill(Color32::from_gray(0x1c)).corner_radius(10.0).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Sugestões aleatórias. Conecte sua conta para ver recomendações só suas e curtir músicas.").color(DIM));
                    if pill_button(ui, "Conectar conta", true).clicked() {
                        self.connect_account(&ctx);
                    }
                });
            });
        }

        let Some(shelves) = self.home.clone() else {
            return empty_state(ui, "Carregando...", "");
        };
        if shelves.is_empty() {
            empty_state(ui, "Não foi possível carregar as sugestões", "Confira a conexão e tente de novo.");
            ui.vertical_centered(|ui| {
                if pill_button(ui, "Tentar de novo", true).clicked() {
                    self.home = None;
                    self.ensure_home(&ctx);
                }
            });
            return;
        }

        let card_w = if wide { 160.0 } else { 130.0 };
        let mut picked: Option<HomeItem> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for (i, shelf) in shelves.iter().enumerate() {
                ui.add_space(16.0);
                if !shelf.strapline.is_empty() {
                    ui.label(RichText::new(shelf.strapline.to_uppercase()).color(DIM).size(12.0));
                }
                let mut step = 0.0_f32;
                ui.horizontal(|ui| {
                    ui.add(egui::Label::new(RichText::new(&shelf.title).size(if wide { 26.0 } else { 20.0 }).strong()).truncate());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if round_arrow(ui, 1.0) {
                            step = 1.0;
                        }
                        if round_arrow(ui, -1.0) {
                            step = -1.0;
                        }
                    });
                });
                ui.add_space(8.0);

                // As setas rolam tres cartoes por vez; o resto da rolagem (arrastar) continua livre.
                let stored = self.shelf_offsets.get(&i).copied().unwrap_or(0.0);
                let wanted = (stored + step * (card_w + CARD_GAP) * 3.0).max(0.0);
                let out = egui::ScrollArea::horizontal()
                    .id_salt(("shelf", i))
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .horizontal_scroll_offset(wanted)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = CARD_GAP;
                            for item in &shelf.items {
                                if shelf_card(ui, item, card_w) {
                                    picked = Some(item.clone());
                                }
                            }
                        });
                    });
                self.shelf_offsets.insert(i, out.state.clamped_offset().x);
            }
            ui.add_space(24.0);
        });

        match picked {
            Some(HomeItem::Song(track)) => self.play_from(&[track], 0, true, &ctx),
            Some(HomeItem::Playlist(p)) => self.open_item(&ctx, p),
            None => {}
        }
    }
}

/// Cartao quadrado: capa, titulo e subtitulo. Devolve true se clicado.
fn shelf_card(ui: &mut egui::Ui, item: &HomeItem, w: f32) -> bool {
    let (thumb, title, sub) = match item {
        HomeItem::Song(t) => (&t.thumb, &t.title, &t.artists),
        HomeItem::Playlist(p) => (&p.thumb, &p.title, &p.subtitle),
    };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, w + 54.0), Sense::click());
    let img = Rect::from_min_size(rect.min, Vec2::splat(w));
    paint_cover(ui, img, thumb, 8.0, 360);
    if resp.hovered() {
        ui.painter().rect_filled(img, 8.0, Color32::from_black_alpha(90));
        play_badge(ui.painter(), img.center(), 24.0);
    }
    paint_text(ui, pos2(rect.min.x, img.bottom() + 8.0), title, FontId::proportional(15.0), Color32::WHITE, w);
    paint_text(ui, pos2(rect.min.x, img.bottom() + 29.0), sub, FontId::proportional(13.0), DIM, w);
    resp.clicked()
}

/// Botao redondo com seta (`dir` = 1 direita, -1 esquerda), como o das prateleiras do YouTube Music.
fn round_arrow(ui: &mut egui::Ui, dir: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    let c = rect.center();
    let color = if resp.hovered() { Color32::WHITE } else { Color32::from_gray(200) };
    ui.painter().circle_stroke(c, 15.0, Stroke::new(1.0, Color32::from_white_alpha(70)));
    arrow_head(ui.painter(), c + vec2(dir * 2.5, 0.0), dir, color);
    resp.clicked()
}
