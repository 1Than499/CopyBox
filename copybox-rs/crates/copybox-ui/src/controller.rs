use copybox_core::i18n::{tr, tr_fmt1};

use crate::state::{AppState, UiAction};

/// Side-effect flags returned by `try_dispatch_pure_action` so platform hosts
/// (`Win32Host`, future `X11Host` / `WaylandHost`) execute OS-level follow-ups cleanly.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PureActionOutcome {
    pub handled: bool,
    pub save_settings: bool,
    pub play_pop_cue: bool,
    pub cancel_hover_preview: bool,
    pub refresh_persistent_queue_hud: bool,
}

impl PureActionOutcome {
    #[inline]
    fn handled() -> Self {
        Self {
            handled: true,
            ..Self::default()
        }
    }
}

/// Executes platform-independent `UiAction` branches directly against `AppState`,
/// returning `PureActionOutcome { handled: false, .. }` for actions requiring OS/window host APIs.
pub fn try_dispatch_pure_action(state: &mut AppState, action: &UiAction) -> PureActionOutcome {
    let lang = state.lang().to_string();
    match action {
        UiAction::ClearSearch => {
            state.search_input.clear();
            state.list_scroll_y = 0.0;
            if state.settings_mgr.settings.link_clipboard_and_snippets_search {
                state.snippet_search_input.clear();
                state.snippet_scroll_y = 0.0;
                state.linked_snippet_hits.clear();
                state.linked_clipboard_hits.clear();
            }
            state.refresh_cards();
            PureActionOutcome::handled()
        }
        UiAction::DeleteCustomTag(tag) => {
            let _ = state.db.delete_custom_tag(tag);
            if state.active_category == format!("tag:{tag}") {
                state.active_category = "all".to_string();
            }
            state.reload_all();
            PureActionOutcome::handled()
        }
        UiAction::ToggleCompactListMode => {
            let next = state.settings_mgr.settings.next_card_density();
            state.settings_mgr.settings.set_card_density(next);
            if next != "SingleLine" {
                state.last_card_density = next;
            }
            state.bump_cards_version();
            state.list_scroll_y = 0.0;
            let lbl_key = match next {
                "Compact" => "CardDensityCompact",
                "SingleLine" => "CardDensitySingleLine",
                _ => "CardDensityComfortable",
            };
            state.set_toast(tr_fmt1(&lang, "ToastCardDensityFmt", tr(&lang, lbl_key)));
            PureActionOutcome {
                handled: true,
                save_settings: true,
                play_pop_cue: true,
                cancel_hover_preview: true,
                refresh_persistent_queue_hud: false,
            }
        }
        UiAction::SetCardDensity(density) => {
            if !density.eq_ignore_ascii_case("SingleLine") {
                state.last_card_density = if density.eq_ignore_ascii_case("Compact") {
                    "Compact"
                } else {
                    "Comfortable"
                };
            }
            state.settings_mgr.settings.set_card_density(density);
            state.bump_cards_version();
            state.list_scroll_y = 0.0;
            PureActionOutcome {
                handled: true,
                save_settings: true,
                play_pop_cue: true,
                cancel_hover_preview: true,
                refresh_persistent_queue_hud: false,
            }
        }
        UiAction::SetCardSourceDisplayMode(mode) => {
            state
                .settings_mgr
                .settings
                .set_card_source_display_mode(mode);
            state.bump_cards_version();
            let key = if state.settings_mgr.settings.is_card_source_icon_mode() {
                "ToastCardSourceIcon"
            } else {
                "ToastCardSourceText"
            };
            state.set_toast(tr(&lang, key));
            PureActionOutcome {
                handled: true,
                save_settings: true,
                play_pop_cue: true,
                cancel_hover_preview: false,
                refresh_persistent_queue_hud: false,
            }
        }
        UiAction::ClearScratchpad => {
            state.scratchpad_input.clear();
            state.settings_mgr.settings.scratchpad_content.clear();
            PureActionOutcome {
                handled: true,
                save_settings: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::ToggleMultiSelectMode => {
            if state.multi_select_mode || !state.selected_card_ids.is_empty() {
                state.clear_multi_select();
            } else {
                state.multi_select_mode = true;
            }
            PureActionOutcome::handled()
        }
        UiAction::ToggleCardMultiSelect(idx) => {
            state.toggle_multi_select_card(*idx);
            PureActionOutcome::handled()
        }
        UiAction::MultiToggleSelectAll => {
            state.toggle_select_all_visible_cards();
            PureActionOutcome::handled()
        }
        UiAction::MultiAddToQueue => {
            let items = state.selected_multi_items();
            let added = items.len();
            for it in items {
                state.paste_queue.push_back(it);
            }
            if added > 0 {
                state.set_toast(tr_fmt1(&lang, "MultiQueuedToast", added));
            }
            state.clear_multi_select();
            PureActionOutcome::handled()
        }
        UiAction::ClearMultiSelect => {
            state.clear_multi_select();
            PureActionOutcome::handled()
        }
        UiAction::CycleMultiCopySeparator => {
            let next = match state.settings_mgr.settings.multi_copy_separator.as_str() {
                "\n" => " ",
                " " => "\t",
                "\t" => ", ",
                _ => "\n",
            };
            state.settings_mgr.settings.multi_copy_separator = next.to_string();
            PureActionOutcome {
                handled: true,
                save_settings: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::ToggleQueueExpanded => {
            state.queue_expanded = !state.queue_expanded;
            state.queue_drawer_offset = 0;
            PureActionOutcome::handled()
        }
        UiAction::ToggleQueueOrder => {
            let rev = state.paste_queue.toggle_reverse();
            state.settings_mgr.settings.queue_paste_reverse = rev;
            PureActionOutcome {
                handled: true,
                save_settings: true,
                refresh_persistent_queue_hud: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::ToggleQueueLoop => {
            let lp = state.paste_queue.toggle_loop_mode();
            state.settings_mgr.settings.queue_loop_mode = lp;
            if lp && state.settings_mgr.settings.queue_persist_in_loop {
                state.settings_mgr.settings.persisted_queue_ids =
                    state.paste_queue.persisted_ids();
            }
            PureActionOutcome {
                handled: true,
                save_settings: true,
                refresh_persistent_queue_hud: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::ToggleQueueBatchSep => {
            let next = if state.settings_mgr.settings.queue_batch_uses_enter() {
                "Tab"
            } else {
                "Enter"
            };
            state.settings_mgr.settings.queue_batch_paste_separator = next.to_string();
            PureActionOutcome {
                handled: true,
                save_settings: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::QueueMoveSlot(disp_idx, delta) => {
            let _ = state.paste_queue.move_display_slot(*disp_idx, *delta);
            PureActionOutcome {
                handled: true,
                refresh_persistent_queue_hud: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::QueueRemoveSlot(disp_idx) => {
            let _ = state.paste_queue.remove_display_slot(*disp_idx);
            if state.paste_queue.is_empty() {
                state.queue_expanded = false;
            }
            PureActionOutcome {
                handled: true,
                refresh_persistent_queue_hud: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::QueueDrawerPage(delta) => {
            let total = state.paste_queue.len();
            let max_off = total.saturating_sub(6);
            let cur = state.queue_drawer_offset as isize;
            let next = (cur + (*delta) * 6).clamp(0, max_off as isize) as usize;
            state.queue_drawer_offset = next;
            PureActionOutcome::handled()
        }
        UiAction::ClearQueue => {
            state.paste_queue.clear();
            state.queue_expanded = false;
            state.queue_drawer_offset = 0;
            PureActionOutcome {
                handled: true,
                refresh_persistent_queue_hud: true,
                ..PureActionOutcome::default()
            }
        }
        UiAction::CardToggleMask(id) => {
            if !state.revealed_masks.remove(id) {
                state.revealed_masks.insert(*id);
            }
            state.invalidate_minimal_row_by_id(*id);
            PureActionOutcome::handled()
        }
        UiAction::ClearSnippetSearch => {
            state.snippet_search_input.clear();
            state.snippet_scroll_y = 0.0;
            if state.settings_mgr.settings.link_clipboard_and_snippets_search {
                state.search_input.clear();
                state.list_scroll_y = 0.0;
                state.linked_snippet_hits.clear();
                state.linked_clipboard_hits.clear();
                state.refresh_cards();
            }
            state.refresh_snippets();
            PureActionOutcome::handled()
        }
        UiAction::SelectSnippetFilter(f) => {
            state.snippet_filter = f.clone();
            state.snippet_scroll_y = 0.0;
            state.refresh_snippets();
            PureActionOutcome::handled()
        }
        UiAction::ToggleMinimalShowSourceIcon => {
            let next = !state.settings_mgr.settings.minimal_show_source_icon;
            state.settings_mgr.settings.minimal_show_source_icon = next;
            state.invalidate_minimal_layout();
            state.set_toast(tr(
                &lang,
                if next {
                    "ToastMinimalSourceIconOn"
                } else {
                    "ToastMinimalSourceIconOff"
                },
            ));
            PureActionOutcome {
                handled: true,
                save_settings: true,
                play_pop_cue: true,
                cancel_hover_preview: false,
                refresh_persistent_queue_hud: false,
            }
        }
        _ => PureActionOutcome::default(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use copybox_core::database::DatabaseService;
    use copybox_core::models::ClipboardItem;
    use copybox_core::settings::SettingsManager;
    use copybox_platform::clipboard::ClipboardGuard;

    use super::*;

    #[test]
    fn test_pure_controller_actions_without_os_host() {
        let tmp = std::env::temp_dir().join(format!("copybox_ctrl_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let db = Arc::new(DatabaseService::open(&tmp).unwrap());
        let mut a = ClipboardItem::default();
        a.item_type = "Text".to_string();
        a.content = "alpha".to_string();
        a.sha256 = "ctrl_a".to_string();
        let id_a = db.insert_item(&mut a).unwrap();

        let mut b = ClipboardItem::default();
        b.item_type = "Text".to_string();
        b.content = "beta".to_string();
        b.sha256 = "ctrl_b".to_string();
        let _id_b = db.insert_item(&mut b).unwrap();

        let mgr = SettingsManager::load_with_root(tmp.clone());
        let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));

        // ClearSearch clears linked snippet search too
        st.search_input.set_text("alpha");
        st.snippet_search_input.set_text("alpha");
        st.list_scroll_y = 120.0;
        let out = try_dispatch_pure_action(&mut st, &UiAction::ClearSearch);
        assert!(out.handled);
        assert!(st.search_input.text.is_empty());
        assert!(st.snippet_search_input.text.is_empty());
        assert_eq!(st.list_scroll_y, 0.0);

        // ToggleCompactListMode requests save + pop cue + hover cancel
        let out = try_dispatch_pure_action(&mut st, &UiAction::ToggleCompactListMode);
        assert!(out.handled && out.save_settings && out.play_pop_cue && out.cancel_hover_preview);

        // Multi-select toggle + separator cycle
        let out = try_dispatch_pure_action(&mut st, &UiAction::ToggleMultiSelectMode);
        assert!(out.handled && st.multi_select_mode);
        let sep_before = st.settings_mgr.settings.multi_copy_separator.clone();
        let out = try_dispatch_pure_action(&mut st, &UiAction::CycleMultiCopySeparator);
        assert!(out.handled && out.save_settings);
        assert_ne!(st.settings_mgr.settings.multi_copy_separator, sep_before);

        // Queue reorder + clear report HUD refresh
        st.paste_queue.push_back(a);
        st.paste_queue.push_back(b);
        let out = try_dispatch_pure_action(&mut st, &UiAction::QueueMoveSlot(0, 1));
        assert!(out.handled && out.refresh_persistent_queue_hud);
        let out = try_dispatch_pure_action(&mut st, &UiAction::ClearQueue);
        assert!(out.handled && out.refresh_persistent_queue_hud && st.paste_queue.is_empty());

        // Card mask toggle
        let out = try_dispatch_pure_action(&mut st, &UiAction::CardToggleMask(id_a));
        assert!(out.handled && st.revealed_masks.contains(&id_a));
        let out = try_dispatch_pure_action(&mut st, &UiAction::CardToggleMask(id_a));
        assert!(out.handled && !st.revealed_masks.contains(&id_a));

        // Minimal source icon toggle
        let prev = st.settings_mgr.settings.minimal_show_source_icon;
        let out = try_dispatch_pure_action(&mut st, &UiAction::ToggleMinimalShowSourceIcon);
        assert!(out.handled && out.save_settings && out.play_pop_cue);
        assert_eq!(st.settings_mgr.settings.minimal_show_source_icon, !prev);

        // Non-pure action falls through untouched
        let out = try_dispatch_pure_action(&mut st, &UiAction::OpenSettings);
        assert!(!out.handled);

        drop(st);
        drop(db);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
