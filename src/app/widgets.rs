//! Peças das janelas de playlist: cartão modal, cabeçalho, campo de texto e botões.

use super::*;

const CARD: Color32 = Color32::from_rgb(0x17, 0x17, 0x1b);

/// Cartão centralizado sobre a tela escurecida. Devolve true quando o usuário pede para
/// fechar (Esc ou clique fora).
pub(super) fn modal(ctx: &egui::Context, id: &str, width: f32, add: impl FnOnce(&mut egui::Ui)) -> bool {
    let screen = ctx.content_rect();
    let width = width.min(screen.width() - 72.0).max(240.0);
    let frame = egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, Color32::from_white_alpha(22)))
        .corner_radius(20.0)
        .inner_margin(Margin::same(24))
        .shadow(egui::Shadow { offset: [0, 18], blur: 56, spread: 0, color: Color32::from_black_alpha(170) });
    egui::Modal::new(egui::Id::unique(("modal", id)))
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(190))
        .show(ctx, |ui| {
            ui.set_width(width);
            // `min_scrolled_height`: sem ele, uma area flutuante nasce limitada a 400px e corta o cartao.
            let max_h = (screen.height() - 90.0).max(200.0);
            egui::ScrollArea::vertical().max_height(max_h).min_scrolled_height(max_h).auto_shrink([false, true]).show(ui, add);
        })
        .should_close()
}

/// Título, linha de apoio e o ✕. Devolve true se o ✕ foi clicado.
pub(super) fn header(ui: &mut egui::Ui, title: &str, sub: &str) -> bool {
    let mut close = false;
    ui.horizontal_top(|ui| {
        let text_w = (ui.available_width() - 44.0).max(60.0);
        ui.vertical(|ui| {
            ui.set_width(text_w);
            ui.add(egui::Label::new(RichText::new(title).size(24.0).strong().color(Color32::WHITE)).truncate());
            if !sub.is_empty() {
                ui.add(egui::Label::new(RichText::new(sub).color(DIM)).wrap());
            }
        });
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
        let c = rect.center();
        ui.painter().circle_filled(c, 16.0, Color32::from_white_alpha(if resp.hovered() { 34 } else { 14 }));
        let stroke = Stroke::new(1.6, Color32::from_gray(220));
        ui.painter().line_segment([c + vec2(-4.5, -4.5), c + vec2(4.5, 4.5)], stroke);
        ui.painter().line_segment([c + vec2(-4.5, 4.5), c + vec2(4.5, -4.5)], stroke);
        close = resp.clicked();
    });
    close
}

pub(super) struct Field<'a> {
    pub label: &'a str,
    pub hint: &'a str,
    pub limit: usize,
    /// 1 = linha única.
    pub rows: usize,
    /// Cor da borda e do rótulo quando o campo está em foco.
    pub accent: Color32,
}

/// Campo preenchido com rótulo e contador de caracteres.
pub(super) fn text_field(ui: &mut egui::Ui, text: &mut String, f: Field) -> egui::Response {
    let id = ui.make_persistent_id(("field", f.label));
    let focused = ui.memory(|m| m.has_focus(id));
    let (fill, border, label_color) = if focused {
        (Color32::from_white_alpha(14), f.accent, f.accent)
    } else {
        (Color32::from_white_alpha(9), Color32::from_white_alpha(20), DIM)
    };
    egui::Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.5, border))
        .corner_radius(12.0)
        .inner_margin(Margin::symmetric(14, 9))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(f.label).size(12.0).strong().color(label_color));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{}/{}", text.chars().count(), f.limit)).size(11.0).color(Color32::from_gray(110)));
                });
            });
            let edit = if f.rows > 1 { egui::TextEdit::multiline(text).desired_rows(f.rows) } else { egui::TextEdit::singleline(text) };
            ui.add(
                edit.id(id)
                    .frame(egui::Frame::NONE)
                    .margin(Margin::ZERO)
                    .char_limit(f.limit)
                    .hint_text(f.hint)
                    .font(FontId::proportional(if f.rows > 1 { 14.0 } else { 17.0 }))
                    .desired_width(f32::INFINITY),
            )
        })
        .inner
}

/// Rótulo pequeno de seção.
pub(super) fn section(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(11.5).strong().color(Color32::from_gray(140)));
    ui.add_space(2.0);
}

/// Rodapé alinhado à direita: [Cancelar] [ação]. Devolve (confirmou, cancelou).
pub(super) fn footer(ui: &mut egui::Ui, action: &str, enabled: bool, fill: Color32, text: Color32) -> (bool, bool) {
    let (mut ok, mut cancel) = (false, false);
    ui.allocate_ui_with_layout(vec2(ui.available_width(), 40.0), Layout::right_to_left(Align::Center), |ui| {
        let main = egui::Button::new(RichText::new(action).color(text).strong().size(14.5)).fill(fill).corner_radius(20.0).min_size(vec2(130.0, 40.0));
        ok = ui.add_enabled(enabled, main).clicked();
        let back = egui::Button::new(RichText::new(tr!("common.cancel")).strong().size(14.5)).fill(Color32::TRANSPARENT).corner_radius(20.0).min_size(vec2(100.0, 40.0));
        cancel = ui.add(back).clicked();
    });
    (ok, cancel)
}

/// Enter apertado num campo de linha única.
pub(super) fn submitted(ui: &egui::Ui, resp: &egui::Response) -> bool {
    resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))
}
