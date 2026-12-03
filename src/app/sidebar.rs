//! Menu lateral, como no YouTube Music: navegação, "Nova playlist" e a lista das suas
//! playlists (locais e da conta), cada uma com um botão de tocar no hover.

use super::playlists::local_as_playlist;
use super::*;

pub(super) const SIDEBAR_W: f32 = 240.0;
const ENTRY_H: f32 = 50.0;

enum Picked {
    Open(Playlist),
    Play(Playlist),
}

impl App {
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let logged = self.client.is_logged_in();
        self.ensure_playlists(&ctx);

        ui.add_space(6.0);
        // Com uma playlist na tela, quem fica marcado e o item dela na lista.
        let viewing = self.viewing_playlist();
        for (tab, label) in NAV {
            let icon = match tab {
                Tab::Home => NavIcon::Home,
                Tab::Search => NavIcon::Search,
                Tab::Liked => NavIcon::Heart,
                Tab::Playlists => NavIcon::List,
            };
            if nav_item(ui, label, icon, viewing.is_none() && self.tab == tab) {
                self.switch_tab(tab, &ctx);
            }
        }

        ui.add_space(8.0);
        let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(line.shrink2(vec2(12.0, 0.0)), 0.0, Color32::from_white_alpha(28));
        ui.add_space(12.0);
        if new_playlist_button(ui) {
            self.open_new_playlist(None);
        }
        ui.add_space(8.0);

        let mut list: Vec<Playlist> = self.library.playlists.iter().map(local_as_playlist).collect();
        if let (true, Some(account)) = (logged, &self.playlists) {
            list.extend(account.iter().cloned());
        }
        let failed = logged && self.playlists_failed;
        let loading = logged && self.playlists.is_none() && !failed;

        let mut picked = None;
        let mut retry = false;
        egui::ScrollArea::vertical().id_salt("sidebar-playlists").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for p in &list {
                let selected = viewing.as_deref() == Some(p.browse_id.as_str());
                if let Some(action) = entry(ui, p, selected) {
                    picked = Some(action);
                }
            }
            let hint = if failed {
                "Não carregou as playlists da conta."
            } else if loading {
                "Carregando as da sua conta..."
            } else if list.is_empty() {
                "Suas playlists aparecem aqui."
            } else {
                ""
            };
            if !hint.is_empty() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    ui.add(egui::Label::new(RichText::new(hint).size(12.5).color(DIM)).wrap());
                });
            }
            if failed {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    retry = pill_button(ui, "Tentar de novo", false).clicked();
                });
            }
        });
        if retry {
            self.retry_account(&ctx);
        }

        match picked {
            Some(Picked::Open(p)) => self.open_item(&ctx, p),
            Some(Picked::Play(p)) => self.play_playlist(&ctx, &p),
            None => {}
        }
    }

    /// `browse_id` da playlist na tela, ou da que esta sendo carregada para abrir.
    fn viewing_playlist(&self) -> Option<String> {
        self.opening.clone().or_else(|| self.open_playlist.as_ref().map(|(p, _)| p.browse_id.clone()))
    }

    /// Toca a playlist do comeco, sem sair da tela atual.
    fn play_playlist(&mut self, ctx: &egui::Context, p: &Playlist) {
        if let Some(id) = p.browse_id.strip_prefix(LOCAL_PREFIX) {
            let tracks = self.library.get(id).map(|p| p.tracks.clone()).unwrap_or_default();
            if tracks.is_empty() {
                self.set_info(ctx, "Essa playlist ainda está vazia.");
            } else {
                self.play_from(&tracks, 0, false, ctx);
            }
            return;
        }
        let id = p.browse_id.clone();
        self.play_wanted = Some(id.clone());
        self.loading = true;
        self.spawn(ctx, move |c| {
            let r = c.playlist(&id);
            Msg::PlayPlaylist(id, r)
        });
    }
}

/// Botao largo "+ Nova playlist".
fn new_playlist_button(ui: &mut egui::Ui) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
    let rect = rect.shrink2(vec2(8.0, 0.0));
    ui.painter().rect_filled(rect, 19.0, Color32::from_white_alpha(if resp.hovered() { 40 } else { 24 }));
    let label = ui.painter().layout_no_wrap("Nova playlist".to_string(), FontId::proportional(14.0), Color32::WHITE);
    let left = rect.center().x - (label.size().x + 22.0) / 2.0;
    let (c, stroke) = (pos2(left + 6.0, rect.center().y), Stroke::new(1.8, Color32::WHITE));
    ui.painter().line_segment([c + vec2(-6.0, 0.0), c + vec2(6.0, 0.0)], stroke);
    ui.painter().line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], stroke);
    ui.painter().galley(pos2(left + 22.0, rect.center().y - label.size().y / 2.0), label, Color32::WHITE);
    resp.clicked()
}

/// Uma playlist na lista: nome e linha de apoio; no hover, o botao redondo de tocar.
fn entry(ui: &mut egui::Ui, p: &Playlist, selected: bool) -> Option<Picked> {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ENTRY_H), Sense::click());
    if !ui.is_rect_visible(rect) {
        return None;
    }
    // Criado depois da linha, o botao fica por cima e recebe o clique no lugar dela.
    let play_rect = Rect::from_center_size(pos2(rect.right() - 24.0, rect.center().y), Vec2::splat(30.0));
    let play = ui.interact(play_rect, resp.id.with("play"), Sense::click());
    let hovered = ui.rect_contains_pointer(rect);
    if selected {
        ui.painter().rect_filled(rect, 10.0, Color32::from_white_alpha(26));
    } else if hovered {
        ui.painter().rect_filled(rect, 10.0, Color32::from_white_alpha(12));
    }

    let text_w = rect.width() - 14.0 - if hovered { 46.0 } else { 10.0 };
    paint_text(ui, pos2(rect.left() + 14.0, rect.top() + 8.0), &p.title, FontId::proportional(14.0), Color32::WHITE, text_w);
    paint_text(ui, pos2(rect.left() + 14.0, rect.top() + 28.0), &p.subtitle, FontId::proportional(12.0), DIM, text_w);

    if hovered {
        let c = play_rect.center();
        ui.painter().circle_filled(c, if play.hovered() { 15.0 } else { 14.0 }, Color32::WHITE);
        ui.painter().add(egui::Shape::convex_polygon(vec![c + vec2(-3.5, -6.0), c + vec2(-3.5, 6.0), c + vec2(6.5, 0.0)], Color32::BLACK, Stroke::NONE));
    }
    if play.clicked() {
        Some(Picked::Play(p.clone()))
    } else if resp.clicked() {
        Some(Picked::Open(p.clone()))
    } else {
        None
    }
}
