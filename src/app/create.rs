//! Tela "Nova playlist": prévia da capa ao vivo à esquerda; nome, descrição, destino e
//! privacidade à direita. Em janelas estreitas vira uma coluna só.

use super::cover::{Colors, PALETTES, paint_art, paint_gradient, palette};
use super::playlists::Dialog;
use super::widgets::{Field, footer, header, modal, section, submitted, text_field};
use super::*;
use crate::ytm::Privacy;

const TITLE_MAX: usize = 150;
const DESCRIPTION_MAX: usize = 300;
const TWO_COLUMNS_AT: f32 = 760.0;
const SWATCH: f32 = 36.0;
/// Capa neutra da prévia quando a playlist vai para a conta (quem gera a capa é o YouTube).
const ACCOUNT_COLORS: Colors = (Color32::from_rgb(0x8f, 0x0d, 0x18), Color32::from_rgb(0x24, 0x0b, 0x10));

/// O que está sendo preenchido na tela.
pub(super) struct Draft {
    name: String,
    description: String,
    /// true = criar na conta do YouTube Music; false = neste computador.
    account: bool,
    privacy: Privacy,
    cover: u8,
    /// Música que já entra na playlist (quando se vem de "Salvar na playlist").
    track: Option<Track>,
    focus_name: bool,
}

impl App {
    pub(super) fn open_new_playlist(&mut self, track: Option<Track>) {
        // Cada playlist nova sugere uma cor diferente da anterior.
        let cover = (self.library.playlists.len() % PALETTES.len()) as u8;
        self.dialog = Some(Dialog::NewPlaylist(Box::new(Draft {
            name: String::new(),
            description: String::new(),
            account: false,
            privacy: Privacy::default(),
            cover,
            track,
            focus_name: true,
        })));
    }

    /// Devolve true quando a tela deve fechar.
    pub(super) fn new_playlist_dialog(&mut self, ctx: &egui::Context, draft: &mut Draft) -> bool {
        let logged = self.client.is_logged_in();
        draft.account &= logged;
        let two_columns = ctx.content_rect().width() >= TWO_COLUMNS_AT;
        let (mut confirm, mut cancel) = (false, false);

        let dismissed = modal(ctx, "new-playlist", if two_columns { 660.0 } else { 380.0 }, |ui| {
            let sub = match &draft.track {
                Some(t) => tr!("create.starts_with", title = t.title),
                None => tr!("create.intro").to_string(),
            };
            cancel |= header(ui, tr!("playlists.new"), &sub);
            ui.add_space(20.0);

            if two_columns {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 24.0;
                    ui.allocate_ui_with_layout(vec2(220.0, 0.0), Layout::top_down(Align::Center), |ui| {
                        ui.set_width(220.0);
                        cover_art(ui, draft, 220.0);
                        ui.add_space(14.0);
                        cover_details(ui, draft);
                    });
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.x = 8.0;
                        confirm |= form(ui, draft, logged);
                    });
                });
            } else {
                // Coluna unica: capa compacta ao lado do nome, para os botoes caberem na tela.
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    cover_art(ui, draft, 92.0);
                    ui.vertical(|ui| cover_details(ui, draft));
                });
                ui.add_space(16.0);
                confirm |= form(ui, draft, logged);
            }

            ui.add_space(22.0);
            let ready = !draft.name.trim().is_empty();
            let (ok, back) = footer(ui, tr!("create.submit"), ready, Color32::WHITE, Color32::BLACK);
            confirm = (confirm || ok) && ready;
            cancel |= back;
        });

        if confirm {
            self.create_from_draft(draft, ctx);
        }
        confirm || cancel || dismissed
    }

    fn create_from_draft(&mut self, draft: &Draft, ctx: &egui::Context) {
        let title = draft.name.trim().to_string();
        let description = draft.description.trim().to_string();
        if draft.account {
            let privacy = draft.privacy;
            let videos: Vec<String> = draft.track.iter().map(|t| t.video_id.clone()).collect();
            self.set_info(ctx, tr!("create.creating"));
            self.spawn(ctx, move |c| {
                let r = c.create_playlist(&title, &description, privacy, &videos);
                Msg::Created(title, r)
            });
            return;
        }
        let id = self.library.create(&title);
        self.library.set_details(&id, &description, Some(draft.cover));
        if let Some(track) = &draft.track {
            self.library.add_track(&id, track);
        }
        self.set_info(ctx, &tr!("create.created", title = title));
        self.save_library();
        // Criada vazia: ja abre, para o usuario ver onde ela foi parar.
        if draft.track.is_none() {
            self.open_local(&id);
        }
    }
}

/// Prévia ao vivo da capa, com um brilho na cor dela.
fn cover_art(ui: &mut egui::Ui, draft: &Draft, size: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    let colors = if draft.account { ACCOUNT_COLORS } else { palette(draft.cover) };
    for (grow, alpha) in [(10.0, 0.05), (6.0, 0.08), (3.0, 0.12)] {
        ui.painter().rect_filled(rect.expand(grow).translate(vec2(0.0, 4.0)), 18.0 + grow, colors.0.gamma_multiply(alpha));
    }
    paint_art(ui.painter(), rect, 16.0, colors);
}

/// Nome ao vivo e (para playlists locais) a escolha de cor.
fn cover_details(ui: &mut egui::Ui, draft: &mut Draft) {

    let name = draft.name.trim();
    let (name, color) = if name.is_empty() { (tr!("create.placeholder_name"), Color32::from_gray(120)) } else { (name, Color32::WHITE) };
    ui.add(egui::Label::new(RichText::new(name).size(17.0).strong().color(color)).truncate());
    let n = usize::from(draft.track.is_some());
    let place = if draft.account { "YouTube Music" } else { "Local" };
    ui.label(RichText::new(format!("{place} • {}", song_count(n))).size(12.5).color(DIM));
    ui.add_space(6.0);

    if draft.account {
        ui.add(egui::Label::new(RichText::new(tr!("create.account_cover")).size(12.0).color(DIM)).wrap());
        return;
    }
    let (row, _) = ui.allocate_exact_size(vec2(SWATCH * PALETTES.len() as f32, SWATCH), Sense::hover());
    for (i, colors) in PALETTES.into_iter().enumerate() {
        let cell = Rect::from_min_size(row.min + vec2(SWATCH * i as f32, 0.0), Vec2::splat(SWATCH));
        let resp = ui.interact(cell, ui.scope_id().with(("swatch", i)), Sense::click());
        let selected = draft.cover as usize == i;
        let radius = if selected || resp.hovered() { 12.0 } else { 11.0 };
        paint_gradient(ui.painter(), Rect::from_center_size(cell.center(), Vec2::splat(radius * 2.0)), radius, colors);
        if selected {
            ui.painter().circle_stroke(cell.center(), 16.0, Stroke::new(2.0, Color32::WHITE));
        }
        if resp.clicked() {
            draft.cover = i as u8;
        }
    }
}

/// Campos do formulário. Devolve true se o usuário apertou Enter no nome.
fn form(ui: &mut egui::Ui, draft: &mut Draft, logged: bool) -> bool {
    let accent = if draft.account { ACCENT } else { palette(draft.cover).1 };
    let name = text_field(ui, &mut draft.name, Field { label: tr!("playlists.field_title"), hint: tr!("create.name_hint"), limit: TITLE_MAX, rows: 1, accent });
    if std::mem::take(&mut draft.focus_name) {
        name.request_focus();
    }
    let enter = submitted(ui, &name);
    ui.add_space(4.0);
    text_field(ui, &mut draft.description, Field { label: tr!("create.description"), hint: tr!("create.description_hint"), limit: DESCRIPTION_MAX, rows: 2, accent });

    ui.add_space(12.0);
    section(ui, tr!("create.where"));
    ui.horizontal(|ui| {
        let w = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
        if destination(ui, w, false, tr!("create.this_pc"), tr!("create.no_account_needed"), !draft.account, true, accent) {
            draft.account = false;
        }
        let sub = if logged { tr!("create.in_your_account") } else { tr!("login.needed_title") };
        if destination(ui, w, true, "YouTube Music", sub, draft.account, logged, accent) {
            draft.account = true;
        }
    });

    if draft.account {
        ui.add_space(12.0);
        section(ui, tr!("create.privacy"));
        privacy_picker(ui, &mut draft.privacy);
        let about = match draft.privacy {
            Privacy::Private => tr!("create.private_desc"),
            Privacy::Unlisted => tr!("create.unlisted_desc"),
            Privacy::Public => tr!("create.public_desc"),
        };
        ui.label(RichText::new(about).size(12.0).color(DIM));
    }
    enter
}

/// Cartão de escolha do destino. Devolve true se clicado.
#[allow(clippy::too_many_arguments)]
fn destination(ui: &mut egui::Ui, w: f32, youtube: bool, title: &str, sub: &str, selected: bool, enabled: bool, accent: Color32) -> bool {
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 58.0), sense);
    let hot = enabled && resp.hovered();
    let fill = if selected { accent.gamma_multiply(0.16) } else { Color32::from_white_alpha(if hot { 18 } else { 8 }) };
    let border = if selected { accent } else { Color32::from_white_alpha(20) };
    ui.painter().rect_filled(rect, 12.0, fill);
    ui.painter().rect_stroke(rect, 12.0, Stroke::new(1.5, border), egui::StrokeKind::Inside);

    let ink = if enabled { Color32::WHITE } else { Color32::from_gray(110) };
    let c = pos2(rect.left() + 24.0, rect.center().y);
    let p = ui.painter();
    if youtube {
        p.circle_filled(c, 11.0, if enabled { YT_RED } else { Color32::from_gray(70) });
        p.add(egui::Shape::convex_polygon(vec![c + vec2(-3.0, -4.5), c + vec2(-3.0, 4.5), c + vec2(5.0, 0.0)], Color32::WHITE, Stroke::NONE));
    } else {
        // Monitor com pezinho.
        let screen = Rect::from_center_size(c + vec2(0.0, -2.0), vec2(21.0, 14.0));
        p.rect_stroke(screen, 2.5, Stroke::new(1.7, ink), egui::StrokeKind::Inside);
        p.line_segment([c + vec2(0.0, 5.0), c + vec2(0.0, 9.0)], Stroke::new(1.7, ink));
        p.line_segment([c + vec2(-5.5, 9.5), c + vec2(5.5, 9.5)], Stroke::new(1.7, ink));
    }
    let text_w = rect.width() - 52.0;
    paint_text(ui, pos2(rect.left() + 44.0, rect.top() + 11.0), title, FontId::proportional(14.0), ink, text_w);
    paint_text(ui, pos2(rect.left() + 44.0, rect.top() + 31.0), sub, FontId::proportional(11.5), DIM, text_w);
    resp.clicked()
}

/// Controle segmentado: Privada | Não listada | Pública.
fn privacy_picker(ui: &mut egui::Ui, privacy: &mut Privacy) {
    const OPTIONS: [(Privacy, &str); 3] = [(Privacy::Private, "create.private"), (Privacy::Unlisted, "create.unlisted"), (Privacy::Public, "create.public")];
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::hover());
    ui.painter().rect_filled(rect, 19.0, Color32::from_white_alpha(10));
    let w = (rect.width() - 8.0) / OPTIONS.len() as f32;
    for (i, (value, label)) in OPTIONS.into_iter().enumerate() {
        let cell = Rect::from_min_size(rect.min + vec2(4.0 + w * i as f32, 4.0), vec2(w, 30.0));
        let resp = ui.interact(cell, ui.scope_id().with(("privacy", i)), Sense::click());
        let selected = *privacy == value;
        if selected {
            ui.painter().rect_filled(cell, 15.0, Color32::WHITE);
        } else if resp.hovered() {
            ui.painter().rect_filled(cell, 15.0, Color32::from_white_alpha(18));
        }
        let color = if selected { Color32::BLACK } else { Color32::from_gray(220) };
        ui.painter().text(cell.center(), Align2::CENTER_CENTER, tr!(label), FontId::proportional(13.0), color);
        if resp.clicked() {
            *privacy = value;
        }
    }
}
