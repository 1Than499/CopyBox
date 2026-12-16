pub mod centered_view;
pub mod context_menu;
pub mod gfx;
pub mod hud_window;
pub mod icons;
pub mod multiline_input;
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
    use std::sync::{Arc, Mutex};

    static TEST_MEM_LOCK: Mutex<()> = Mutex::new(());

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
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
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
        i1.content = "{\n  \"app\": \"CopyBox\",\n  \"version\": \"4.9.0\",\n  \"engine\": \"Rust + Direct2D\",\n  \"memory_mb\": 4.8\n}".to_string();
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
        i5.content = "CopyBox v4.9.0 纯 Rust 原生版：跟随鼠标浮窗、自由拖拽缩放、空白移窗、多行在线编辑与卡片拖拽换位。".to_string();
        i5.source_app = "Notepad".to_string();
        i5.custom_tag = "常用短语".to_string();
        i5.sha256 = "text1".to_string();
        let _ = db.insert_item(&mut i5);

        // File items for rich File card & filter visual verification
        let sample_zip = tmp_dir.join("CopyBox-v4.9.0-Portable.zip");
        std::fs::write(&sample_zip, vec![0u8; 3 * 1024 * 1024]).unwrap();
        let sample_rs = tmp_dir.join("window_host.rs");
        std::fs::write(&sample_rs, b"fn main() {}").unwrap();
        let sample_sub = tmp_dir.join("Documents_2026");
        std::fs::create_dir_all(&sample_sub).unwrap();
        let missing_doc = tmp_dir.join("old_removed_draft.docx");

        let mut f4 = ClipboardItem::default();
        f4.item_type = "File".to_string();
        f4.content = missing_doc.to_string_lossy().into_owned();
        f4.summary = "[文件] old_removed_draft.docx".to_string();
        f4.source_app = "Explorer".to_string();
        f4.sha256 = "file4".to_string();
        let _ = db.insert_item(&mut f4);

        let mut f3 = ClipboardItem::default();
        f3.item_type = "File".to_string();
        f3.content = sample_sub.to_string_lossy().into_owned();
        f3.summary = "[文件夹] Documents_2026".to_string();
        f3.source_app = "Explorer".to_string();
        f3.sha256 = "file3".to_string();
        let _ = db.insert_item(&mut f3);

        let mut f2 = ClipboardItem::default();
        f2.item_type = "File".to_string();
        f2.content = format!(
            "{}\r\n{}\r\n{}",
            sample_rs.to_string_lossy(),
            sample_zip.to_string_lossy(),
            sample_sub.to_string_lossy()
        );
        f2.summary = "[文件列表] window_host.rs 等 3 项".to_string();
        f2.source_app = "Explorer".to_string();
        f2.sha256 = "file2".to_string();
        let _ = db.insert_item(&mut f2);

        let mut f1 = ClipboardItem::default();
        f1.item_type = "File".to_string();
        f1.content = sample_zip.to_string_lossy().into_owned();
        f1.summary = "[文件] CopyBox-v4.9.0-Portable.zip".to_string();
        f1.source_app = "Explorer".to_string();
        f1.sha256 = "file1".to_string();
        let _ = db.insert_item(&mut f1);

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

        let mut gfx = GfxContext::new().expect("GfxContext::new");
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

        // 6d-2. Sidebar & Centered All-Features Hotkeys Manager (with live recording badge!)
        st.sidebar_view = SidebarView::Hotkeys;
        st.hotkeys_scroll_y = 0.0;
        st.recording_hotkey = Some(copybox_core::hotkeys::HotkeyAction::PastePlainLatest);
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_hotkeys.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        st.sidebar_view = SidebarView::Clipboard;
        st.overlay = crate::state::ActiveOverlay::CenteredHotkeys;
        gfx.render_offscreen_png(860, 580, 1.5, &out_dir.join("centered_hotkeys.png"), |c| {
            render_centered(c, &mut st, 860.0, 580.0, None);
        })
        .unwrap();
        st.overlay = crate::state::ActiveOverlay::None;
        st.recording_hotkey = None;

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
        // 6f. Verify large font scale (135%) renders cleanly with zero clipping across Sidebar, Centered & Preview!
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.settings_mgr.settings.font_size_percent = 135;
        gfx.set_font_size_percent(135);
        st.sidebar_view = SidebarView::Clipboard;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_font_135.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();
        gfx.render_offscreen_png(860, 580, 1.5, &out_dir.join("centered_font_135.png"), |c| {
            render_centered(c, &mut st, 860.0, 580.0, None);
        })
        .unwrap();
        let (pw135, ph135) = crate::preview_window::compute_preview_dip_size(&gfx, &i1, false);
        gfx.render_offscreen_png(
            pw135 as u32,
            ph135 as u32,
            1.5,
            &out_dir.join("preview_code_135.png"),
            |c| {
                crate::preview_window::render_preview_card(
                    c, &th_dark, "zh-CN", &i1, false, pw135, ph135,
                );
            },
        )
        .unwrap();
        st.settings_mgr.settings.font_size_percent = 100;
        gfx.set_font_size_percent(100);
        st.sidebar_view = SidebarView::Clipboard;

        // 6g. Verify 75% window transparency (window_opacity = 0.25) keeps background translucent
        //     while ALL foreground text/icons stay strictly 100% opaque (alpha == 255) across Sidebar & Centered!
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.settings_mgr.settings.window_opacity = 0.25;
        st.sidebar_view = SidebarView::Clipboard;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_transp_75.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();
        gfx.render_offscreen_png(860, 580, 1.5, &out_dir.join("centered_transp_75.png"), |c| {
            render_centered(c, &mut st, 860.0, 580.0, None);
        })
        .unwrap();

        // Pixel-alpha mathematical proof: background pixels have low alpha (< 80), text core hits alpha == 255!
        let (sb_min_a, sb_max_a, sb_opaque_px) = gfx
            .sample_offscreen_region_alpha_stats(
                360,
                720,
                crate::gfx::RectF::new(10.0, 120.0, 340.0, 520.0),
                |c| render_sidebar(c, &mut st, 360.0, 720.0, None),
            )
            .unwrap();
        assert!(
            sb_min_a >= 30 && sb_min_a <= 80,
            "Sidebar 75% transparency canvas must be translucent (>0 for hit-test, <=80), got min_alpha={sb_min_a}"
        );
        assert_eq!(
            sb_max_a, 255,
            "Sidebar 75% transparency foreground text/icons MUST stay 100% opaque (alpha=255), got max_alpha={sb_max_a}"
        );
        assert!(
            sb_opaque_px >= 400,
            "Sidebar 75% transparency must have substantial opaque text/icon pixels, got {sb_opaque_px}"
        );

        let (ct_min_a, ct_max_a, ct_opaque_px) = gfx
            .sample_offscreen_region_alpha_stats(
                860,
                580,
                crate::gfx::RectF::new(16.0, 110.0, 828.0, 420.0),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();
        assert!(
            ct_min_a >= 30 && ct_min_a <= 80,
            "Centered 75% transparency canvas must be translucent, got min_alpha={ct_min_a}"
        );
        assert_eq!(
            ct_max_a, 255,
            "Centered 75% transparency foreground text/icons MUST stay 100% opaque, got max_alpha={ct_max_a}"
        );
        assert!(
            ct_opaque_px >= 600,
            "Centered 75% transparency must have substantial opaque text/icon pixels, got {ct_opaque_px}"
        );

        st.settings_mgr.settings.theme_mode = "Light".to_string();
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_light_transp_75.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();

        // Composite the real 75%-transparent Sidebar PNGs over a vivid simulated desktop background
        // (mirrors exact Windows DWM ULW_ALPHA compositing for visual readability inspection!)
        let dark_png = out_dir.join("sidebar_transp_75.png").to_string_lossy().into_owned();
        let light_png = out_dir.join("sidebar_light_transp_75.png").to_string_lossy().into_owned();
        for (src_png, out_name) in [
            (&dark_png, "sidebar_transp_75_composite.png"),
            (&light_png, "sidebar_light_transp_75_composite.png"),
        ] {
            gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join(out_name), |c| {
                let b = crate::gfx::RectF::new(0.0, 0.0, 360.0, 720.0);
                c.clear(copybox_core::theme::Rgba::new(0x1E, 0x3A, 0x8A, 255));
                c.fill_rect(
                    crate::gfx::RectF::new(0.0, 0.0, 360.0, 320.0),
                    copybox_core::theme::Rgba::new(0x0E, 0xA5, 0xE9, 255),
                );
                c.fill_rect(
                    crate::gfx::RectF::new(0.0, 320.0, 360.0, 400.0),
                    copybox_core::theme::Rgba::new(0xF9, 0x73, 0x16, 255),
                );
                c.fill_circle(260.0, 210.0, 110.0, copybox_core::theme::Rgba::new(0xEC, 0x48, 0x99, 255));
                c.fill_circle(90.0, 520.0, 130.0, copybox_core::theme::Rgba::new(0x10, 0xB9, 0x81, 255));
                for row in 0..14 {
                    let ry = 20.0 + row as f32 * 48.0;
                    c.fill_rounded(
                        crate::gfx::RectF::new(18.0, ry, 324.0, 22.0),
                        6.0,
                        copybox_core::theme::Rgba::new(255, 255, 255, 195),
                    );
                }
                let _ = c.draw_image_cover(src_png, b, 1080);
            })
            .unwrap();
        }
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.settings_mgr.settings.window_opacity = 1.0;

        // 6h. Verify dedicated "文件" category filter + structured File cards + File hover preview
        st.active_category = "file".to_string();
        st.refresh_cards();
        assert_eq!(st.cards.len(), 4, "File filter pill must match all 4 File items");
        st.sidebar_view = SidebarView::Clipboard;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_files.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, Some((180.0, 165.0)));
        })
        .unwrap();
        let (pfw, pfh) = crate::preview_window::compute_preview_dip_size(&gfx, &f2, false);
        gfx.render_offscreen_png(
            pfw as u32,
            pfh as u32,
            1.5,
            &out_dir.join("preview_files.png"),
            |c| {
                crate::preview_window::render_preview_card(
                    c, &th_dark, "zh-CN", &f2, false, pfw, pfh,
                );
            },
        )
        .unwrap();
        st.active_category = "all".to_string();
        st.refresh_cards();
        st.drag_drop_hover = true;
        gfx.render_offscreen_png(360, 720, 1.5, &out_dir.join("sidebar_drop_hover.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 720.0, None);
        })
        .unwrap();
        st.drag_drop_hover = false;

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

        // 8. v4.9.0 Visual Verification Suite: Cursor Compact (12px R-corners + custom title + search highlight + resize badge),
        //    Cursor Wide 3-Column & 1-Column Responsive, Multiline Online Editor (Wide + Compact), and Cursor Settings!
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.settings_mgr.settings.window_mode = "Cursor".to_string();
        st.settings_mgr.settings.cursor_panel_style = "Compact".to_string();
        st.sidebar_view = SidebarView::Clipboard;
        // Add a custom-titled card so we visually inspect both custom title & search keyword highlighting
        let mut titled = ClipboardItem::default();
        titled.item_type = "Text".to_string();
        titled.summary = "🚀 v4.9.0 发布要点备忘".to_string();
        titled.content = "CopyBox 跟随鼠标模式支持边缘拖拽缩放，内置多行在线编辑器与搜索命中高亮！".to_string();
        titled.source_app = "Notepad".to_string();
        titled.is_pinned = true;
        titled.sha256 = "v49_titled_card".to_string();
        let _ = st.db.insert_item(&mut titled);
        st.reload_all();

        let cursor_alphas = gfx
            .sample_offscreen_corner_alphas(360, 560, |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, None);
            })
            .unwrap();
        assert_eq!(
            &cursor_alphas[0..4],
            &[0, 0, 0, 0],
            "Cursor Compact mode must have true alpha=0 on all 4 rounded outer corners, got {cursor_alphas:?}"
        );

        st.search_input.set_text("CopyBox");
        st.refresh_cards();
        st.set_resize_badge(360, 620, None);
        gfx.render_offscreen_png(360, 620, 1.5, &out_dir.join("v49_cursor_compact.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 620.0, Some((180.0, 150.0)));
        })
        .unwrap();

        st.search_input.clear();
        st.resize_badge = None;
        st.sidebar_view = SidebarView::Actions;
        gfx.render_offscreen_png(360, 620, 1.5, &out_dir.join("v49_actions_dark.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 620.0, None);
        })
        .unwrap();
        st.sidebar_view = SidebarView::Clipboard;

        st.refresh_cards();
        st.settings_mgr.settings.cursor_panel_style = "Wide".to_string();
        st.set_resize_badge(960, 540, Some(3));
        gfx.render_offscreen_png(960, 540, 1.5, &out_dir.join("v49_cursor_wide_3col.png"), |c| {
            render_centered(c, &mut st, 960.0, 540.0, Some((200.0, 155.0)));
        })
        .unwrap();
        assert_eq!(st.wide_cols, 3);

        st.set_resize_badge(450, 520, Some(1));
        gfx.render_offscreen_png(450, 520, 1.5, &out_dir.join("v49_cursor_wide_1col.png"), |c| {
            render_centered(c, &mut st, 450.0, 520.0, None);
        })
        .unwrap();
        assert_eq!(st.wide_cols, 1);
        st.resize_badge = None;

        // Multiline Online Text Editor overlay (Wide 960x540 & Compact)
        st.edit_card_id = Some(1);
        st.edit_card_is_code = true;
        st.edit_summary_input.set_text("生产环境配置 JSON");
        st.edit_body_input.set_text("{\n  \"app\": \"CopyBox\",\n  \"version\": \"4.9.0\",\n  \"mode\": \"Cursor\",\n  \"features\": [\"EdgeResize\", \"120fpsAnim\", \"InlineEditor\", \"DragReorder\"]\n}");
        st.edit_body_input.anchor = 16;
        st.edit_body_input.cursor = 25;
        st.overlay = crate::state::ActiveOverlay::EditCard;
        st.focused = crate::state::FocusedField::EditCardBody;
        gfx.render_offscreen_png(960, 540, 1.5, &out_dir.join("v49_edit_card_wide.png"), |c| {
            render_centered(c, &mut st, 960.0, 540.0, None);
        })
        .unwrap();
        st.settings_mgr.settings.cursor_panel_style = "Compact".to_string();
        gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("v49_edit_card_compact.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 560.0, None);
        })
        .unwrap();

        // Cursor Settings panel (360x620 matching portrait row ratio)
        st.overlay = crate::state::ActiveOverlay::None;
        st.focused = crate::state::FocusedField::None;
        st.sidebar_view = SidebarView::Settings;
        st.settings_scroll_y = 0.0;
        st.settings_search_input.clear();
        gfx.render_offscreen_png(360, 620, 1.5, &out_dir.join("v49_settings_cursor.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 620.0, None);
        })
        .unwrap();

        // Settings Search filtered preview ("焦点")
        st.settings_search_input.set_text("焦点");
        st.focused = crate::state::FocusedField::SettingsSearch;
        gfx.render_offscreen_png(360, 480, 1.5, &out_dir.join("v49_settings_search.png"), |c| {
            render_sidebar(c, &mut st, 360.0, 480.0, None);
        })
        .unwrap();
        st.settings_search_input.clear();
        st.focused = crate::state::FocusedField::None;

        // Card Drag-to-Reorder visual previews (Sidebar 1-col & Centered 2-col)
        st.sidebar_view = SidebarView::Clipboard;
        st.settings_mgr.settings.window_mode = "Sidebar".to_string();
        st.settings_mgr.settings.theme_mode = "Dark".to_string();
        st.refresh_cards();
        if st.cards.len() >= 4 {
            let drag_item = st.cards[2].clone();
            st.card_reorder = Some(crate::state::CardReorderDrag {
                item_id: drag_item.id,
                is_pinned: drag_item.is_pinned,
                orig_cards: st.cards.clone(),
                orig_index: 3,
                current_index: 2,
                cursor_dip: (185.0, 310.0),
                grab_offset_dip: (120.0, 26.0),
                card_size_dip: (336.0, 80.0),
                suppress_swap_with_id: None,
                last_swap_cursor_dip: (185.0, 310.0),
                last_swap_move_dir: (0.0, -1.0),
                blocked_cross_pin: false,
            });
            gfx.render_offscreen_png(360, 620, 1.5, &out_dir.join("v49_card_drag_sidebar.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 620.0, Some((185.0, 310.0)));
            })
            .unwrap();

            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            if let Some(ref mut d) = st.card_reorder {
                d.cursor_dip = (410.0, 245.0);
                d.card_size_dip = (400.0, 122.0);
            }
            gfx.render_offscreen_png(860, 560, 1.5, &out_dir.join("v49_card_drag_wide.png"), |c| {
                render_centered(c, &mut st, 860.0, 560.0, Some((410.0, 245.0)));
            })
            .unwrap();
            st.card_reorder = None;
        }

        for name in [
            "sidebar_dark.png",
            "sidebar_light.png",
            "sidebar_actions.png",
            "sidebar_settings.png",
            "sidebar_settings_v41.png",
            "sidebar_hotkeys.png",
            "centered_hotkeys.png",
            "sidebar_multiselect.png",
            "centered_dark.png",
            "centered_light.png",
            "centered_multiselect.png",
            "preview_code.png",
            "preview_code_135.png",
            "preview_text.png",
            "preview_color.png",
            "sidebar_font_135.png",
            "centered_font_135.png",
            "sidebar_transp_75.png",
            "sidebar_light_transp_75.png",
            "centered_transp_75.png",
            "sidebar_files.png",
            "preview_files.png",
            "v49_cursor_compact.png",
            "v49_cursor_wide_3col.png",
            "v49_cursor_wide_1col.png",
            "v49_edit_card_wide.png",
            "v49_edit_card_compact.png",
            "v49_settings_cursor.png",
            "v49_settings_search.png",
            "v49_card_drag_sidebar.png",
            "v49_card_drag_wide.png",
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

    #[test]
    fn test_resize_memory_stays_flat_across_80_frames() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::{LayeredSurface, ThumbCache};
        use copybox_win::memory::get_private_working_set_bytes;
        use windows::core::w;
        use windows::Win32::Foundation::POINT;
        use windows::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, ShowWindow, WNDCLASSW,
            SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        };

        let mb = || get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_resize_mem_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            for i in 0..20 {
                let mut it = ClipboardItem::default();
                it.item_type = if i % 3 == 0 { "Code" } else { "Text" }.to_string();
                it.content = format!(
                    "Card #{i} sample clipboard text content with Chinese 中文测试 and code {{ \"k\": {i} }}"
                );
                it.summary = format!("Card #{i}");
                it.sha256 = format!("hash_{i}");
                let _ = db.insert_item(&mut it);
            }
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            let gfx = GfxContext::new().unwrap();
            let mut thumbs = ThumbCache::new();
            let mut surf = LayeredSurface::new(&gfx, 1075, 725).unwrap();

            unsafe extern "system" fn test_wnd_proc(
                h: windows::Win32::Foundation::HWND,
                m: u32,
                w: windows::Win32::Foundation::WPARAM,
                l: windows::Win32::Foundation::LPARAM,
            ) -> windows::Win32::Foundation::LRESULT {
                DefWindowProcW(h, m, w, l)
            }
            let hinst = unsafe { GetModuleHandleW(None).unwrap() };
            let cls = w!("CopyBoxResizeMemTestCls");
            let wc = WNDCLASSW {
                lpfnWndProc: Some(test_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: cls,
                ..Default::default()
            };
            unsafe {
                let _ = RegisterClassW(&wc);
            }
            let hwnd = unsafe {
                CreateWindowExW(
                    WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                    cls,
                    w!("ResizeMemTest"),
                    WS_POPUP,
                    -2400,
                    0,
                    1075,
                    725,
                    None,
                    None,
                    hinst,
                    None,
                )
                .unwrap()
            };
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }

            surf.render_only(&gfx, &mut thumbs, 1.25, |c| {
                render_centered(c, &mut st, 1075.0 / 1.25, 725.0 / 1.25, None);
            })
            .unwrap();
            surf.present_at(hwnd, Some(POINT { x: -2400, y: 0 }), 255)
                .unwrap();
            copybox_win::memory::trim_working_set();
            // Warm 1 frame after trim + 1 max-size resize to establish steady-state active working set
            surf.ensure_size_for_resize(1475, 965).unwrap();
            surf.render_only(&gfx, &mut thumbs, 1.25, |c| {
                render_centered(c, &mut st, 1475.0 / 1.25, 965.0 / 1.25, None);
            })
            .unwrap();
            surf.present_at(hwnd, Some(POINT { x: -2400, y: 0 }), 255)
                .unwrap();
            let base_mb = mb();
            let mut peak_mb = base_mb;

            for step in 1..=80u32 {
                let t = if step <= 40 { step } else { 80 - step + 1 };
                let w = 1075 + t * 10;
                let h = 725 + t * 6;
                surf.ensure_size_for_resize(w, h).unwrap();
                surf.render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_centered(c, &mut st, w as f32 / 1.25, h as f32 / 1.25, None);
                })
                .unwrap();
                surf.present_at(hwnd, Some(POINT { x: -2400, y: 0 }), 255)
                    .unwrap();
                peak_mb = peak_mb.max(mb());
            }

            assert!(
                peak_mb - base_mb < 10.0,
                "80-frame drag-resize memory delta too high: base={base_mb:.2} MB, peak={peak_mb:.2} MB"
            );

            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_header_order_tag_separation_and_tooltips() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::gfx::RectF;
            use crate::state::UiAction;
            use crate::widgets::{compute_tooltip_rect, tooltip_for_action};

            // 1. Tooltip clamping & auto-flip geometry
            let bounds = RectF::new(0.0, 0.0, 360.0, 560.0);
            // Header button near top-right -> flips BELOW and clamps inside right margin
            let hdr_btn = RectF::new(330.0, 10.0, 24.0, 24.0);
            let tr_hdr = compute_tooltip_rect(hdr_btn, 120.0, 24.0, bounds);
            assert!(tr_hdr.y >= hdr_btn.y + hdr_btn.h);
            assert!(tr_hdr.x + tr_hdr.w <= bounds.w - 8.0 + 0.01);
            assert!(tr_hdr.x >= 8.0 - 0.01);

            // Footer button near bottom-left -> flips ABOVE and clamps inside left margin
            let ftr_btn = RectF::new(10.0, 534.0, 40.0, 22.0);
            let tr_ftr = compute_tooltip_rect(ftr_btn, 140.0, 24.0, bounds);
            assert!(tr_ftr.y + tr_ftr.h <= ftr_btn.y);
            assert!(tr_ftr.x >= 8.0 - 0.01);

            // 2. Render Compact & Wide Cursor Follow views with custom tags and verify order + separation
            let tmp_dir = std::env::temp_dir().join("copybox_v4_ux_order_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_opacity = 1.0;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.add_custom_tag("工作", "#");
            let _ = db.add_custom_tag("常用", "★");
            let mut item = ClipboardItem::default();
            item.item_type = "Text".to_string();
            item.content = "验证宽窄页顶栏顺序一致性、分类/标签分组分离以及按钮悬停提示".to_string();
            item.custom_tag = "工作".to_string();
            item.sha256 = "ux1".to_string();
            let _ = db.insert_item(&mut item);

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.memory_text = "5.2 MB".to_string();
            let gfx = GfxContext::new().expect("GfxContext::new");
            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
            std::fs::create_dir_all(&out_dir).unwrap();

            let find_x = |st: &AppState, act: &UiAction| -> RectF {
                st.hit_zones
                    .iter()
                    .find(|z| &z.action == act)
                    .map(|z| z.rect)
                    .unwrap_or_else(|| panic!("Missing hit zone for {act:?}"))
            };

            // Pass 1: Compact Cursor Follow (measure rects, then render hovering LayoutSwitch button!)
            gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("cursor_compact_tooltip_tags.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, None);
            })
            .unwrap();
            let c_lay = find_x(&st, &UiAction::ToggleCursorPanelStyle);
            let c_lan = find_x(&st, &UiAction::ToggleLanOverlay);
            let c_thm = find_x(&st, &UiAction::QuickToggleTheme);
            let c_pin = find_x(&st, &UiAction::TogglePinWindow);
            let c_set = find_x(&st, &UiAction::OpenSettings);
            assert!(
                c_lay.x < c_lan.x && c_lan.x < c_thm.x && c_thm.x < c_pin.x && c_pin.x < c_set.x,
                "Compact header order mismatch: lay={} lan={} thm={} pin={} set={}",
                c_lay.x, c_lan.x, c_thm.x, c_pin.x, c_set.x
            );
            assert!(
                st.tags_rect.y >= st.pills_rect.y + st.pills_rect.h,
                "Compact tags row must sit cleanly below category row: pills={:?} tags={:?}",
                st.pills_rect, st.tags_rect
            );
            let c_cat_all = find_x(&st, &UiAction::SelectCategory("all".to_string()));
            let c_tag_work = find_x(&st, &UiAction::SelectCategory("tag:工作".to_string()));
            assert!(st.pills_rect.contains(c_cat_all.x + 4.0, c_cat_all.y + 4.0));
            assert!(st.tags_rect.contains(c_tag_work.x + 4.0, c_tag_work.y + 4.0));

            // Re-render Compact hovering LayoutSwitch so visual screenshot displays the tooltip!
            let c_hover = Some((c_lay.x + c_lay.w * 0.5, c_lay.y + c_lay.h * 0.5));
            gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("cursor_compact_tooltip_tags.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, c_hover);
            })
            .unwrap();

            // Pass 2: Wide Cursor Follow (verify IDENTICAL left-to-right header order!)
            st.settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            st.active_category = "tag:工作".to_string();
            gfx.render_offscreen_png(820, 560, 1.5, &out_dir.join("cursor_wide_tooltip_tags.png"), |c| {
                render_centered(c, &mut st, 820.0, 560.0, None);
            })
            .unwrap();
            let w_lay = find_x(&st, &UiAction::ToggleCursorPanelStyle);
            let w_lan = find_x(&st, &UiAction::ToggleLanOverlay);
            let w_thm = find_x(&st, &UiAction::QuickToggleTheme);
            let w_pin = find_x(&st, &UiAction::TogglePinWindow);
            let w_set = find_x(&st, &UiAction::OpenSettings);
            let w_cls = find_x(&st, &UiAction::CloseWindow);
            assert!(
                w_lay.x < w_lan.x
                    && w_lan.x < w_thm.x
                    && w_thm.x < w_pin.x
                    && w_pin.x < w_set.x
                    && w_set.x < w_cls.x,
                "Wide header order mismatch: lay={} lan={} thm={} pin={} set={} cls={}",
                w_lay.x, w_lan.x, w_thm.x, w_pin.x, w_set.x, w_cls.x
            );
            assert!(
                st.tags_rect.y >= st.pills_rect.y + st.pills_rect.h,
                "Wide tags row must sit cleanly below category row: pills={:?} tags={:?}",
                st.pills_rect, st.tags_rect
            );

            // Re-render Wide hovering LayoutSwitch so screenshot displays tooltip + active violet tag!
            let w_hover = Some((w_lay.x + w_lay.w * 0.5, w_lay.y + w_lay.h * 0.5));
            gfx.render_offscreen_png(820, 560, 1.5, &out_dir.join("cursor_wide_tooltip_tags.png"), |c| {
                render_centered(c, &mut st, 820.0, 560.0, w_hover);
            })
            .unwrap();

            // Verify bilingual tooltips exist for key icon buttons
            for lang in ["zh-CN", "en-US"] {
                st.settings_mgr.settings.language = lang.to_string();
                for act in [
                    UiAction::ToggleCursorPanelStyle,
                    UiAction::ToggleLanOverlay,
                    UiAction::QuickToggleTheme,
                    UiAction::TogglePinWindow,
                    UiAction::OpenSettings,
                    UiAction::ToggleMultiSelectMode,
                    UiAction::ToggleExternalBatch,
                    UiAction::ToggleScratchpad,
                    UiAction::OpenAddTagOverlay,
                    UiAction::SelectCategory("tag:工作".to_string()),
                    UiAction::TrimMemoryNow,
                ] {
                    let tip = tooltip_for_action(&st, &act, RectF::new(0.0, 0.0, 24.0, 24.0));
                    assert!(tip.is_some_and(|s| !s.is_empty()), "Missing tooltip ({lang}) for {act:?}");
                }
            }

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_history_limit_medium_wide_layout_and_most_recent_plain_paste() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v4_fixes_verify");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            assert!(
                settings_mgr.settings.single_click_paste,
                "single_click_paste should default to true"
            );
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            settings_mgr.settings.max_history_count = 200;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.add_custom_tag("自定义分组", "#");

            // Insert an older pinned item and a newer unpinned item -> get_most_recently_copied_item
            // MUST return the newer unpinned item (not the old pinned card)!
            let mut old_pinned = ClipboardItem::default();
            old_pinned.item_type = "Text".to_string();
            old_pinned.content = "Old Pinned Note".to_string();
            old_pinned.created_at = "2026-01-01T10:00:00+08:00".to_string();
            old_pinned.is_pinned = true;
            old_pinned.sha256 = "old_pin".to_string();
            let _ = db.insert_item(&mut old_pinned);

            let mut fresh = ClipboardItem::default();
            fresh.item_type = "Text".to_string();
            fresh.content = "Freshly Copied For WPS".to_string();
            fresh.created_at = "2026-12-09T19:45:00+08:00".to_string();
            fresh.is_pinned = false;
            fresh.sha256 = "fresh_wps".to_string();
            let _ = db.insert_item(&mut fresh);

            let newest = db.get_most_recently_copied_item().unwrap().unwrap();
            assert_eq!(newest.content, "Freshly Copied For WPS");

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            // Verify storage limit 200 / 500 / Unlimited are never truncated at 150
            st.settings_mgr.settings.max_history_count = 200;
            assert!(st.effective_list_limit() >= 200);
            st.settings_mgr.settings.max_history_count = 500;
            assert!(st.effective_list_limit() >= 500);
            st.settings_mgr.settings.max_history_count = 0;
            assert!(st.effective_list_limit() >= 2000);

            // Verify 638px wide Cursor Follow window shows ALL 6 built-in categories + custom tag with 0 clipping!
            let gfx = GfxContext::new().expect("GfxContext::new");
            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
            std::fs::create_dir_all(&out_dir).unwrap();
            gfx.render_offscreen_png(638, 521, 1.25, &out_dir.join("cursor_wide_638_verify.png"), |c| {
                render_centered(c, &mut st, 638.0, 521.0, None);
            })
            .unwrap();
            assert_eq!(
                st.pills_max_scroll, 0.0,
                "All 6 category pills must fit without clipping at 638px width!"
            );
            assert_eq!(
                st.tags_max_scroll, 0.0,
                "Custom tag group must fit without clipping at 638px width!"
            );
            assert!(st.tags_rect.y >= st.pills_rect.y + st.pills_rect.h);

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_local_image_file_and_path_thumbnails() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::preview_window::{compute_preview_dip_size, render_preview_card};
            use crate::widgets::ThemeRuntime;

            let tmp_dir = std::env::temp_dir().join("copybox_v4_local_img_thumb_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            // Create 3 distinct valid local PNG files via our offscreen D2D renderer
            let gfx = GfxContext::new().expect("GfxContext::new");
            let img1 = tmp_dir.join("banner_design.png");
            let img2 = tmp_dir.join("shot_alpha.png");
            let img3 = tmp_dir.join("shot_beta.png");
            gfx.render_offscreen_png(320, 180, 1.0, &img1, |c| {
                c.clear(copybox_core::theme::Rgba::new(0x1E, 0x3A, 0x8A, 255));
                c.fill_rounded(
                    crate::gfx::RectF::new(24.0, 24.0, 272.0, 132.0),
                    14.0,
                    copybox_core::theme::Rgba::new(0x3B, 0x82, 0xF6, 255),
                );
                c.draw_text(
                    "LOCAL PNG",
                    crate::gfx::RectF::new(0.0, 0.0, 320.0, 180.0),
                    crate::gfx::FontRole::Title13Semi,
                    copybox_core::theme::Rgba::new(255, 255, 255, 255),
                    crate::gfx::TextAlign::Center,
                    true,
                );
            })
            .unwrap();
            gfx.render_offscreen_png(240, 180, 1.0, &img2, |c| {
                c.clear(copybox_core::theme::Rgba::new(0x06, 0x5F, 0x46, 255));
                c.fill_circle(120.0, 90.0, 52.0, copybox_core::theme::Rgba::new(0x34, 0xD3, 0x99, 255));
            })
            .unwrap();
            gfx.render_offscreen_png(240, 180, 1.0, &img3, |c| {
                c.clear(copybox_core::theme::Rgba::new(0x5B, 0x21, 0xB6, 255));
                c.fill_rounded(
                    crate::gfx::RectF::new(50.0, 40.0, 140.0, 100.0),
                    16.0,
                    copybox_core::theme::Rgba::new(0xC0, 0x84, 0xFC, 255),
                );
            })
            .unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Light".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());

            // 1. Single local copied image file (CF_HDROP)
            let mut f_single = ClipboardItem::default();
            f_single.item_type = "File".to_string();
            f_single.content = img1.to_string_lossy().into_owned();
            f_single.summary = "[文件] banner_design.png".to_string();
            f_single.source_app = "Explorer".to_string();
            f_single.sha256 = "loc_img_1".to_string();
            let _ = db.insert_item(&mut f_single);

            // 2. Multi local copied image files (CF_HDROP)
            let mut f_multi = ClipboardItem::default();
            f_multi.item_type = "File".to_string();
            f_multi.content = format!(
                "{}\r\n{}",
                img2.to_string_lossy(),
                img3.to_string_lossy()
            );
            f_multi.summary = "[文件列表] shot_alpha.png 等 2 项".to_string();
            f_multi.source_app = "Explorer".to_string();
            f_multi.sha256 = "loc_img_2".to_string();
            let _ = db.insert_item(&mut f_multi);

            // 3. Copied local image path as plain text ("Copy as path")
            let mut t_path = ClipboardItem::default();
            t_path.item_type = "Text".to_string();
            t_path.content = format!("\"{}\"", img1.to_string_lossy());
            t_path.source_app = "Explorer".to_string();
            t_path.sha256 = "loc_img_3".to_string();
            let _ = db.insert_item(&mut t_path);

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            for key in ["loc_img_1", "loc_img_2", "loc_img_3"] {
                let c = st
                    .cards
                    .iter()
                    .find(|it| it.sha256 == key)
                    .unwrap_or_else(|| panic!("missing inserted test card {key}"));
                let fm = st
                    .file_meta_cache
                    .get(&c.id)
                    .expect("local image file/path must populate file_meta_cache");
                assert!(fm.first_image_entry().is_some());
                if key == "loc_img_2" {
                    assert_eq!(fm.image_entries(3).len(), 2);
                } else {
                    assert!(fm.is_single_local_image());
                }
            }

            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
            std::fs::create_dir_all(&out_dir).unwrap();
            gfx.render_offscreen_png(360, 580, 1.5, &out_dir.join("local_img_thumbs_sidebar.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 580.0, None);
            })
            .unwrap();

            // Render hover preview popup for single local image file card
            let single_card = st
                .cards
                .iter()
                .find(|c| c.sha256 == "loc_img_1")
                .unwrap()
                .clone();
            let (pw, ph) = compute_preview_dip_size(&gfx, &single_card, false);
            assert!(ph >= 210.0, "local image preview should size for image, got {pw}x{ph}");
            let th = ThemeRuntime::from_state(&st);
            gfx.render_offscreen_png(
                pw as u32,
                ph as u32,
                1.5,
                &out_dir.join("local_img_hover_preview.png"),
                |c| {
                    render_preview_card(c, &th, "zh-CN", &single_card, false, pw, ph);
                },
            )
            .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_hide_actions_module_minimal_header() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::state::UiAction;

            let tmp_dir = std::env::temp_dir().join("copybox_v4_no_actions_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            assert!(settings_mgr.settings.show_actions_module);
            settings_mgr.settings.show_actions_module = false;
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_opacity = 1.0;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.memory_text = "4.6 MB".to_string();
            // Even if sidebar_view were Actions, rendering must cleanly fall back to Clipboard
            // and never emit SwitchTab(Actions) hit zones!
            st.sidebar_view = SidebarView::Actions;

            let gfx = GfxContext::new().expect("GfxContext::new");
            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
            std::fs::create_dir_all(&out_dir).unwrap();

            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &out_dir.join("cursor_compact_no_actions_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 520.0, None);
                },
            )
            .unwrap();
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| matches!(z.action, UiAction::SwitchTab(_))),
                "SwitchTab hit zones must be omitted when show_actions_module is false"
            );
            // DragWindowHeader must remain draggable on the left/middle brand area!
            assert_eq!(
                st.hit_test(110.0, 22.0).map(|(_, z)| z.action.clone()),
                Some(UiAction::DragWindowHeader)
            );

            // Also render Sidebar Light without Actions module
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.sidebar_view = SidebarView::Clipboard;
            gfx.render_offscreen_png(
                350,
                520,
                1.5,
                &out_dir.join("sidebar_no_actions_light.png"),
                |c| {
                    render_sidebar(c, &mut st, 350.0, 520.0, None);
                },
            )
            .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_interactive_scrollbar_render_and_hit_zones() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::state::{ScrollbarTarget, UiAction};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_scrollbar_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            for idx in 1..=32 {
                let mut item = ClipboardItem::default();
                item.item_type = "Text".to_string();
                item.content = format!(
                    "历史剪贴板记录 #{idx:02} — 快速拖动右侧滑条可直达更早条目"
                );
                item.source_app = "Notepad".to_string();
                item.sha256 = format!("sb_item_{idx:03}");
                let _ = db.insert_item(&mut item);
            }

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            settings_mgr.settings.theme_mode = "Light".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.has_right_resize_edge = true;

            let gfx = GfxContext::new().expect("GfxContext::new");
            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
            std::fs::create_dir_all(&out_dir).unwrap();

            // 1. Initial render to measure list_max_scroll & scrollbar geometry
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &out_dir.join("scrollbar_hover_light.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 520.0, Some((353.0, 220.0)));
                },
            )
            .unwrap();

            assert!(st.list_max_scroll > 500.0, "32 cards must overflow list");
            let sb = st
                .scrollbar_by_target(ScrollbarTarget::CardList)
                .expect("CardList scrollbar geometry must be recorded");
            let mid_x = sb.hit_rect.x + sb.hit_rect.w * 0.5;
            let mid_y = sb.hit_rect.y + sb.hit_rect.h * 0.5;
            assert!(
                st.hit_test_scrollbar(mid_x, mid_y).is_some(),
                "scrollbar hit_test_scrollbar must match visual scrollbar"
            );
            assert_eq!(
                st.hit_test(mid_x, mid_y).map(|(_, z)| z.action.clone()),
                Some(UiAction::Scrollbar(ScrollbarTarget::CardList)),
                "UiAction::Scrollbar must win hit_test over cards"
            );
            // Outermost 3.5 DIP (x = 358.5) remains clear for HTRIGHT window width resize
            assert!(
                st.hit_test_scrollbar(358.5, mid_y).is_none(),
                "outermost resize edge must stay outside scrollbar hit_rect"
            );

            // 2. Render actively dragging scrollbar near bottom (oldest entries) in Dark mode
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.list_scroll_y = st.list_max_scroll * 0.85;
            st.dragging_scrollbar = Some(ScrollbarTarget::CardList);
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &out_dir.join("scrollbar_dragging_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 520.0, Some((353.0, 410.0)));
                },
            )
            .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_file_card_three_way_output_mode_selector() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::state::UiAction;
        use copybox_core::models::FileOutputMode;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_file_mode_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let gfx = GfxContext::new().expect("GfxContext::new");
            let f_doc = tmp_dir.join("季度汇报PPT.pdf");
            let f_zip = tmp_dir.join("CopyBox-v4.9.4-Portable.zip");
            let f_img = tmp_dir.join("banner_demo.png");
            std::fs::write(&f_doc, vec![b'A'; 48 * 1024]).unwrap();
            std::fs::write(&f_zip, vec![b'B'; 128 * 1024]).unwrap();
            gfx.render_offscreen_png(320, 180, 1.0, &f_img, |c| {
                c.clear(copybox_core::theme::Rgba::new(0x31, 0x2E, 0x81, 255));
                c.fill_rounded(
                    crate::gfx::RectF::new(28.0, 28.0, 264.0, 124.0),
                    14.0,
                    copybox_core::theme::Rgba::new(0x7C, 0x3A, 0xED, 255),
                );
                c.draw_text(
                    "BANNER.PNG",
                    crate::gfx::RectF::new(0.0, 0.0, 320.0, 180.0),
                    crate::gfx::FontRole::Title13Semi,
                    copybox_core::theme::Rgba::new(255, 255, 255, 255),
                    crate::gfx::TextAlign::Center,
                    true,
                );
            })
            .unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut c1 = ClipboardItem::default();
            c1.item_type = "File".to_string();
            c1.content = f_doc.to_string_lossy().into_owned();
            c1.source_app = "Explorer".to_string();
            c1.sha256 = "fmode_doc".to_string();
            let id1 = db.insert_item(&mut c1).unwrap();

            let mut c2 = ClipboardItem::default();
            c2.item_type = "File".to_string();
            c2.content = f_zip.to_string_lossy().into_owned();
            c2.source_app = "Explorer".to_string();
            c2.sha256 = "fmode_zip".to_string();
            let id2 = db.insert_item(&mut c2).unwrap();

            let mut c3 = ClipboardItem::default();
            c3.item_type = "File".to_string();
            c3.content = f_img.to_string_lossy().into_owned();
            c3.source_app = "Explorer".to_string();
            c3.sha256 = "fmode_img".to_string();
            let id3 = db.insert_item(&mut c3).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            assert_eq!(
                settings_mgr.settings.effective_default_file_output_mode(),
                FileOutputMode::File
            );
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            settings_mgr.settings.theme_mode = "Light".to_string();
            settings_mgr.settings.window_opacity = 1.0;

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);

            // Per-card independent selection: id1=File (default), id2=Path, id3=Sequential
            st.file_card_modes.insert(id2, FileOutputMode::Path);
            st.file_card_modes.insert(id3, FileOutputMode::Sequential);
            assert_eq!(st.effective_file_mode(id1), FileOutputMode::File);
            assert_eq!(st.effective_file_mode(id2), FileOutputMode::Path);
            assert_eq!(st.effective_file_mode(id3), FileOutputMode::Sequential);

            // Changing global default updates cards without per-card override, while preserving per-card overrides
            st.settings_mgr.settings.default_file_output_mode = "Both".to_string();
            assert_eq!(st.effective_file_mode(id1), FileOutputMode::Both);
            assert_eq!(st.effective_file_mode(id2), FileOutputMode::Path);
            assert_eq!(st.effective_file_mode(id3), FileOutputMode::Sequential);
            st.settings_mgr.settings.default_file_output_mode = "Sequential".to_string();
            assert_eq!(st.effective_file_mode(id1), FileOutputMode::Sequential);
            // Set id1 to Both via global default so Compact Light shows Sequential + Path + Both!
            st.settings_mgr.settings.default_file_output_mode = "Both".to_string();

            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v4_previews");
            std::fs::create_dir_all(&out_dir).unwrap();

            // Render Compact Light (3 cards: img=Both, zip=Path, doc=File)
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &out_dir.join("file_mode_compact_light.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 560.0, None);
                },
            )
            .unwrap();

            // Verify every file card emitted 4 SetCardFileMode hit zones with card_idx == None
            // (so clicking them switches mode cleanly and NEVER triggers single-click paste!)
            let mode_zones: Vec<_> = st
                .hit_zones
                .iter()
                .filter(|z| matches!(z.action, UiAction::SetCardFileMode(_, _)))
                .collect();
            assert!(
                mode_zones.len() >= 12,
                "Expected 4 mode pills per file card (got {})",
                mode_zones.len()
            );
            assert!(
                mode_zones.iter().all(|z| z.card_idx.is_none()),
                "SetCardFileMode hit zones must have card_idx = None"
            );

            // Render Wide Dark with hover tooltip on the 'Sequential' pill!
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            gfx.render_offscreen_png(
                760,
                460,
                1.5,
                &out_dir.join("file_mode_wide_dark.png"),
                |c| {
                    render_centered(c, &mut st, 760.0, 460.0, None);
                },
            )
            .unwrap();
            let seq_pt = st
                .hit_zones
                .iter()
                .find(|z| {
                    matches!(
                        z.action,
                        UiAction::SetCardFileMode(_, FileOutputMode::Sequential)
                    )
                })
                .map(|z| (z.rect.x + z.rect.w * 0.5, z.rect.y + z.rect.h * 0.5));
            gfx.render_offscreen_png(
                760,
                460,
                1.5,
                &out_dir.join("file_mode_wide_dark.png"),
                |c| {
                    render_centered(c, &mut st, 760.0, 460.0, seq_pt);
                },
            )
            .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_1000_items_virtualized_render_and_scroll_speed() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::gfx::{LayeredSurface, ThumbCache};
            use std::time::Instant;

            let tmp_dir = std::env::temp_dir().join("copybox_1000_perf_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.clear_all();

            // Create a realistic heavy 1,000-item history (with 100 huge 24KB text/JSON/code items,
            // 50 file items, 2 pinned items, 2 tagged items, and regular text/sensitive items)
            let big_text = "CopyBox 高性能虚拟化渲染压力测试段落 — 包含中英文混排、日志与结构化文本。\n".repeat(320);
            let big_json = format!(
                "{{\"items\":[{}]}}",
                (0..180)
                    .map(|k| format!("{{\"id\":{k},\"name\":\"record_{k}\",\"ok\":true}}"))
                    .collect::<Vec<_>>()
                    .join(",")
            );
            let sample_file = tmp_dir.join("sample_doc.txt");
            std::fs::write(&sample_file, b"demo").unwrap();
            let sample_file_str = sample_file.to_string_lossy().into_owned();

            for i in 1..=1004usize {
                let mut it = ClipboardItem::default();
                if i <= 2 {
                    it.item_type = "Text".to_string();
                    it.content = format!("置顶保护条目 #{i}");
                    it.summary = it.content.clone();
                    it.is_pinned = true;
                } else if i <= 4 {
                    it.item_type = "Text".to_string();
                    it.content = format!("标签保护条目 #{i}");
                    it.summary = it.content.clone();
                    it.custom_tag = "工作".to_string();
                } else if i % 20 == 0 {
                    it.item_type = "File".to_string();
                    it.content = sample_file_str.clone();
                    it.summary = "sample_doc.txt".to_string();
                } else if i % 10 == 1 {
                    it.item_type = "Code".to_string();
                    it.content = big_json.clone();
                    it.summary = format!("[代码] JSON #{i}");
                } else if i % 10 == 2 {
                    it.item_type = "Text".to_string();
                    it.content = format!("超长日志 #{i}\n{big_text}");
                    it.summary = format!("超长日志 #{i}");
                } else {
                    it.item_type = "Text".to_string();
                    it.content = format!("普通剪贴板记录 #{i:04} — https://example.com/item/{i}");
                    it.summary = it.content.clone();
                }
                it.char_count = it.content.chars().count() as i64;
                it.source_app = "Benchmark".to_string();
                it.sha256 = format!("perf1000_{i:05}");
                let _ = db.insert_item(&mut it);
            }

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.max_history_count = 1000;
            settings_mgr.settings.window_opacity = 1.0;
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            assert!(
                st.cards.len() >= 1000,
                "Expected >= 1000 loaded cards, got {}",
                st.cards.len()
            );

            // Verify lazy file_meta_cache: did NOT eagerly stat all 1,000 cards on startup!
            assert!(
                st.file_meta_checked.len() <= 40,
                "refresh_cards must only eagerly inspect viewport window, not all 1000 rows (checked={})",
                st.file_meta_checked.len()
            );

            let gfx = GfxContext::new().expect("GfxContext::new");
            let mut thumbs = ThumbCache::new();
            let mut sb_surf = LayeredSurface::new(&gfx, 450, 720).unwrap();

            // Warm 1 frame to build prefix-sum layout cache
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_sidebar(c, &mut st, 360.0, 576.0, None);
                })
                .unwrap();
            assert!(st.list_max_scroll > 50_000.0);
            assert!(
                st.card_rects.len() <= 16,
                "Virtualized sidebar should render only visible cards (got {})",
                st.card_rects.len()
            );

            // Benchmark 60 scroll frames spanning 0% -> 100% of 1,000 items (Sidebar Compact, cold then warm)
            let max_s = st.list_max_scroll;
            let t0 = Instant::now();
            for step in 0..60u32 {
                st.list_scroll_y = max_s * (step as f32 / 59.0);
                sb_surf
                    .render_only(&gfx, &mut thumbs, 1.25, |c| {
                        render_sidebar(c, &mut st, 360.0, 576.0, Some((180.0, 260.0)));
                    })
                    .unwrap();
                assert!(
                    st.card_rects.len() <= 16,
                    "Sidebar frame {step} rendered too many cards: {}",
                    st.card_rects.len()
                );
            }
            let sb_cold_ms = t0.elapsed().as_secs_f64() * 1000.0 / 60.0;
            let t0_warm = Instant::now();
            for step in 0..60u32 {
                st.list_scroll_y = max_s * (step as f32 / 59.0);
                sb_surf
                    .render_only(&gfx, &mut thumbs, 1.25, |c| {
                        render_sidebar(c, &mut st, 360.0, 576.0, Some((180.0, 260.0)));
                    })
                    .unwrap();
            }
            let sb_warm_ms = t0_warm.elapsed().as_secs_f64() * 1000.0 / 60.0;
            println!(
                "1000-item Sidebar 60-frame scroll avg: cold={sb_cold_ms:.2} ms/frame, warm={sb_warm_ms:.2} ms/frame"
            );

            // Benchmark 60 scroll frames in Wide Grid mode (2 columns)
            let mut wide_surf = LayeredSurface::new(&gfx, 950, 625).unwrap();
            wide_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_centered(c, &mut st, 760.0, 500.0, None);
                })
                .unwrap();
            let max_ws = st.list_max_scroll;
            let t1 = Instant::now();
            for step in 0..60u32 {
                st.list_scroll_y = max_ws * (step as f32 / 59.0);
                wide_surf
                    .render_only(&gfx, &mut thumbs, 1.25, |c| {
                        render_centered(c, &mut st, 760.0, 500.0, Some((240.0, 240.0)));
                    })
                    .unwrap();
                assert!(
                    st.card_rects.len() <= 20,
                    "Wide grid frame {step} rendered too many cards: {}",
                    st.card_rects.len()
                );
            }
            let wide_avg_ms = t1.elapsed().as_secs_f64() * 1000.0 / 60.0;
            println!("1000-item Wide Grid 60-frame scroll avg: {wide_avg_ms:.2} ms/frame");

            // Even in unoptimized debug builds, warm virtualized 1,000-item scrolling must stay smooth!
            let max_warm_ms = if cfg!(debug_assertions) { 30.0 } else { 14.0 };
            assert!(
                sb_warm_ms < max_warm_ms,
                "1000-item sidebar warm scroll too slow: {sb_warm_ms:.2} ms/frame (limit {max_warm_ms})"
            );
            assert!(
                wide_avg_ms < max_warm_ms + 8.0,
                "1000-item wide grid scroll too slow: {wide_avg_ms:.2} ms/frame"
            );

            // Verify FIFO retention pruning: setting limit to 200 deletes oldest ~800 regular items,
            // keeps the newest 200 regular items + all 4 pinned/tagged protected items!
            let pruned = db.prune_old_items_and_orphan_images(200).unwrap();
            assert!(pruned >= 800, "Expected >= 800 oldest regular items pruned, got {pruned}");
            let remaining = db.get_recent_items("", "all", 500).unwrap();
            assert_eq!(
                remaining.len(),
                204,
                "Expected 200 newest regular + 2 pinned + 2 tagged = 204 items"
            );
            assert_eq!(remaining.iter().filter(|x| x.is_pinned).count(), 2);
            assert_eq!(remaining.iter().filter(|x| x.custom_tag == "工作").count(), 2);
            assert!(
                remaining.iter().any(|x| x.sha256 == "perf1000_01004"),
                "Newest regular item must be preserved"
            );
            assert!(
                !remaining.iter().any(|x| x.sha256 == "perf1000_00005"),
                "Oldest regular item must be pruned FIFO"
            );

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_sequential_copy_paste_queue_ui_and_hud() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::gfx::{LayeredSurface, ThumbCache};
            use crate::hud_window::{render_hud_pill, render_mini_hud_pill, HudTone};
            use crate::state::UiAction;
            use crate::widgets::ThemeRuntime;

            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v494_queue_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut it1 = ClipboardItem::default();
            it1.content = "北京分公司\r\n".to_string();
            it1.sha256 = "q_ui_1".to_string();
            let _ = db.insert_item(&mut it1);
            let mut it2 = ClipboardItem::default();
            it2.content = "张三".to_string();
            it2.sha256 = "q_ui_2".to_string();
            let _ = db.insert_item(&mut it2);
            let mut it3 = ClipboardItem::default();
            it3.content = "13812345678".to_string();
            it3.sha256 = "q_ui_3".to_string();
            let _ = db.insert_item(&mut it3);

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.reload_all();
            st.external_batch_active = true;
            st.external_batch_items = vec![it1.clone(), it2.clone(), it3.clone()];
            st.paste_queue.push_back(it1.clone());
            st.paste_queue.push_back(it2.clone());
            st.paste_queue.push_back(it1.clone()); // A -> B -> A repeat
            for _ in 0..5 {
                st.paste_queue.push_back(it3.clone());
            }
            st.queue_expanded = true;

            let gfx = GfxContext::new().unwrap();
            let mut thumbs = ThumbCache::new();

            // 1. Sidebar view renders External Batch bar + Paginated Queue Drawer (>6 items) + click-to-jump
            let mut sb_surf = LayeredSurface::new(&gfx, 450, 860).unwrap();
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_sidebar(c, &mut st, 360.0, 688.0, None);
                })
                .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ExternalBatchToggleMode));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ExternalBatchUndoLast));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueExpanded));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::PasteNextQueue));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SkipNextQueue));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::PasteAllQueue));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueOrder));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueLoop));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueBatchSep));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::UndoLastQueue));
            assert!(st.hit_zones.iter().any(|z| matches!(z.action, UiAction::QueueJumpPasteSlot(0))));
            assert!(st.hit_zones.iter().any(|z| matches!(z.action, UiAction::QueueDrawerPage(1))));
            assert!(st.hit_zones.iter().any(|z| matches!(z.action, UiAction::QueueMoveSlot(0, 1))));
            assert!(st.hit_zones.iter().any(|z| matches!(z.action, UiAction::QueueRemoveSlot(0))));

            // Take one item -> StepBack button appears dynamically!
            let _ = st.paste_queue.take_next();
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_sidebar(c, &mut st, 360.0, 688.0, None);
                })
                .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::StepBackQueue));

            // 2. Centered wide view renders cleanly too
            let mut wide_surf = LayeredSurface::new(&gfx, 960, 720).unwrap();
            wide_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_centered(c, &mut st, 768.0, 576.0, None);
                })
                .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::PasteAllQueue));

            // 3. Settings search finds all Sequential Copy & Paste controls (including speed, auto-advance, plain, persistent HUD, loop persist)
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("顺序");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_sidebar(c, &mut st, 360.0, 900.0, None);
                })
                .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetExternalBatchMode("Queue")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetExternalBatchMode("Merge")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetQueueOrder(true)));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetQueueBatchSep("Enter")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetQueueBatchSpeed("Fast")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetQueueBatchSpeed("Compat")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SetQueueAutoAdvance("Tab")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueuePlainText));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueTrimNewline));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueHud));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueueHudPersistent));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleQueuePersistLoop));

            // 4. Offscreen HUD pill & compact persistent mini HUD render cleanly across all tones
            let th = ThemeRuntime::from_state(&st);
            let mut hud_surf = LayeredSurface::new(&gfx, 460, 74).unwrap();
            for tone in [
                HudTone::Collect,
                HudTone::Paste,
                HudTone::Done,
                HudTone::Warn,
                HudTone::Neutral,
            ] {
                hud_surf
                    .render_only(&gfx, &mut thumbs, 1.25, |c| {
                        render_hud_pill(
                            c,
                            &th,
                            tone,
                            "1/3",
                            "已顺序粘贴 1/3",
                            "下一条：张三",
                            368.0,
                            58.0,
                        );
                    })
                    .unwrap();
            }
            let mut mini_surf = LayeredSurface::new(&gfx, 360, 40).unwrap();
            mini_surf
                .render_only(&gfx, &mut thumbs, 1.25, |c| {
                    render_mini_hud_pill(
                        c,
                        &th,
                        HudTone::Paste,
                        "队列 5",
                        "下一条：138••••5678",
                        288.0,
                        32.0,
                    );
                })
                .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_offline_github_download_entry_points_and_tooltips() {
        use crate::gfx::{LayeredSurface, ThumbCache};
        use crate::state::{ActiveOverlay, UiAction};

        assert_eq!(copybox_core::GITHUB_REPO_URL, "https://github.com/1Than499/CopyBox");
        assert_eq!(
            copybox_core::GITHUB_RELEASES_URL,
            "https://github.com/1Than499/CopyBox/releases"
        );

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_github_entry_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);

            let gfx = GfxContext::new().expect("D2D/DWrite/WIC init");
            let mut thumbs = ThumbCache::new();

            // 1. Sidebar Settings header exposes clickable version pill -> OpenGithubReleases,
            //    and searching "github" isolates the About & Updates card with both Releases & Repo buttons.
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("github");
            let mut sb_surf = LayeredSurface::new(&gfx, 440, 860).unwrap();
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 440.0, 860.0, None);
                })
                .unwrap();
            let rel_hits = st
                .hit_zones
                .iter()
                .filter(|z| z.action == UiAction::OpenGithubReleases)
                .count();
            assert!(
                rel_hits >= 2,
                "expected both header version pill and Releases button in Sidebar Settings, got {rel_hits}"
            );
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::OpenGithubRepo),
                "expected GitHub repo button in Sidebar Settings"
            );

            // 2. Centered Settings drawer also exposes clickable version pill + About & Updates buttons
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.overlay = ActiveOverlay::CenteredSettings;
            let mut cen_surf = LayeredSurface::new(&gfx, 900, 620).unwrap();
            cen_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_centered(c, &mut st, 900.0, 620.0, None);
                })
                .unwrap();
            let cen_rel_hits = st
                .hit_zones
                .iter()
                .filter(|z| z.action == UiAction::OpenGithubReleases)
                .count();
            assert!(
                cen_rel_hits >= 2,
                "expected both drawer header version pill and Releases button in Centered Settings, got {cen_rel_hits}"
            );
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::OpenGithubRepo),
                "expected GitHub repo button in Centered Settings"
            );

            // 3. Tooltips localized cleanly in both zh-CN and en-US
            let dummy = crate::gfx::RectF::new(0.0, 0.0, 120.0, 26.0);
            st.settings_mgr.settings.language = "zh-CN".to_string();
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::OpenGithubReleases, dummy)
                    .unwrap()
                    .contains("GitHub")
            );
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::OpenGithubRepo, dummy)
                    .unwrap()
                    .contains("GitHub")
            );
            st.settings_mgr.settings.language = "en-US".to_string();
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::OpenGithubReleases, dummy)
                    .unwrap()
                    .contains("Releases")
            );
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::OpenGithubRepo, dummy)
                    .unwrap()
                    .contains("repository")
            );

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_compact_list_mode_and_rename_overlay_v495() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::{LayeredSurface, ThumbCache};
        use crate::state::{ActiveOverlay, FocusedField, UiAction};
        use copybox_core::hotkeys::{set_binding, HotkeyAction};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_v495_compact_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.add_custom_tag("工作", "#");

            // Seed 24 diverse items (pinned text, renamed image, renamed file, URL, code, color, regular items)
            let sample_file = tmp_dir.join("Q4_Roadmap_Final.pdf");
            let _ = std::fs::write(&sample_file, b"%PDF-1.4 sample");

            for i in 0..24 {
                let mut it = if i == 0 {
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "税号 91110105MA00ABC123 · 开户行：招商银行北京分行".to_string(),
                        summary: "公司发票抬头".to_string(),
                        source_app: "WeChat".to_string(),
                        is_pinned: true,
                        custom_tag: "工作".to_string(),
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                } else if i == 1 {
                    ClipboardItem {
                        item_type: "Image".to_string(),
                        content: "images\\qr.png".to_string(),
                        summary: "微信收款码".to_string(),
                        source_app: "SnippingTool".to_string(),
                        is_pinned: true,
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                } else if i == 2 {
                    ClipboardItem {
                        item_type: "File".to_string(),
                        content: sample_file.to_string_lossy().into_owned(),
                        summary: "年度产品立项方案".to_string(),
                        source_app: "Explorer".to_string(),
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                } else if i == 3 {
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "https://github.com/1Than499/CopyBox/releases".to_string(),
                        summary: "CopyBox 发布页".to_string(),
                        source_app: "Edge".to_string(),
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                } else if i == 4 {
                    ClipboardItem {
                        item_type: "Code".to_string(),
                        content: "pub fn compact_row_height(scale: f32) -> f32 { (34.0 * scale).round() }".to_string(),
                        summary: "[代码] pub fn compact_row_height".to_string(),
                        source_app: "Code".to_string(),
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                } else if i == 5 {
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "#2563EB".to_string(),
                        summary: "#2563EB".to_string(),
                        source_app: "Figma".to_string(),
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                } else {
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: format!("第 {i} 条剪贴板历史记录 —— 紧凑单行模式高密度展示测试文本，支持悬停完整预览与快速直贴。"),
                        summary: format!("第 {i} 条剪贴板历史记录 —— 紧凑单行模式高密度展示测试文本"),
                        source_app: "Notepad".to_string(),
                        sha256: format!("v495_sha_{i}"),
                        ..Default::default()
                    }
                };
                db.insert_item(&mut it).unwrap();
            }

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            set_binding(&mut settings_mgr.settings, HotkeyAction::ToggleWindow, "Ctrl+~");
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);

            let gfx = GfxContext::new().expect("D2D/DWrite/WIC init");
            let mut thumbs = ThumbCache::new();

            // 1. Standard Card Mode baseline visible count in 360x740 Sidebar
            let mut sb_surf = LayeredSurface::new(&gfx, 360, 740).unwrap();
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            let standard_visible = st.card_rects.len();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleCompactListMode),
                "Sidebar toolbar must expose ToggleCompactListMode button"
            );

            // 2. Compact Single-Row List Mode: dramatically higher visible density (>= 14 rows in 360x740!)
            st.settings_mgr.settings.compact_list_mode = true;
            st.bump_cards_version();
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            let compact_visible = st.card_rects.len();
            assert!(
                compact_visible >= 14 && compact_visible >= standard_visible + 5,
                "Compact list mode must show far more rows onscreen (standard={standard_visible}, compact={compact_visible})"
            );
            for &(_, r) in &st.card_rects {
                assert!(r.h <= 38.0, "Compact row height must stay compact, got {}", r.h);
            }
            // Hovering the renamed Image row exposes CardRename quick button!
            let img_row = st
                .card_rects
                .iter()
                .find(|&&(idx, _)| st.cards[idx].is_image())
                .map(|&(_, r)| r)
                .expect("visible image row");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(
                        c,
                        &mut st,
                        360.0,
                        740.0,
                        Some((img_row.x + 24.0, img_row.y + img_row.h * 0.5)),
                    );
                })
                .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| matches!(z.action, UiAction::CardRename(_))),
                "Hovering Image row in compact mode must expose CardRename button"
            );

            // 3. Centered Compact List Mode (860x580) -> 2-column dense strips
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            let mut cen_surf = LayeredSurface::new(&gfx, 860, 580).unwrap();
            cen_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                })
                .unwrap();
            assert_eq!(st.wide_cols, 2);
            assert!(
                st.card_rects.len() >= 18,
                "Centered compact mode should display >= 18 rows at 860x580, got {}",
                st.card_rects.len()
            );
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleCompactListMode),
                "Centered toolbar must expose ToggleCompactListMode button"
            );

            // 4. Universal RenameCard Overlay renders cleanly with Input + Reset + Cancel + Save hit zones
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.overlay = ActiveOverlay::RenameCard;
            st.focused = FocusedField::RenameCardInput;
            st.rename_card_input.set_text("微信收款码");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::FocusField(FocusedField::RenameCardInput)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::RenameCardSave));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::RenameCardClear));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::OverlayCancel));

            // 5. Settings search for "紧凑" isolates ToggleCompactListMode setting row
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("紧凑");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleCompactListMode),
                "Settings search '紧凑' must show Compact List Mode toggle"
            );

            // 6. Localized tooltips in zh-CN & en-US
            let dummy = crate::gfx::RectF::new(0.0, 0.0, 28.0, 28.0);
            st.settings_mgr.settings.language = "zh-CN".to_string();
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::ToggleCompactListMode, dummy)
                    .unwrap()
                    .contains("卡片")
            );
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::CardRename(1), dummy)
                    .unwrap()
                    .contains("重命名")
            );
            st.settings_mgr.settings.language = "en-US".to_string();
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::ToggleCompactListMode, dummy)
                    .unwrap()
                    .contains("card")
            );
            assert!(
                crate::widgets::tooltip_for_action(&st, &UiAction::CardRename(1), dummy)
                    .unwrap()
                    .contains("Rename")
            );

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_route_a_undo_toast_system_theme_storage_panel_and_cursor_ga() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::{LayeredSurface, ThumbCache};
        use crate::state::UiAction;
        use crate::widgets::ThemeRuntime;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_route_a_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut it = ClipboardItem {
                item_type: "Text".to_string(),
                content: "季度预算审批表".to_string(),
                summary: "季度预算审批表".to_string(),
                sha256: "ra1".to_string(),
                ..Default::default()
            };
            db.insert_item(&mut it).unwrap();

            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            st.refresh_storage_usage();

            // 1. Follow System theme reacts immediately to system_is_light_theme
            st.settings_mgr.settings.theme_mode = "System".to_string();
            st.system_is_light_theme = true;
            assert!(ThemeRuntime::from_state(&st).spec.is_light);
            st.system_is_light_theme = false;
            assert!(!ThemeRuntime::from_state(&st).spec.is_light);

            let gfx = GfxContext::new().expect("D2D/DWrite/WIC init");
            let mut thumbs = ThumbCache::new();
            let mut sb_surf = LayeredSurface::new(&gfx, 360, 740).unwrap();

            // 2. Interactive 5-second Undo Delete Toast exposes clickable UndoLastDelete button
            let backups = db.delete_items_with_backup(&[it.id]).unwrap();
            st.set_undo_delete(backups);
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::UndoLastDelete),
                "Undo Delete toast must expose clickable UndoLastDelete button"
            );

            // 3. Settings exposes Follow System theme button & Local Disk Usage cleaner button
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("跟随系统");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::SetTheme("System")),
                "Settings must expose Follow System theme option"
            );

            st.settings_search_input.set_text("空间");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::CleanOldImages),
                "Settings storage usage panel must expose CleanOldImages button"
            );

            st.settings_search_input.set_text("文件地址");
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 740.0, None);
                })
                .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleDetectTextFilePaths),
                "Settings search '文件地址' must expose ToggleDetectTextFilePaths toggle"
            );

            // 4. Cursor GA mode renders cleanly in both Compact and Wide layouts
            st.sidebar_view = SidebarView::Clipboard;
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            sb_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_sidebar(c, &mut st, 360.0, 560.0, None);
                })
                .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleCursorPanelStyle));

            st.settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            let mut wide_surf = LayeredSurface::new(&gfx, 780, 500).unwrap();
            wide_surf
                .render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_centered(c, &mut st, 780.0, 500.0, None);
                })
                .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleCursorPanelStyle));

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v496_cursor_right_center_and_hide_tray_settings_ui() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::state::UiAction;

            let tmp_dir = std::env::temp_dir().join("copybox_v496_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_anchor = "RightCenterOfCursor".to_string();
            settings_mgr.settings.show_tray_icon = true;
            settings_mgr.settings.theme_mode = "Dark".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            st.sidebar_view = SidebarView::Settings;

            let gfx = GfxContext::new().expect("GfxContext init");
            let preview_dir = PathBuf::from(r"D:\bank\.worktrees\v4.9.5\copybox-rs\target\ui_previews");
            let _ = std::fs::create_dir_all(&preview_dir);

            // 1. Settings search "居中靠右" -> exposes all 3 anchor buttons cleanly even at narrow 320 DIP
            st.settings_search_input.set_text("居中靠右");
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &preview_dir.join("v496_settings_anchor_320_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 420.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCursorAnchor("NearCursor")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCursorAnchor("RightCenterOfCursor")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCursorAnchor("CenterOnCursor")));

            // 2. Settings search "托盘" -> exposes ShowTrayIcon toggle + hint cleanly at 320 DIP
            st.settings_search_input.set_text("托盘");
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &preview_dir.join("v496_settings_tray_320_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 420.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleShowTrayIcon));

            // 3. Tiny scrollbar height clamp regression (24..36 DIP must never panic!)
            let sb = crate::widgets::compute_scrollbar_layout(
                crate::gfx::RectF::new(0.0, 0.0, 320.0, 26.0),
                0.0,
                100.0,
                false,
            );
            assert!(sb.is_some());

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }
}
