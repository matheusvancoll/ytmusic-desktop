//! Curtidas e playlists: curtir na conta, playlists locais (arquivo no PC) e adicionar
//! faixas a playlists da conta do YouTube Music.

use super::cover::cover_thumb;
use super::widgets::{Field, footer, header, modal, section, submitted, text_field};
use super::*;
use crate::library::LocalPlaylist;

/// Janelas modais da aba Playlists e do menu ⋯ das faixas.
pub(super) enum Dialog {
    /// Escolher onde guardar `track` (local ou da conta), ou criar uma playlist nova com ela.
    AddTo { track: Track },
    NewPlaylist(Box<create::Draft>),
    Rename { id: String, name: String, focus: bool },
    ConfirmDelete { id: String },
}

/// Uma playlist local na forma que a UI usa para as da conta (`browse_id` com prefixo `local:`).
pub(super) fn local_as_playlist(p: &LocalPlaylist) -> Playlist {
    Playlist {
        browse_id: format!("{LOCAL_PREFIX}{}", p.id),
        title: p.name.clone(),
        subtitle: format!("Local • {}", song_count(p.tracks.len())),
        // Cor escolhida na criacao; sem ela, a capa da primeira musica.
        thumb: match p.cover {
            Some(n) => cover_thumb(n),
            None => p.tracks.iter().map(|t| t.thumb.clone()).find(|t| !t.is_empty()).unwrap_or_else(|| cover_thumb(0)),
        },
    }
}

/// So as playlists que o usuario criou aceitam faixas novas (`PL...`); mixes e
/// "Músicas curtidas" (que tem o proprio botao de curtir) ficam de fora.
fn editable_account_playlist(p: &Playlist) -> bool {
    p.browse_id.starts_with("VLPL")
}

/// A playlist aceita receber faixas (arrastadas ou pelo menu): locais e as suas da conta.
pub(super) fn accepts_tracks(p: &Playlist) -> bool {
    p.browse_id.starts_with(LOCAL_PREFIX) || editable_account_playlist(p)
}

impl App {
    // ------------------------------------------------------------------ curtidas

    /// Curtir/descurtir na conta. Atualiza a tela na hora e desfaz se a API recusar.
    pub(super) fn toggle_like(&mut self, track: &Track, ctx: &egui::Context) {
        if !self.client.is_logged_in() {
            self.notice = Some(tr!("liked.need_login").into());
            return;
        }
        let liked = !self.liked_ids.contains(&track.video_id);
        if liked {
            self.liked_ids.insert(track.video_id.clone());
            if let Some(list) = &mut self.liked {
                if !list.iter().any(|t| t.video_id == track.video_id) {
                    list.insert(0, track.clone());
                }
            }
        } else {
            self.liked_ids.remove(&track.video_id);
            if let Some(list) = &mut self.liked {
                list.retain(|t| t.video_id != track.video_id);
            }
        }
        let id = track.video_id.clone();
        self.spawn(ctx, move |c| {
            let r = c.set_liked(&id, liked);
            Msg::LikeDone(id, liked, r)
        });
    }

    // ------------------------------------------------------- playlists locais

    pub(super) fn save_library(&mut self) {
        if let Err(e) = self.library.save() {
            self.notice = Some(e);
        }
    }

    pub(super) fn open_local(&mut self, id: &str) {
        self.opening = None;
        self.show_local(id);
    }

    fn show_local(&mut self, id: &str) {
        self.open_playlist = self.library.get(id).map(|p| (local_as_playlist(p), p.tracks.clone()));
    }

    /// Reabre a playlist local que esta na tela, se houver (depois de mudar o arquivo).
    fn refresh_open_local(&mut self) {
        let id = self.open_playlist.as_ref().and_then(|(p, _)| p.browse_id.strip_prefix(LOCAL_PREFIX)).map(str::to_string);
        if let Some(id) = id {
            self.show_local(&id);
        }
    }

    pub(super) fn remove_from_open_local(&mut self, video_id: &str) {
        let id = self.open_playlist.as_ref().and_then(|(p, _)| p.browse_id.strip_prefix(LOCAL_PREFIX)).map(str::to_string);
        if let Some(id) = id {
            self.library.remove_track(&id, video_id);
            self.save_library();
            self.refresh_open_local();
        }
    }

    /// Poe a faixa na playlist `p`, local ou da conta.
    pub(super) fn add_to(&mut self, p: &Playlist, track: &Track, ctx: &egui::Context) {
        match p.browse_id.strip_prefix(LOCAL_PREFIX) {
            Some(id) => self.add_to_local(id, track, ctx),
            None => self.add_to_account(p, track, ctx),
        }
    }

    fn add_to_local(&mut self, id: &str, track: &Track, ctx: &egui::Context) {
        let name = self.library.get(id).map(|p| p.name.clone()).unwrap_or_default();
        if self.library.add_track(id, track) {
            self.save_library();
            self.refresh_open_local();
            self.set_info(ctx, &tr!("playlists.added", title = name));
        } else {
            self.set_info(ctx, &tr!("playlists.already_in", title = name));
        }
    }

    fn add_to_account(&mut self, p: &Playlist, track: &Track, ctx: &egui::Context) {
        let playlist_id = p.browse_id.strip_prefix("VL").unwrap_or(&p.browse_id).to_string();
        let (target, video_id) = (p.clone(), track.video_id.clone());
        self.spawn(ctx, move |c| {
            let r = c.add_to_playlist(&playlist_id, &video_id);
            Msg::Added(target, r)
        });
    }

    pub(super) fn open_add_to(&mut self, track: Track, ctx: &egui::Context) {
        self.playlists_failed = false;
        self.ensure_playlists(ctx);
        self.dialog = Some(Dialog::AddTo { track });
    }

    // ------------------------------------------------------------ aba Playlists

    pub(super) fn playlists_tab(&mut self, ui: &mut egui::Ui, wide: bool) {
        let logged = self.client.is_logged_in();
        let mut list: Vec<Playlist> = self.library.playlists.iter().map(local_as_playlist).collect();
        let account_loaded = matches!((logged, &self.playlists), (true, Some(_)));
        if let (true, Some(account)) = (logged, &self.playlists) {
            list.extend(account.iter().cloned());
        }

        let sub = match (logged, account_loaded) {
            (true, true) => tr!("playlists.total", n = list.len()),
            (true, false) if self.playlists_failed => tr!("playlists.account_failed").to_string(),
            (true, false) => tr!("playlists.account_loading").to_string(),
            (false, _) => tr!("playlists.on_this_pc", n = list.len()),
        };
        page_header(ui, tr!("playlists.title"), &sub, wide, false);
        ui.horizontal(|ui| {
            if pill_button(ui, &format!("+  {}", tr!("playlists.new")), false).clicked() {
                self.open_new_playlist(None);
            }
            if logged && self.playlists_failed && pill_button(ui, tr!("common.try_again"), false).clicked() {
                self.retry_account(&ui.ctx().clone());
            }
            if !logged {
                ui.label(RichText::new(tr!("playlists.connect_to_see")).color(DIM));
            }
        });
        ui.add_space(12.0);

        if list.is_empty() {
            empty_state(ui, tr!("playlists.empty_title"), tr!("playlists.empty_body"));
        } else {
            self.playlist_grid(ui, &list);
        }
    }

    // ------------------------------------------------------------------ dialogs

    pub(super) fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return };
        let close = match &mut dialog {
            Dialog::AddTo { track } => self.add_to_dialog(ctx, track),
            Dialog::NewPlaylist(draft) => self.new_playlist_dialog(ctx, draft),
            Dialog::Rename { id, name, focus } => self.rename_dialog(ctx, id, name, focus),
            Dialog::ConfirmDelete { id } => self.delete_dialog(ctx, id),
        };
        // Se algum botao abriu outro dialogo, ele vence.
        if !close && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    fn rename_dialog(&mut self, ctx: &egui::Context, id: &str, name: &mut String, focus: &mut bool) -> bool {
        let (mut confirm, mut cancel) = (false, false);
        let dismissed = modal(ctx, "rename", 400.0, |ui| {
            cancel |= header(ui, tr!("playlists.rename_title"), "");
            ui.add_space(16.0);
            let field = text_field(ui, name, Field { label: tr!("playlists.field_title"), hint: tr!("playlists.new_name"), limit: 150, rows: 1, accent: ACCENT });
            // Foco so na abertura: pedi-lo de novo apagaria o "perdeu o foco" do Enter.
            if std::mem::take(focus) {
                field.request_focus();
            }
            let enter = submitted(ui, &field);
            ui.add_space(20.0);
            let ready = !name.trim().is_empty();
            let (ok, back) = footer(ui, tr!("common.save"), ready, Color32::WHITE, Color32::BLACK);
            confirm = (ok || enter) && ready;
            cancel |= back;
        });
        if confirm {
            self.library.rename(id, name);
            self.save_library();
            self.refresh_open_local();
        }
        confirm || cancel || dismissed
    }

    fn delete_dialog(&mut self, ctx: &egui::Context, id: &str) -> bool {
        let name = self.library.get(id).map(|p| p.name.clone()).unwrap_or_default();
        let (mut confirm, mut cancel) = (false, false);
        let dismissed = modal(ctx, "delete", 400.0, |ui| {
            cancel |= header(ui, tr!("playlists.delete_title"), "");
            ui.add_space(8.0);
            let text = tr!("playlists.delete_body", title = name);
            ui.add(egui::Label::new(RichText::new(text).color(DIM)).wrap());
            ui.add_space(20.0);
            let (ok, back) = footer(ui, tr!("common.delete"), true, YT_RED, Color32::WHITE);
            confirm = ok;
            cancel |= back;
        });
        if confirm {
            self.library.delete(id);
            self.save_library();
            self.open_playlist = None;
        }
        confirm || cancel || dismissed
    }

    fn add_to_dialog(&mut self, ctx: &egui::Context, track: &Track) -> bool {
        let logged = self.client.is_logged_in();
        let locals: Vec<(String, Playlist, bool)> = self
            .library
            .playlists
            .iter()
            .map(|p| (p.id.clone(), local_as_playlist(p), p.tracks.iter().any(|t| t.video_id == track.video_id)))
            .collect();
        let failed = self.playlists_failed;
        let account: Option<Vec<Playlist>> = self.playlists.as_ref().map(|l| l.iter().filter(|p| editable_account_playlist(p)).cloned().collect());
        let mut to_local: Option<String> = None;
        let mut to_account: Option<Playlist> = None;
        let (mut create, mut cancel) = (false, false);

        let dismissed = modal(ctx, "add-to", 420.0, |ui| {
            cancel |= header(ui, tr!("playlists.save_to"), &format!("{} • {}", track.title, track.artists));
            ui.add_space(14.0);
            create = playlist_choice(ui, None, tr!("playlists.new"), tr!("playlists.create_with_song"), false);
            egui::ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show(ui, |ui| {
                if !locals.is_empty() {
                    ui.add_space(10.0);
                    section(ui, tr!("playlists.section_local"));
                    for (id, p, has) in &locals {
                        let sub = if *has { tr!("playlists.song_already_here") } else { p.subtitle.as_str() };
                        if playlist_choice(ui, Some(&p.thumb), &p.title, sub, *has) {
                            to_local = Some(id.clone());
                        }
                    }
                }
                if logged {
                    ui.add_space(10.0);
                    section(ui, tr!("playlists.section_account"));
                    match &account {
                        None => {
                            let text = if failed { tr!("playlists.cannot_load_now") } else { tr!("common.loading") };
                            ui.label(RichText::new(text).color(DIM));
                        }
                        Some(list) if list.is_empty() => {
                            ui.label(RichText::new(tr!("playlists.none_of_yours")).color(DIM));
                        }
                        Some(list) => {
                            for p in list {
                                if playlist_choice(ui, Some(&p.thumb), &p.title, &p.subtitle, false) {
                                    to_account = Some(p.clone());
                                }
                            }
                        }
                    }
                }
            });
        });

        if create {
            self.open_new_playlist(Some(track.clone()));
            return true;
        }
        if let Some(id) = &to_local {
            self.add_to_local(id, track, ctx);
        }
        if let Some(p) = &to_account {
            self.add_to_account(p, track, ctx);
        }
        to_local.is_some() || to_account.is_some() || cancel || dismissed
    }
}

/// Linha de escolha: capa (ou "+" quando `thumb` e None), nome, apoio e ✓ se ja contem.
fn playlist_choice(ui: &mut egui::Ui, thumb: Option<&str>, title: &str, sub: &str, marked: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, 12.0, Color32::from_white_alpha(16));
    }
    let img = Rect::from_min_size(rect.min + vec2(6.0, 6.0), Vec2::splat(44.0));
    match thumb {
        Some(thumb) => paint_cover(ui, img, thumb, 8.0, 120),
        None => {
            ui.painter().rect_filled(img, 8.0, Color32::from_white_alpha(22));
            let (c, stroke) = (img.center(), Stroke::new(2.0, Color32::WHITE));
            ui.painter().line_segment([c + vec2(-8.0, 0.0), c + vec2(8.0, 0.0)], stroke);
            ui.painter().line_segment([c + vec2(0.0, -8.0), c + vec2(0.0, 8.0)], stroke);
        }
    }
    let text_w = rect.right() - img.right() - 52.0;
    paint_text(ui, pos2(img.right() + 12.0, rect.top() + 9.0), title, FontId::proportional(15.0), Color32::WHITE, text_w);
    paint_text(ui, pos2(img.right() + 12.0, rect.top() + 31.0), sub, FontId::proportional(12.5), DIM, text_w);
    if marked {
        let c = pos2(rect.right() - 22.0, rect.center().y);
        ui.painter().add(egui::Shape::line(vec![c + vec2(-6.0, 0.0), c + vec2(-1.5, 4.5), c + vec2(7.0, -5.0)], Stroke::new(2.2, ACCENT)));
    }
    resp.clicked()
}
