//! Page bodies of the settings screen (SPEC 10). Field pages are generated
//! from `FIELDS`; pages with their own editors (themes, profiles,
//! keybindings, config.json) are added by later steps.

use crate::ui::icons::Icon;
use crate::ui::layout::{Rect, rgba};
use crate::ui::state::{HitRegion, UiState, WidgetId};
use crate::ui::text::UiFont;

use super::controls::{self, ButtonStyle, ControlPart, part};
use super::fields::{FieldDesc, FieldKind, SettingsPage, fields_of};
use super::font_picker;
use super::interact::{dropdown_label, is_modified, slider_fraction, slider_text, value_at};
use super::json_page;
use super::keybindings;
use super::profiles;
use super::theme_editor;
use super::themes;
use super::transfer;
use super::{ConfirmTarget, PageContext, Painter, SettingsButton, SettingsState};
#[allow(unused_imports)]
use crate::ui::design::*;

/// Draws the body of `state.page` from `area.y` (only `x`, `y` and `w` are
/// used). Returns the height used.
pub fn render_page(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    state: &mut SettingsState,
    ctx: &PageContext,
    area: Rect,
    clip: Rect,
) -> f32 {
    let mut y = area.y;
    y += render_fields(p, ui, hits, state, state.page, area.x, y, area.w, clip);
    if state.page == SettingsPage::History {
        y += history_buttons(p, ui, hits, state, ctx, area.x, y, clip);
    }
    if state.page == SettingsPage::Files {
        y += detected_editors(p, ui, hits, ctx, area.x, y, area.w, clip);
    }
    if state.page == SettingsPage::ConfigJson {
        y += json_page::render(p, ui, hits, state, area.x, y, area.w, clip);
    }
    if state.page == SettingsPage::Advanced {
        y += transfer::render_advanced(p, ui, hits, state, area.x, y, area.w, clip);
    }
    if state.page == SettingsPage::Themes {
        y += if state.theme_editor.is_some() {
            theme_editor::render(p, ui, hits, state, area.x, y, area.w, clip)
        } else {
            themes::render(p, ui, hits, state, area.x, y, area.w, clip)
        };
    }
    if state.page == SettingsPage::Keybindings {
        y += keybindings::render(p, ui, hits, state, area.x, y, area.w, clip);
    }
    if state.page == SettingsPage::Profiles {
        y += profiles::render(p, ui, hits, state, ctx, area.x, y, area.w, clip);
    }
    y - area.y
}

/// Rows of every field of `page`. Returns the height used.
#[allow(clippy::too_many_arguments)]
fn render_fields(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    state: &mut SettingsState,
    page: SettingsPage,
    x: f32,
    y0: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let mut y = y0;
    let gap = p.s(SPACE[5]);
    for (i, field) in fields_of(page) {
        if matches!(field.kind, FieldKind::Composite) {
            continue;
        }
        y += render_field(p, ui, hits, state, i as u16, field, x, y, w, clip) + gap;
    }
    y - y0
}

/// One field row: label column, `↺` and its control. Returns its height.
#[allow(clippy::too_many_arguments)]
pub fn render_field(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    state: &mut SettingsState,
    id: u16,
    field: &FieldDesc,
    x: f32,
    y: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let theme = p.theme;
    let value = value_at(&state.values, field.path).clone();
    let modified =
        !matches!(field.kind, FieldKind::ReadOnly) && is_modified(&state.values, field.path);
    let reset = modified.then_some(part(id, ControlPart::Reset));
    let row = controls::draw_row(
        p,
        ui,
        hits,
        clip,
        x,
        y,
        w,
        field.label,
        field.help,
        field.path,
        reset,
    );
    let rect = row.control;
    let edit = state
        .edit
        .as_ref()
        .filter(|(e, _)| *e == WidgetId::SettingsField(id))
        .map(|(_, e)| e);
    let mut height = row.height;
    match field.kind {
        FieldKind::Bool => controls::draw_toggle(
            p,
            ui,
            hits,
            rect,
            value.as_bool().unwrap_or(false),
            WidgetId::SettingsField(id),
            clip,
        ),
        FieldKind::Int { .. } | FieldKind::Float { slider: false, .. } => controls::draw_number(
            p,
            ui,
            hits,
            rect,
            &controls::format_number(&value),
            edit,
            edit.is_some() && state.edit_error,
            id,
            clip,
        ),
        FieldKind::Float { slider: true, .. } => {
            let fraction = slider_fraction(state, id, &value);
            let text = slider_text(state, id, &value);
            let track = controls::draw_slider(p, ui, hits, rect, fraction, &text, id, clip);
            state.tracks.push((id, track));
        }
        FieldKind::Choice(_) | FieldKind::Theme | FieldKind::Profile | FieldKind::Editor => {
            let open = state.dropdown.as_ref().is_some_and(|(d, _)| d.owner == id);
            controls::draw_dropdown(
                p,
                ui,
                hits,
                rect,
                &dropdown_label(field.kind, &value),
                open,
                id,
                clip,
            );
            if matches!(field.kind, FieldKind::Theme) {
                let gy = rect.bottom() + p.s(SPACE[3]);
                let b = controls::draw_button(
                    p,
                    ui,
                    hits,
                    rect.x,
                    gy,
                    "Open theme gallery",
                    Some(Icon::ChevronRight),
                    ButtonStyle::Normal,
                    WidgetId::SettingsButton(SettingsButton::ThemeGallery),
                    clip,
                );
                height = height.max(b.bottom() - y);
            }
        }
        FieldKind::Text => controls::draw_text_field(
            p,
            hits,
            rect,
            value.as_str().unwrap_or_default(),
            edit,
            "",
            false,
            WidgetId::SettingsField(id),
            clip,
        ),
        FieldKind::FontFamily => {
            let open = state.font_picker.as_ref().is_some_and(|f| f.field == id);
            controls::draw_dropdown(
                p,
                ui,
                hits,
                rect,
                value.as_str().unwrap_or(font_picker::SYSTEM_DEFAULT),
                open,
                id,
                clip,
            );
        }
        FieldKind::OptText => controls::draw_text_field(
            p,
            hits,
            rect,
            value.as_str().unwrap_or_default(),
            edit,
            "System default",
            false,
            WidgetId::SettingsField(id),
            clip,
        ),
        FieldKind::ReadOnly => {
            let t = p.text(
                &controls::format_number(&value),
                UiFont::Mono,
                13.0,
                400,
                None,
            );
            p.emit(
                &t,
                rect.right() - t.width,
                rect.y + ((rect.h - t.height) * 0.5).floor(),
                rgba(theme.foreground, 0.85),
                clip,
            );
        }
        FieldKind::Composite => {}
    }
    height
}

/// The Files page's list of detected editors (name and path) and
/// `Rescan`. Returns the height used.
#[allow(clippy::too_many_arguments)]
fn detected_editors(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    ctx: &PageContext,
    x: f32,
    y0: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let t = *p.tokens();
    let mut y = y0;
    let title = p.styled("Detected editors", LABEL_STRONG, Some(w));
    p.emit(&title, x, y, p.fg(1.0), clip);
    y += title.height + p.s(SPACE[3]);
    let line = |p: &mut Painter, text: &str, style, color, y: &mut f32| {
        let shaped = p.styled(text, style, Some(w));
        p.emit(&shaped, x, *y, color, clip);
        *y += shaped.height;
    };
    if ctx.editors_scanning {
        line(
            p,
            "Detecting editors…",
            BODY,
            rgba(t.text_muted, 1.0),
            &mut y,
        );
    } else if ctx.editors.is_empty() {
        line(
            p,
            "No editor found: files open with the system default app. Choose \"Custom\" and set `external_editor.custom` in the config.json page.",
            BODY,
            rgba(t.text_muted, 1.0),
            &mut y,
        );
    } else {
        for editor in &ctx.editors {
            let fg = p.fg(1.0);
            line(p, &editor.name, BODY, fg, &mut y);
            let path = editor.program.display().to_string();
            line(p, &path, CAPTION, rgba(t.text_muted, 1.0), &mut y);
            y += p.s(SPACE[2]);
        }
    }
    y += p.s(SPACE[3]);
    let r = controls::draw_button(
        p,
        ui,
        hits,
        x,
        y,
        "Rescan",
        Some(Icon::RotateCcw),
        ButtonStyle::Normal,
        WidgetId::SettingsButton(SettingsButton::RescanEditors),
        clip,
    );
    r.bottom() - y0
}

/// History page buttons (SPEC 09 actions). Returns the height used.
#[allow(clippy::too_many_arguments)]
fn history_buttons(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    state: &SettingsState,
    ctx: &PageContext,
    x: f32,
    y: f32,
    clip: Rect,
) -> f32 {
    let gap = p.s(SPACE[3]);
    let pause_label = if ctx.history_paused {
        "Resume history"
    } else {
        "Pause history"
    };
    let armed = |t| state.confirm == Some(t);
    let buttons = [
        (
            pause_label,
            SettingsButton::PauseHistory,
            ButtonStyle::Normal,
        ),
        if armed(ConfirmTarget::ClearHistory) {
            (
                "Click again to clear",
                SettingsButton::ClearHistory,
                ButtonStyle::Danger,
            )
        } else {
            (
                "Clear history",
                SettingsButton::ClearHistory,
                ButtonStyle::Normal,
            )
        },
        if armed(ConfirmTarget::ResetStats) {
            (
                "Click again to reset",
                SettingsButton::ResetStats,
                ButtonStyle::Danger,
            )
        } else {
            (
                "Reset statistics",
                SettingsButton::ResetStats,
                ButtonStyle::Normal,
            )
        },
        (
            "Open statistics",
            SettingsButton::OpenStats,
            ButtonStyle::Normal,
        ),
    ];
    let mut bx = x;
    let mut h = 0.0f32;
    for (label, button, style) in buttons {
        let r = controls::draw_button(
            p,
            ui,
            hits,
            bx,
            y,
            label,
            None,
            style,
            WidgetId::SettingsButton(button),
            clip,
        );
        bx = r.right() + gap;
        h = h.max(r.h);
    }
    h
}
