//! Settings search (SPEC 10): the header box filters every option of
//! `FIELDS` (label, help, JSON key), the keybinding actions and the theme
//! names. Results are grouped by page and stay editable in place; an empty
//! box shows the page that was open.

use crate::bindings::{Action, Keymap, Platform, format_combo_label};
use crate::ui::icons::Icon;
use crate::ui::layout::{Rect, rgba};
use crate::ui::state::{HitRegion, UiState, WidgetId};
use crate::ui::text::UiFont;

use super::Painter;
use super::fields::{FIELDS, FieldKind, SettingsPage, search};
use super::{SettingsState, keybindings, pages};

/// Height of the empty search results, in logical pixels.
const EMPTY_H: f32 = 200.0;

/// One result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchHit {
    /// Index in `FIELDS`.
    Field(usize),
    Action(Action),
    /// Index in the theme gallery.
    Theme(usize),
}

/// Results of one page, in page order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchGroup {
    pub page: SettingsPage,
    pub hits: Vec<SearchHit>,
}

/// Results of `query` grouped by page (pages without results left out).
/// `combo` is the shortcut label of an action on this OS.
pub fn search_groups(
    query: &str,
    combo: impl Fn(Action) -> String,
    theme_names: &[String],
) -> Vec<SearchGroup> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<(SettingsPage, SearchHit)> = search(query)
        .into_iter()
        .filter(|&i| !matches!(FIELDS[i].kind, FieldKind::Composite))
        .map(|i| (FIELDS[i].page, SearchHit::Field(i)))
        .collect();
    hits.extend(
        Action::ALL
            .into_iter()
            .filter(|&a| keybindings::matches(a, &combo(a), &q))
            .map(|a| (SettingsPage::Keybindings, SearchHit::Action(a))),
    );
    hits.extend(
        theme_names
            .iter()
            .enumerate()
            .filter(|(_, n)| n.to_lowercase().contains(&q))
            .map(|(i, _)| (SettingsPage::Themes, SearchHit::Theme(i))),
    );
    SettingsPage::ALL
        .into_iter()
        .filter_map(|page| {
            let hits: Vec<SearchHit> = hits
                .iter()
                .filter(|(p, _)| *p == page)
                .map(|(_, h)| *h)
                .collect();
            (!hits.is_empty()).then_some(SearchGroup { page, hits })
        })
        .collect()
}

/// Draws the results. Returns the height used.
#[allow(clippy::too_many_arguments)]
pub fn render(
    p: &mut Painter,
    ui: &UiState,
    hits: &mut Vec<HitRegion>,
    state: &mut SettingsState,
    x: f32,
    y0: f32,
    w: f32,
    clip: Rect,
) -> f32 {
    let theme = p.theme;
    let platform = Platform::current();
    let (keymap, _): (Keymap, _) = keybindings::keymap_of(&state.values, platform);
    let names: Vec<String> = state
        .themes
        .as_ref()
        .map(|cards| cards.iter().map(|c| c.theme.name.clone()).collect())
        .unwrap_or_default();
    let combo = |a: Action| {
        keymap.combo_of(a).map_or_else(
            || "Disabled".to_owned(),
            |c| format_combo_label(c, platform),
        )
    };
    let query = state.search.clone();
    let groups = search_groups(&query, combo, &names);
    let mut y = y0;
    if groups.is_empty() {
        let h = p.s(EMPTY_H);
        crate::ui::widgets::empty_state(
            p,
            Rect::new(x, y, w, h),
            Icon::Search,
            &format!("No settings match “{}”", query.trim()),
            "Try another word: a setting's name, its description or its JSON key.",
        );
        return h;
    }
    let active_theme = state
        .values
        .get("theme")
        .and_then(serde_json::Value::as_str)
        .unwrap_or(crate::config::DEFAULT_THEME)
        .to_owned();
    for group in groups {
        // Page header: a click opens the page (and clears the search).
        let t = p.text(group.page.title(), UiFont::Sans, 14.0, 600, None);
        let header = Rect::new(
            x - p.s(6.0),
            y - p.s(3.0),
            t.width + p.s(12.0),
            t.height + p.s(6.0),
        );
        let id = WidgetId::SettingsPage(group.page);
        if ui.hovered == Some(id) {
            let r = p.s(4.0);
            p.rect(header, rgba(theme.foreground, 0.06), None, r, clip);
        }
        p.emit(&t, x, y, rgba(theme.ui.accent, 1.0), clip);
        hits.push(HitRegion {
            id,
            rect: header,
            cursor: winit::window::CursorIcon::Pointer,
            tooltip: None,
            enabled: true,
        });
        y += t.height + p.s(12.0);
        let gap = p.s(18.0);
        let mut themes = Vec::new();
        let mut any_action = false;
        for hit in &group.hits {
            match *hit {
                SearchHit::Field(i) => {
                    y += pages::render_field(
                        p, ui, hits, state, i as u16, &FIELDS[i], x, y, w, clip,
                    ) + gap;
                }
                SearchHit::Action(_) => any_action = true,
                SearchHit::Theme(i) => themes.push(i),
            }
        }
        if any_action {
            y += keybindings::render_rows(p, ui, hits, state, &keymap, &query, x, y, w, clip)
                + p.s(8.0);
        }
        let row_h = p.s(32.0);
        for i in themes {
            let row = Rect::new(x, y, w.min(p.s(420.0)), row_h);
            let id = WidgetId::ThemeCard(i);
            if ui.hovered == Some(id) {
                let r = p.s(6.0);
                p.rect(row, rgba(theme.foreground, 0.05), None, r, clip);
            }
            let active = names[i].eq_ignore_ascii_case(&active_theme);
            let label = if active {
                format!("{} · active", names[i])
            } else {
                format!("{} · click to apply", names[i])
            };
            let t = p.text(&label, UiFont::Sans, 13.0, 500, Some(row.w - p.s(16.0)));
            let color = if active {
                rgba(theme.ui.accent, 1.0)
            } else {
                rgba(theme.foreground, 1.0)
            };
            p.emit(
                &t,
                row.x + p.s(8.0),
                row.y + ((row_h - t.height) * 0.5).floor(),
                color,
                clip,
            );
            hits.push(HitRegion {
                id,
                rect: row,
                cursor: winit::window::CursorIcon::Pointer,
                tooltip: None,
                enabled: true,
            });
            y += row_h + p.s(4.0);
        }
        y += p.s(14.0);
    }
    y - y0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn none(_: Action) -> String {
        String::new()
    }

    #[test]
    fn size_groups_fields_by_page_in_page_order() {
        let groups = search_groups("size", none, &[]);
        let pages: Vec<SettingsPage> = groups.iter().map(|g| g.page).collect();
        assert_eq!(pages[0], SettingsPage::Appearance);
        let font_size = FIELDS.iter().position(|f| f.path == "font.size").unwrap();
        assert!(groups[0].hits.contains(&SearchHit::Field(font_size)));
        // Every group is a distinct page, in the order of the category list.
        let order = |p: SettingsPage| SettingsPage::ALL.iter().position(|&q| q == p).unwrap();
        assert!(
            pages.windows(2).all(|w| order(w[0]) < order(w[1])),
            "{pages:?}"
        );
        // Every matching field is listed once, under its own page.
        let total: usize = groups.iter().map(|g| g.hits.len()).sum();
        assert_eq!(total, search("size").len());
        for g in &groups {
            for h in &g.hits {
                if let SearchHit::Field(i) = h {
                    assert_eq!(FIELDS[*i].page, g.page);
                }
            }
        }
    }

    #[test]
    fn actions_and_themes_are_found_too() {
        let themes = vec!["xlr8 Dark".to_owned(), "Solarized".to_owned()];
        let groups = search_groups("dark", none, &themes);
        assert_eq!(
            groups.last().unwrap(),
            &SearchGroup {
                page: SettingsPage::Themes,
                hits: vec![SearchHit::Theme(0)]
            }
        );
        let groups = search_groups("new tab", none, &themes);
        assert!(groups.iter().any(|g| g.page == SettingsPage::Keybindings
            && g.hits.contains(&SearchHit::Action(Action::NewTab))));
        // A combination matches its action.
        let groups = search_groups(
            "ctrl+,",
            |a| {
                if a == Action::OpenSettings {
                    "Ctrl+,".into()
                } else {
                    String::new()
                }
            },
            &[],
        );
        assert!(
            groups
                .iter()
                .any(|g| g.hits.contains(&SearchHit::Action(Action::OpenSettings)))
        );
        assert!(search_groups("  ", none, &themes).is_empty());
    }
}
