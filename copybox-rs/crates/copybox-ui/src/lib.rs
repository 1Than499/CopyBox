pub mod centered_view;
pub mod context_menu;
pub mod gfx;
pub mod icons;
pub mod pin_window;
pub mod preview_window;
pub mod sidebar_view;
pub mod state;
pub mod template_dialog;
pub mod text_input;
pub mod widgets;
pub mod window_host;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use copybox_core::database::DatabaseService;
    use copybox_core::models::ClipboardItem;
    use copybox_core::settings::SettingsManager;
    use copybox_win::clipboard::ClipboardGuard;
    use copybox_win::media::MediaInfo;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

    use crate::centered_view::render_centered;
    use crate::gfx::GfxContext;
    use crate::sidebar_view::render_sidebar;
    use crate::state::{AppState, SidebarView};

    #[test]
    fn render_all_views_offscreen_png() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v4_ui_test");
        let _ = std::fs::remove_dir_all(&tmp_dir);
        std::fs::create_dir_all(&tmp_dir).unwrap();

        let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
        settings_mgr.settings.window_opacity = 1.0;
        let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
        let _ = db.add_custom_tag("常用短语", "📌");
        let _ = db.add_custom_tag("开发", "💻");

        let mut i1 = ClipboardItem::default();
        i1.item_type = "Code".to_string();
        i1.content = "{\n  \"app\": \"CopyBox\",\n  \"version\": \"4.1.0\",\n  \"engine\": \"Rust + Direct2D\",\n  \"memory_mb\": 4.2\n}".to_string();
        i1.source_app = "VS Code".to_string();
        i1.is_pinned = true;
        i1.custom_tag = "开发".to_string();
        i1.sha256 = "code1".to_string();
        let _ = db.insert_item(&mut i1);

        let mut i2 = ClipboardItem::default();
        i2.item_type = "Text".to_string();
        i2.content = "#3B82F6".to_string();
        i2.source_app = "Figma".to_string();
        i2.sha256 = "color1".to_string();
        let _ = db.insert_item(&mut i2);

        let mut i3 = ClipboardItem::default();
        i3.item_type = "Text".to_string();
        i3.content = "OPENAI_API_KEY=sk-proj-1234567890abcdef1234567890abcdef".to_string();
        i3.source_app = "WindowsTerminal".to_string();
        i3.sha256 = "secret1".to_string();
        let _ = db.insert_item(&mut i3);

        let mut i4 = ClipboardItem::default();
        i4.item_type = "Text".to_string();
        i4.content = "https://github.com/1Than499/CopyBox".to_string();
        i4.source_app = "Edge".to_string();
        i4.sha256 = "url1".to_string();
        let _ = db.insert_item(&mut i4);

        let mut i5 = ClipboardItem::default();
        i5.item_type = "Text".to_string();
        i5.content = "CopyBox v4.1.0 原生 Rust + Direct2D 版，支持软件内外多选复制、侧边栏长度自定义、跟随鼠标左右双向唤出与悬停卡片完整预览。".to_string();
        i5.source_app = "Notepad".to_string();
        i5.custom_tag = "常用短语".to_string();
        i5.sha256 = "text1".to_string();
        let _ = db.insert_item(&mut i5);

        let guard = Arc::new(ClipboardGuard::new());
        let mut st = AppState::new(settings_mgr, db, guard);
        st.memory_text = "4.8 MB".to_string();
        st.media = MediaInfo {
            has_media: true,
            title: "Lofi Coding Beats".to_string(),
            artist: "CopyBox Radio".to_string(),
            is_playing: true,
            source_app_id: "Spotify".to_string(),
        };

        let gfx = GfxContext::new().expect("GfxContext::new");
        let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
        std::fs::create_dir_all(&out_dir).unwrap();

        // 1. Sidebar Dark (with card 1 hovered to verify hover action bar!)
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.sidebar_view = SidebarView::Clipboard;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_dark.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, Some((180.0, 165.0)));
        })
        .unwrap();

        // 2. Sidebar Light
        st.settings_mgr.settings.theme_mode = "Light".to_string();
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_light.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        // 3. Sidebar Actions Dark
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.sidebar_view = SidebarView::Actions;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_actions.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        // 4. Sidebar Settings Dark (test scrolled-down hit-test still hits CloseSettings!)
        st.sidebar_view = SidebarView::Settings;
        st.settings_scroll_y = 180.0;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_settings.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();
        let hit_back = st.hit_test(36.0, 22.0).map(|(_, z)| z.action.clone());
        assert_eq!(
            hit_back,
            Some(crate::state::UiAction::CloseSettings),
            "Back button must still be clickable even after scrolling settings!"
        );
        st.settings_scroll_y = 0.0;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_settings.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        // 5. Centered Dark
        st.sidebar_view = SidebarView::Clipboard;
        gfx.render_offscreen_png(860, 580, 1.5, &out_dir.join("centered_dark.png"), |c| {
            render_centered(c, &mut st, 860.0, 580.0, Some((220.0, 165.0)));
        })
        .unwrap();

        // 6. Centered Light
        st.settings_mgr.settings.theme_mode = "Light".to_string();
        gfx.render_offscreen_png(860, 580, 1.5, &out_dir.join("centered_light.png"), |c| {
            render_centered(c, &mut st, 860.0, 580.0, None);
        })
        .unwrap();

        // 6b. New v4.1 features: Sidebar Multi-Select + External Batch Banner
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.sidebar_view = SidebarView::Clipboard;
        st.multi_select_mode = true;
        if st.cards.len() >= 3 {
            st.selected_card_ids = vec![st.cards[0].id, st.cards[2].id];
            st.external_batch_active = true;
            st.external_batch_items = vec![st.cards[0].clone(), st.cards[1].clone()];
        }
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_multiselect.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        // 6c. Centered Multi-Select + External Batch Banner
        gfx.render_offscreen_png(860, 580, 1.5, &out_dir.join("centered_multiselect.png"), |c| {
            render_centered(c, &mut st, 860.0, 580.0, None);
        })
        .unwrap();

        st.clear_multi_select();
        st.external_batch_active = false;
        st.external_batch_items.clear();

        // 6d. Settings with Auto dock edge, 75% custom sidebar height & hover preview enabled
        st.settings_mgr.settings.dock_edge = "Auto".to_string();
        st.settings_mgr.settings.sidebar_height_percent = 75;
        st.settings_mgr.settings.enable_hover_preview = true;
        st.sidebar_view = SidebarView::Settings;
        st.settings_scroll_y = 0.0;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_settings_v41.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        // 6e. Hover Preview Popups (Code + Text + Color + R-corner alpha==0 verification!)
        let th_dark = crate::widgets::ThemeRuntime::from_state(&st);
        for (fname, item) in [
            ("preview_code.png", &i1),
            ("preview_text.png", &i5),
            ("preview_color.png", &i2),
        ] {
            let (pw, ph) = crate::preview_window::compute_preview_dip_size(&gfx, item, false);
            gfx.render_offscreen_png(
                pw as u32,
                ph as u32,
                1.5,
                &out_dir.join(fname),
                |c| {
                    crate::preview_window::render_preview_card(
                        c, &th_dark, "zh-CN", item, false, pw, ph,
                    );
                },
            )
            .unwrap();
            let alphas = gfx
                .sample_offscreen_corner_alphas(pw as u32, ph as u32, |c| {
                    crate::preview_window::render_preview_card(
                        c, &th_dark, "zh-CN", item, false, pw, ph,
                    );
                })
                .unwrap();
            assert_eq!(
                &alphas[0..4],
                &[0, 0, 0, 0],
                "Preview popup '{fname}' must have alpha=0 on all 4 outer corners, got {alphas:?}"
            );
            assert!(
                alphas[4] >= 220,
                "Preview popup '{fname}' center must be opaque, got {}",
                alphas[4]
            );
        }
        st.sidebar_view = SidebarView::Clipboard;

        // 7. Verify ALL 6 themes in Centered mode have TRUE transparent 4-corner R-corners (alpha == 0 on all 4 corners!)
        let wallpaper = PathBuf::from(r"D:\bank\publish\Wallpapers\default_wallpaper.jpg");
        if wallpaper.exists() {
            st.settings_mgr.settings.custom_background_image_path =
                wallpaper.to_string_lossy().into_owned();
        }
        for theme in ["Dark", "Light", "Aurora", "Sunset", "Ocean", "Custom"] {
            st.settings_mgr.settings.theme_mode = theme.to_string();
            let alphas = gfx
                .sample_offscreen_corner_alphas(860, 580, |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                })
                .unwrap();
            assert_eq!(
                &alphas[0..4],
                &[0, 0, 0, 0],
                "Centered theme '{theme}' must have alpha=0 on all 4 outer R-corners, got {alphas:?}"
            );
            assert!(
                alphas[4] >= 200,
                "Centered theme '{theme}' interior must be visible, got center alpha={}",
                alphas[4]
            );
        }

        for name in [
            "sidebar_dark.png",
            "sidebar_light.png",
            "sidebar_actions.png",
            "sidebar_settings.png",
            "sidebar_settings_v41.png",
            "sidebar_multiselect.png",
            "centered_dark.png",
            "centered_light.png",
            "centered_multiselect.png",
            "preview_code.png",
            "preview_text.png",
            "preview_color.png",
        ] {
            let p = out_dir.join(name);
            assert!(p.exists() && std::fs::metadata(&p).unwrap().len() > 2000);
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }
}
