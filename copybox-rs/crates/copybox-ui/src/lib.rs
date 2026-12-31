pub mod centered_view;
pub mod context_menu;
pub mod gfx;
pub mod hud_window;
pub mod icons;
pub mod minimal_view;
pub mod multiline_input;
pub mod pin_window;
pub mod popup_menu;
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
        // Verify 100% transparency (window_opacity = 0.0): background is truly clear
        // while keeping canvas_alpha >= 1 (anti click-through) and text/icons 100% opaque.
        st.settings_mgr.settings.window_opacity = 0.0;
        let th_full_tr = crate::widgets::ThemeRuntime::from_state(&st);
        assert_eq!(th_full_tr.canvas_bg.a, 1);
        assert_eq!(th_full_tr.header_bg.a, 0);
        assert_eq!(th_full_tr.card_bg.a, 0);
        assert_eq!(th_full_tr.input_bg.a, 0);
        assert_eq!(th_full_tr.code_bg.a, 0);
        assert_eq!(th_full_tr.text_primary.a, 255);

        let (sb0_min_a, sb0_max_a, sb0_opaque_px) = gfx
            .sample_offscreen_region_alpha_stats(
                360,
                720,
                crate::gfx::RectF::new(10.0, 120.0, 340.0, 520.0),
                |c| render_sidebar(c, &mut st, 360.0, 720.0, None),
            )
            .unwrap();
        assert!(
            sb0_min_a >= 1 && sb0_min_a <= 5,
            "Sidebar 100% transparency canvas must stay nearly clear with alpha>=1 guard, got min_alpha={sb0_min_a}"
        );
        assert_eq!(sb0_max_a, 255);
        assert!(sb0_opaque_px >= 400);

        let (ct0_min_a, ct0_max_a, ct0_opaque_px) = gfx
            .sample_offscreen_region_alpha_stats(
                860,
                580,
                crate::gfx::RectF::new(16.0, 110.0, 828.0, 420.0),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();
        assert!(
            ct0_min_a >= 1 && ct0_min_a <= 5,
            "Centered 100% transparency canvas must stay nearly clear with alpha>=1 guard, got min_alpha={ct0_min_a}"
        );
        assert_eq!(ct0_max_a, 255);
        assert!(ct0_opaque_px >= 400);

        // Render Settings (with "100% (全透明)" / "0 ms (即时)" sliders) and WebDavSync modal at 100% transparency
        st.sidebar_view = SidebarView::Settings;
        st.settings_search_input.set_text("");
        gfx.render_offscreen_png(
            360,
            760,
            1.5,
            &out_dir.join("sidebar_settings_transp_100.png"),
            |c| {
                render_sidebar(c, &mut st, 360.0, 760.0, None);
            },
        )
        .unwrap();
        st.overlay = crate::state::ActiveOverlay::WebDavSync;
        let modal_th_stats = gfx
            .sample_offscreen_region_alpha_stats(
                360,
                720,
                crate::gfx::RectF::new(100.0, 260.0, 160.0, 160.0),
                |c| render_sidebar(c, &mut st, 360.0, 720.0, None),
            )
            .unwrap();
        assert!(
            modal_th_stats.0 >= 200,
            "WebDavSync modal interior must stay opaque/readable even at 100% window transparency, got min_alpha={}",
            modal_th_stats.0
        );
        st.overlay = crate::state::ActiveOverlay::None;
        st.sidebar_view = SidebarView::Clipboard;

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
            // v5.0.0: legacy System Actions compatibility tab is OFF by default!
            assert!(!settings_mgr.settings.enable_legacy_system_actions);
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_opacity = 1.0;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.memory_text = "4.6 MB".to_string();
            // Even if sidebar_view were Actions, rendering must cleanly fall back to Clipboard
            // and never emit SwitchTab(Actions) hit zones while legacy compat is OFF!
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
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SwitchTab(SidebarView::Clipboard))
                    && st
                        .hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::SwitchTab(SidebarView::Snippets)),
                "v5.0.0 unified header must expose [Clipboard | Snippets] tabs by default"
            );
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SwitchTab(SidebarView::Actions)),
                "SwitchTab(Actions) must be omitted when enable_legacy_system_actions is false"
            );
            // Blank space between tab capsule and right tools remains draggable!
            assert_eq!(
                st.hit_test(208.0, 22.0).map(|(_, z)| z.action.clone()),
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
            let max_warm_ms = if cfg!(all(debug_assertions, target_pointer_width = "32")) {
                42.0
            } else if cfg!(debug_assertions) {
                30.0
            } else {
                14.0
            };
            assert!(
                sb_warm_ms < max_warm_ms,
                "1000-item sidebar warm scroll too slow: {sb_warm_ms:.2} ms/frame (limit {max_warm_ms})"
            );
            let wide_extra = if cfg!(debug_assertions) { 12.0 } else { 8.0 };
            assert!(
                wide_avg_ms < max_warm_ms + wide_extra,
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

            // 5. Settings search for "紧凑" isolates 3-tier Card Density segmented selector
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
                    .any(|z| z.action == UiAction::SetCardDensity("Comfortable"))
                    && st
                        .hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::SetCardDensity("Compact"))
                    && st
                        .hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::SetCardDensity("SingleLine")),
                "Settings search '紧凑' must show 3-tier Card Density selector"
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
    fn test_v500_snippets_workbench_unified_tabs_and_legacy_compat() {
        use crate::state::{ActiveOverlay, FocusedField, UiAction};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_snippets_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            assert!(!settings_mgr.settings.enable_legacy_system_actions);
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_opacity = 1.0;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            st.memory_text = "1.8 MB".to_string();
            st.sidebar_view = SidebarView::Snippets;

            let gfx = GfxContext::new().expect("GfxContext::new");
            let preview_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch\v500_previews",
            );
            std::fs::create_dir_all(&preview_dir).unwrap();

            // 1. Empty Snippets state in Sidebar Dark mode
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &preview_dir.join("sidebar_snippets_empty_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::OpenNewSnippetOverlay));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SeedStarterSnippets));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SysClearClipboard));
            assert!(!st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchTab(SidebarView::Actions)));

            // 2. Seed starter snippets + pin a clipboard item, render populated Sidebar Dark
            assert_eq!(db.insert_starter_snippets("zh-CN").unwrap(), 3);
            let mut pinned_card = ClipboardItem {
                item_type: "Text".to_string(),
                content: "https://github.com/1Than499/CopyBox/releases".to_string(),
                summary: "CopyBox 官方下载页".to_string(),
                source_app: "Edge".to_string(),
                is_pinned: true,
                custom_tag: "工具".to_string(),
                ..Default::default()
            };
            db.insert_item(&mut pinned_card).unwrap();
            st.reload_all();

            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &preview_dir.join("sidebar_snippets_populated_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, Some((200.0, 185.0)));
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| matches!(z.action, UiAction::SnippetActivate(_))));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| matches!(z.action, UiAction::PinnedFavActivate(_))));

            // 3. Centered Wide Light mode with unified [Clipboard | Snippets] tabs
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &preview_dir.join("centered_snippets_wide_light.png"),
                |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchTab(SidebarView::Clipboard)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchTab(SidebarView::Snippets)));
            assert!(!st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchTab(SidebarView::Actions)));

            // 4. EditSnippet modal with Dynamic Macro Variable chips in Dark mode
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.edit_snippet_title.set_text("AI 代码审查 Prompt");
            st.edit_snippet_folder.set_text("Prompt");
            st.edit_snippet_alias.set_text("review");
            st.edit_body_input.set_text("请审查以下代码（{{date}}）：\n```\n{{clipboard}}\n```");
            st.overlay = ActiveOverlay::EditSnippet;
            st.focused = FocusedField::EditCardBody;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &preview_dir.join("centered_snippets_edit_modal_dark.png"),
                |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SnippetInsertMacro("{{date}}")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SnippetInsertMacro("{{clipboard}}")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SnippetSave));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SnippetSaveAndPaste));

            // 5. Legacy compat switch ON -> exposes 3rd [Actions] tab cleanly in BOTH Sidebar & Centered
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.enable_legacy_system_actions = true;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Snippets;
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &preview_dir.join("sidebar_legacy_compat_3tabs_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchTab(SidebarView::Actions)));

            // Settings search finds the legacy compat toggle cleanly
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("兼容");
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &preview_dir.join("sidebar_settings_legacy_compat_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleShowActionsModule));

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v500_all_new_modals_rules_settings_and_queue_group_ui() {
        use crate::state::{ActiveOverlay, FocusedField, UiAction};
        use copybox_core::auto_rules::AutoRuleItem;
        use copybox_core::models::SnippetItem;
        use copybox_core::qrcode::encode_to_matrix;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_modals_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            settings_mgr.settings.enable_text_expander = true;
            settings_mgr.settings.auto_clean_url_tracking = true;
            settings_mgr.settings.sensitive_burn_after_mins = 5;
            settings_mgr.settings.custom_auto_rules.push(AutoRuleItem {
                name: "订单号自动置顶".to_string(),
                enabled: true,
                match_keyword: r"^ORD-\d+$".to_string(),
                is_regex: true,
                action_tag: "订单".to_string(),
                action_pin: true,
                ..Default::default()
            });

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut qgrp = SnippetItem {
                snippet_type: "QueueGroup".to_string(),
                title: "连贴组：入职信息表（3 步）".to_string(),
                content: SnippetItem::encode_queue_steps(&[
                    "张小明".to_string(),
                    "13800138000".to_string(),
                    "xiaoming@copybox.dev".to_string(),
                ]),
                folder: "连贴组".to_string(),
                shortcut_alias: "form1".to_string(),
                is_pinned: true,
                ..Default::default()
            };
            db.insert_snippet(&mut qgrp).unwrap();

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            st.memory_text = "1.9 MB".to_string();

            let gfx = GfxContext::new().expect("GfxContext::new");
            let preview_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch\v500_previews",
            );
            std::fs::create_dir_all(&preview_dir).unwrap();

            // 1. Offline Card QR modal
            st.qr_text = "https://github.com/1Than499/CopyBox/releases".to_string();
            st.qr_matrix = Some(encode_to_matrix(&st.qr_text));
            st.qr_truncated = false;
            st.overlay = ActiveOverlay::CardQrCode;
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &preview_dir.join("v500_card_qr_modal_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, None);
                },
            )
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::QrCopyContent));

            // 2. AES-256 Encrypted Backup Export modal
            st.backup_pwd_mode_export = true;
            st.backup_pwd_input.set_text("secret123");
            st.overlay = ActiveOverlay::BackupPassword;
            st.focused = FocusedField::BackupPassword;
            gfx.render_offscreen_png(
                420,
                580,
                1.5,
                &preview_dir.join("v500_backup_password_modal_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 420.0, 580.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::BackupPasswordSubmitPlain));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::BackupPasswordSubmitEncrypted));

            // 3. Settings Smart Auto-Rules + Text Expander + Burn-after-reading + Custom Rules
            st.overlay = ActiveOverlay::None;
            st.focused = FocusedField::None;
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("自动");
            gfx.render_offscreen_png(
                380,
                1120,
                1.5,
                &preview_dir.join("v500_settings_auto_rules_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 380.0, 1120.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleTextExpander));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetTextExpanderPrefix(";;")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleAutoCleanUrl));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetSensitiveBurnMins(5)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::OpenAddAutoRuleOverlay));

            // Storage panel exposes VacuumDatabaseNow + General exposes ToggleHidePinnedInList
            st.settings_search_input.set_text("压缩");
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &preview_dir.join("v500_settings_vacuum_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 520.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::VacuumDatabaseNow));

            st.settings_search_input.set_text("霸屏");
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &preview_dir.join("v500_settings_hide_pinned_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 520.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleHidePinnedInList));

            // 4. Add Auto-Rule modal
            st.overlay = ActiveOverlay::AddAutoRule;
            st.focused = FocusedField::RuleName;
            gfx.render_offscreen_png(
                420,
                580,
                1.5,
                &preview_dir.join("v500_add_rule_modal_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 420.0, 580.0, None);
                },
            )
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::RuleSave));

            // 5. Snippets QueueGroup card + {{cursor}} chip + Paste Queue SaveGroup button
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Snippets;
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &preview_dir.join("v500_snippets_queue_group_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| matches!(z.action, UiAction::SnippetActivate(_))));

            st.overlay = ActiveOverlay::EditSnippet;
            gfx.render_offscreen_png(
                620,
                520,
                1.5,
                &preview_dir.join("v500_edit_snippet_cursor_chip.png"),
                |c| {
                    render_centered(c, &mut st, 620.0, 520.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SnippetInsertMacro("{{cursor}}")));

            // Paste Queue bar exposes SaveQueueAsSnippetGroup when >= 2 items
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Clipboard;
            st.paste_queue.push_back(ClipboardItem {
                id: 101,
                content: "Step 1".to_string(),
                summary: "Step 1".to_string(),
                ..Default::default()
            });
            st.paste_queue.push_back(ClipboardItem {
                id: 102,
                content: "Step 2".to_string(),
                summary: "Step 2".to_string(),
                ..Default::default()
            });
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &preview_dir.join("v500_queue_save_group_bar.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 560.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SaveQueueAsSnippetGroup));

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn render_cursor_wide_snippets_and_themed_menus_png() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::context_menu::{build_card_context_menu, build_tray_context_menu};
            use crate::popup_menu::{
                measure_popup_menu, render_popup_menu_surface, PopupMenuEntry,
            };
            use crate::state::UiAction;
            use crate::widgets::ThemeRuntime;

            let tmp_dir = std::env::temp_dir().join("copybox_v500_cursor_wide_and_menus_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            settings_mgr.settings.cursor_wide_width_dip = 420;
            settings_mgr.settings.cursor_wide_height_dip = 502;
            settings_mgr.settings.theme_mode = "Light".to_string();
            settings_mgr.settings.language = "zh-CN".to_string();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.insert_starter_snippets("zh-CN");
            let _ = db.add_custom_tag("开发", "💻");
            let _ = db.add_custom_tag("工作", "💼");

            let mut sample = ClipboardItem::default();
            sample.item_type = "Text".to_string();
            sample.content = "https://github.com/1Than499/CopyBox?utm_source=test\nline2".to_string();
            sample.source_app = "Edge".to_string();
            sample.custom_tag = "开发".to_string();
            sample.is_pinned = true;
            sample.sha256 = "menu_sample_1".to_string();
            let _ = db.insert_item(&mut sample);

            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            st.reload_all();

            let gfx = GfxContext::new().expect("GfxContext init");
            let preview_dir = PathBuf::from(r"D:\bank\copybox-rs\target\ui_previews");
            let _ = std::fs::create_dir_all(&preview_dir);

            // 1. Cursor Wide at minimum legal width 420x502 (Clipboard & Snippets tabs MUST exist & NEVER collide!)
            st.sidebar_view = SidebarView::Clipboard;
            gfx.render_offscreen_png(
                420,
                502,
                1.5,
                &preview_dir.join("v500_cursor_wide_420_clipboard_light.png"),
                |c| {
                    render_centered(c, &mut st, 420.0, 502.0, None);
                },
            )
            .unwrap();
            let clip_tab = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SwitchTab(SidebarView::Clipboard))
                .expect("Clipboard tab must be visible at Cursor Wide 420 DIP")
                .rect;
            let snip_tab = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SwitchTab(SidebarView::Snippets))
                .expect("Snippets tab must be visible at Cursor Wide 420 DIP")
                .rect;
            let lay_btn = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::ToggleCursorPanelStyle)
                .expect("Layout switch button must exist in Cursor Wide")
                .rect;
            assert!(
                snip_tab.x + snip_tab.w <= lay_btn.x - 4.0,
                "Snippets tab right ({}) must not overlap LayoutSwitch button ({})",
                snip_tab.x + snip_tab.w,
                lay_btn.x
            );
            assert!(clip_tab.w >= 54.0 && snip_tab.w >= 54.0);

            // 2. Cursor Wide at 420x502 switched to Snippets tab!
            st.sidebar_view = SidebarView::Snippets;
            gfx.render_offscreen_png(
                420,
                502,
                1.5,
                &preview_dir.join("v500_cursor_wide_420_snippets_light.png"),
                |c| {
                    render_centered(c, &mut st, 420.0, 502.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| matches!(z.action, UiAction::SnippetActivate(_))));

            // 3. Cursor Wide at 780x500 Dark mode with Snippets active
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            gfx.render_offscreen_png(
                780,
                500,
                1.5,
                &preview_dir.join("v500_cursor_wide_780_snippets_dark.png"),
                |c| {
                    render_centered(c, &mut st, 780.0, 500.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchTab(SidebarView::Snippets)));

            // 4. Unified Themed Tray Popup Menu (Dark + Light)
            let (tray_hdr, tray_entries) =
                build_tray_context_menu("zh-CN", false, false, true, false);
            let tray_metrics = measure_popup_menu(&gfx, Some(&tray_hdr), &tray_entries, 700.0);
            for (theme_name, file_name) in [
                ("Dark", "v500_tray_menu_dark.png"),
                ("Light", "v500_tray_menu_light.png"),
            ] {
                st.settings_mgr.settings.theme_mode = theme_name.to_string();
                let th = ThemeRuntime::from_state(&st);
                gfx.render_offscreen_png(
                    tray_metrics.surface_w.ceil() as u32,
                    tray_metrics.surface_h.ceil() as u32,
                    1.5,
                    &preview_dir.join(file_name),
                    |c| {
                        render_popup_menu_surface(
                            c,
                            &th,
                            Some(&tray_hdr),
                            &tray_entries,
                            &tray_metrics,
                            Some(2),
                            None,
                            0.0,
                        );
                    },
                )
                .unwrap();
            }

            // 5. Unified Themed Card Context Menu + Cascaded Submenu (Dark + Light)
            let card_entries =
                build_card_context_menu("zh-CN", &sample, &st.custom_tags, true, true, false);
            let tf_idx = card_entries
                .iter()
                .position(|e| matches!(e, PopupMenuEntry::Item(it) if !it.submenu.is_empty()))
                .expect("Card context menu must contain transform submenu");
            let sub_entries = match &card_entries[tf_idx] {
                PopupMenuEntry::Item(it) => it.submenu.clone(),
                _ => unreachable!(),
            };
            let card_metrics = measure_popup_menu(&gfx, None, &card_entries, 700.0);
            let sub_metrics = measure_popup_menu(&gfx, None, &sub_entries, 700.0);
            for (theme_name, root_file, sub_file) in [
                (
                    "Dark",
                    "v500_card_menu_dark.png",
                    "v500_card_submenu_dark.png",
                ),
                (
                    "Light",
                    "v500_card_menu_light.png",
                    "v500_card_submenu_light.png",
                ),
            ] {
                st.settings_mgr.settings.theme_mode = theme_name.to_string();
                let th = ThemeRuntime::from_state(&st);
                gfx.render_offscreen_png(
                    card_metrics.surface_w.ceil() as u32,
                    card_metrics.surface_h.ceil() as u32,
                    1.5,
                    &preview_dir.join(root_file),
                    |c| {
                        render_popup_menu_surface(
                            c,
                            &th,
                            None,
                            &card_entries,
                            &card_metrics,
                            Some(tf_idx),
                            Some(tf_idx),
                            0.0,
                        );
                    },
                )
                .unwrap();
                gfx.render_offscreen_png(
                    sub_metrics.surface_w.ceil() as u32,
                    sub_metrics.surface_h.ceil() as u32,
                    1.5,
                    &preview_dir.join(sub_file),
                    |c| {
                        render_popup_menu_surface(
                            c,
                            &th,
                            None,
                            &sub_entries,
                            &sub_metrics,
                            Some(0),
                            None,
                            0.0,
                        );
                    },
                )
                .unwrap();
            }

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

            let tmp_dir = std::env::temp_dir().join("copybox_v500_v496_sync_ui_test");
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
            let preview_dir = PathBuf::from(r"D:\bank\copybox-rs\target\ui_previews");
            let _ = std::fs::create_dir_all(&preview_dir);

            // 1. Settings search "居中靠右" -> exposes all 3 anchor buttons cleanly even at narrow 320 DIP
            st.settings_search_input.set_text("居中靠右");
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &preview_dir.join("v500_settings_anchor_320_dark.png"),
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

            // 2. Settings search "托盘" & "状态栏" -> exposes 3-way TrayIconMode segmented control
            //    (Always / HideWhenForeground / Hide) cleanly even at narrow 320 DIP (#25 + #38)
            st.settings_mgr
                .settings
                .set_tray_icon_mode("HideWhenForeground");
            for q in ["托盘", "状态栏"] {
                st.settings_search_input.set_text(q);
                gfx.render_offscreen_png(
                    320,
                    420,
                    1.5,
                    &preview_dir.join(format!("v500_settings_tray_320_{q}_dark.png")),
                    |c| {
                        render_sidebar(c, &mut st, 320.0, 420.0, None);
                    },
                )
                .unwrap();
                assert!(st
                    .hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SetTrayIconMode("Always")));
                assert!(st
                    .hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SetTrayIconMode("HideWhenForeground")));
                assert!(st
                    .hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SetTrayIconMode("Hide")));
            }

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

    #[test]
    fn test_v500_audit_ui_settings_search_qr_burn_badge_and_narrow_modals() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::context_menu::build_tray_context_menu_with_hotkey;
            use crate::popup_menu::PopupMenuEntry;
            use crate::state::{ActiveOverlay, UiAction};
            use copybox_core::qrcode::encode_to_matrix_checked;

            let tmp_dir = std::env::temp_dir().join("copybox_v500_audit_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut burning = ClipboardItem {
                item_type: "Text".to_string(),
                content: "【测试银行】登录验证码 654321".to_string(),
                sha256: "burn_ui_1".to_string(),
                ..Default::default()
            };
            let bid = db.insert_item(&mut burning).unwrap();
            let future = (chrono::Local::now() + chrono::Duration::minutes(5))
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);
            db.set_item_expires_at(bid, &future).unwrap();

            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            let gfx = GfxContext::new().expect("GfxContext init");
            let preview_dir = PathBuf::from(r"D:\bank\copybox-rs\target\ui_previews");
            let _ = std::fs::create_dir_all(&preview_dir);

            // 1. Settings search "阅后即焚" must NOT show empty-search overlay or lock scroll!
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("阅后即焚");
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &preview_dir.join("v500_audit_settings_burn_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 420.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetSensitiveBurnMins(5)));

            // 2. EditSnippet at 320 DIP must expose ALL 6 macro chips (no silent break truncation!)
            st.sidebar_view = SidebarView::Snippets;
            st.overlay = ActiveOverlay::EditSnippet;
            gfx.render_offscreen_png(
                320,
                560,
                1.5,
                &preview_dir.join("v500_audit_edit_snippet_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 560.0, None);
                },
            )
            .unwrap();
            let macro_hits = st
                .hit_zones
                .iter()
                .filter(|z| matches!(z.action, UiAction::SnippetInsertMacro(_)))
                .count();
            assert_eq!(macro_hits, 6, "All 6 macro chips must render cleanly via 2-row wrap at 320 DIP");

            // 3. BackupPassword export modal at 320 DIP: all 3 buttons MUST NOT overlap horizontally!
            st.overlay = ActiveOverlay::BackupPassword;
            st.backup_pwd_mode_export = true;
            st.backup_pwd_busy = false;
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &preview_dir.join("v500_audit_backup_pwd_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 420.0, None);
                },
            )
            .unwrap();
            let r_cancel = st
                .hit_zones
                .iter()
                .rev()
                .find(|z| z.action == UiAction::OverlayCancel)
                .unwrap()
                .rect;
            let r_plain = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::BackupPasswordSubmitPlain)
                .unwrap()
                .rect;
            let r_enc = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::BackupPasswordSubmitEncrypted)
                .unwrap()
                .rect;
            assert!(
                r_cancel.x + r_cancel.w <= r_plain.x + 0.5 && r_plain.x + r_plain.w <= r_enc.x + 0.5,
                "BackupPassword buttons overlapped at 320 DIP: cancel={r_cancel:?} plain={r_plain:?} enc={r_enc:?}"
            );

            // 4. CardQrCode with 300-byte CJK payload renders non-truncated high-version QR cleanly
            let cn_qr = "这是一段超过旧133字节限制的中文离线二维码测试文本。".repeat(4);
            let res = encode_to_matrix_checked(&cn_qr);
            assert!(!res.truncated);
            st.qr_matrix = Some(res.matrix);
            st.qr_text = res.encoded_text;
            st.qr_truncated = res.truncated;
            st.overlay = ActiveOverlay::CardQrCode;
            gfx.render_offscreen_png(
                340,
                440,
                1.5,
                &preview_dir.join("v500_audit_qr_cjk_340.png"),
                |c| {
                    render_sidebar(c, &mut st, 340.0, 440.0, None);
                },
            )
            .unwrap();

            // 5. Burning card renders countdown badge cleanly on clipboard timeline
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Clipboard;
            gfx.render_offscreen_png(
                360,
                420,
                1.5,
                &preview_dir.join("v500_audit_burn_card_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 420.0, None);
                },
            )
            .unwrap();

            // 6. Dynamic tray menu reflects custom ExternalBatch hotkey
            let (_, entries) =
                build_tray_context_menu_with_hotkey("zh-CN", false, false, false, false, Some("Ctrl+Shift+B"));
            let has_dyn = entries.iter().any(|e| match e {
                PopupMenuEntry::Item(it) => it.label.contains("Ctrl+Shift+B"),
                _ => false,
            });
            assert!(has_dyn, "Tray menu must display dynamic ExternalBatch hotkey");

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v500_pin_to_screen_all_non_file_cards_and_resizing() {
        use crate::context_menu::build_card_context_menu;
        use crate::pin_window::{
            build_pin_spec_from_card, can_pin_card_to_screen, compute_initial_pin_dip_size,
            render_pin_card_offscreen,
        };
        use crate::popup_menu::PopupMenuEntry;
        use crate::state::UiAction;
        use copybox_core::i18n::tr;
        use copybox_core::models::ClipboardItem;
        use copybox_core::theme::get_spec;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_pin_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.language = "zh-CN".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);

            let mk_item = |content: &str, kind: &str, app: &str, proc_name: &str, hash: &str| {
                let mut it = ClipboardItem {
                    item_type: kind.to_string(),
                    content: content.to_string(),
                    source_app: app.to_string(),
                    source_process: proc_name.to_string(),
                    sha256: hash.to_string(),
                    ..Default::default()
                };
                st.db.insert_item(&mut it).unwrap()
            };

            let text_id = mk_item(
                "CopyBox v5.0.0 支持把文本、代码、链接、色值和图片卡片都钉在屏幕上，并且可以自由拖动四边和四角调节大小！\n支持 Ctrl+滚轮 调节透明度、Shift+滚轮 缩放字号、滚轮平滑滚动以及一键复制。",
                "Text",
                "Notepad",
                "notepad.exe",
                "pin_ui_text_1",
            );
            let code_id = mk_item(
                "{\n  \"app\": \"CopyBox\",\n  \"version\": \"5.0.0\",\n  \"pinToScreen\": {\n    \"allNonFileCards\": true,\n    \"resizable\": \"8-direction\",\n    \"shortcuts\": [\"Ctrl+C\", \"Ctrl+0\", \"Esc\"]\n  }\n}\n// Line 9: extra scrollable line\n// Line 10: extra scrollable line\n// Line 11: extra scrollable line\n// Line 12: extra scrollable line",
                "Code",
                "VS Code",
                "Code.exe",
                "pin_ui_code_2",
            );
            let color_id = mk_item("#3B82F6", "Text", "Figma", "Figma.exe", "pin_ui_color_3");
            let file_id = mk_item(
                r"C:\Windows\notepad.exe",
                "File",
                "Explorer",
                "explorer.exe",
                "pin_ui_file_4",
            );
            st.reload_all();

            // 1. Context menu eligibility: Text / Code / Color / Image HAVE PinScreen; File does NOT
            let has_pin_menu = |it: &ClipboardItem| -> bool {
                let entries = build_card_context_menu("zh-CN", it, &[], false, false, false);
                let pin_lbl = tr("zh-CN", "MenuPinScreen");
                entries.iter().any(|e| match e {
                    PopupMenuEntry::Item(mi) => mi.label == pin_lbl,
                    _ => false,
                })
            };
            let text_item = st.cards.iter().find(|c| c.id == text_id).unwrap().clone();
            let code_item = st.cards.iter().find(|c| c.id == code_id).unwrap().clone();
            let color_item = st.cards.iter().find(|c| c.id == color_id).unwrap().clone();
            let file_item = st.cards.iter().find(|c| c.id == file_id).unwrap().clone();
            let img_item = ClipboardItem {
                id: 9999,
                item_type: "Image".to_string(),
                ..Default::default()
            };

            assert!(can_pin_card_to_screen(&text_item) && has_pin_menu(&text_item));
            assert!(can_pin_card_to_screen(&code_item) && has_pin_menu(&code_item));
            assert!(can_pin_card_to_screen(&color_item) && has_pin_menu(&color_item));
            assert!(can_pin_card_to_screen(&img_item) && has_pin_menu(&img_item));
            assert!(!can_pin_card_to_screen(&file_item) && !has_pin_menu(&file_item));

            let gfx = GfxContext::new().unwrap();
            let preview_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("target")
                .join("ui_previews");
            std::fs::create_dir_all(&preview_dir).unwrap();

            // 2. Card hover bar: Text card has CardPinScreen; File card does NOT
            // First pass without hover to find card rects (use 700px height so all 4 cards are visible)
            gfx.render_offscreen_png(
                360,
                700,
                1.5,
                &preview_dir.join("v500_pin_hover_card_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 700.0, None);
                },
            )
            .unwrap();
            let text_idx = st.cards.iter().position(|c| c.id == text_id).unwrap();
            let file_idx = st.cards.iter().position(|c| c.id == file_id).unwrap();
            let text_rect = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::SelectCard(text_idx))
                .unwrap()
                .rect;
            let file_rect = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::SelectCard(file_idx))
                .unwrap()
                .rect;

            // Hover Text card -> must expose CardPinScreen(text_id)
            gfx.render_offscreen_png(
                360,
                700,
                1.5,
                &preview_dir.join("v500_pin_hover_card_360.png"),
                |c| {
                    render_sidebar(
                        c,
                        &mut st,
                        360.0,
                        700.0,
                        Some((text_rect.x + 24.0, text_rect.y + 20.0)),
                    );
                },
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::CardPinScreen(text_id)),
                "Text card hover bar must include CardPinScreen button"
            );

            // Hover File card -> must NOT expose CardPinScreen(file_id)
            gfx.render_offscreen_png(
                360,
                700,
                1.5,
                &tmp_dir.join("hover_file.png"),
                |c| {
                    render_sidebar(
                        c,
                        &mut st,
                        360.0,
                        700.0,
                        Some((file_rect.x + 24.0, file_rect.y + 20.0)),
                    );
                },
            )
            .unwrap();
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::CardPinScreen(file_id)),
                "File card hover bar must NOT include CardPinScreen button"
            );

            // Compact single-row mode check as well
            st.settings_mgr.settings.compact_list_mode = true;
            gfx.render_offscreen_png(360, 460, 1.5, &tmp_dir.join("compact_probe.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 460.0, None);
            })
            .unwrap();
            let c_text_r = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::SelectCard(text_idx))
                .unwrap()
                .rect;
            let c_file_r = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::SelectCard(file_idx))
                .unwrap()
                .rect;
            gfx.render_offscreen_png(360, 460, 1.5, &tmp_dir.join("compact_text.png"), |c| {
                render_sidebar(
                    c,
                    &mut st,
                    360.0,
                    460.0,
                    Some((c_text_r.x + 24.0, c_text_r.y + 14.0)),
                );
            })
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::CardPinScreen(text_id)),
                "Compact text row must include CardPinScreen button"
            );
            gfx.render_offscreen_png(360, 460, 1.5, &tmp_dir.join("compact_file.png"), |c| {
                render_sidebar(
                    c,
                    &mut st,
                    360.0,
                    460.0,
                    Some((c_file_r.x + 24.0, c_file_r.y + 14.0)),
                );
            })
            .unwrap();
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::CardPinScreen(file_id)),
                "Compact file row must NOT include CardPinScreen button"
            );

            // 3. Render floating pinned cards at multiple resized dimensions & themes
            let dark_spec = get_spec("Dark");
            let light_spec = get_spec("Light");

            let text_pin = build_pin_spec_from_card(&text_item, false, dark_spec, "zh-CN", 100)
                .expect("text pin spec");
            let (tw, th) = compute_initial_pin_dip_size(&gfx, &text_pin);
            assert!(tw >= 240.0 && th >= 112.0);
            gfx.render_offscreen_png(
                360,
                190,
                1.5,
                &preview_dir.join("v500_pin_text_dark_360x190.png"),
                |c| {
                    render_pin_card_offscreen(c, text_pin.clone(), 360.0, 190.0, true, 0.0, 1.0, false);
                },
            )
            .unwrap();

            // Resized narrow text pin -> reflows & shows scrollbar cleanly
            gfx.render_offscreen_png(
                210,
                125,
                1.5,
                &preview_dir.join("v500_pin_text_narrow_210x125.png"),
                |c| {
                    render_pin_card_offscreen(c, text_pin, 210.0, 125.0, true, 24.0, 1.0, false);
                },
            )
            .unwrap();

            // Resized Light-theme Code pin with syntax highlighting & vertical scroll
            let code_pin = build_pin_spec_from_card(&code_item, false, light_spec, "zh-CN", 100)
                .expect("code pin spec");
            gfx.render_offscreen_png(
                420,
                220,
                1.5,
                &preview_dir.join("v500_pin_code_light_420x220.png"),
                |c| {
                    render_pin_card_offscreen(c, code_pin, 420.0, 220.0, true, 18.0, 1.0, false);
                },
            )
            .unwrap();

            // Color swatch pin with copied flash badge
            let color_pin = build_pin_spec_from_card(&color_item, false, dark_spec, "zh-CN", 100)
                .expect("color pin spec");
            gfx.render_offscreen_png(
                300,
                156,
                1.5,
                &preview_dir.join("v500_pin_color_dark_300x156.png"),
                |c| {
                    render_pin_card_offscreen(c, color_pin.clone(), 300.0, 156.0, true, 0.0, 1.0, true);
                },
            )
            .unwrap();

            // Verify TRUE per-pixel alpha rounded corners: all 4 outer corners MUST be alpha == 0 & center == 255!
            let corners_color = gfx
                .sample_offscreen_corner_alphas(300, 156, |c| {
                    render_pin_card_offscreen(c, color_pin, 300.0, 156.0, false, 0.0, 1.0, false);
                })
                .unwrap();
            assert_eq!(
                corners_color,
                [0, 0, 0, 0, 255],
                "Pinned card outer corners must be fully transparent (true R-corners) and interior opaque, got {corners_color:?}"
            );

            // Verify Image pin card ALSO renders with true transparent R-corners!
            let sample_img = preview_dir.join("v500_pin_color_dark_300x156.png");
            let img_pin = crate::pin_window::PinCardSpec {
                source_card_id: None,
                title: "Image".to_string(),
                badge_label: "图片".to_string(),
                content: crate::pin_window::PinContent::Image {
                    path: sample_img,
                    orig_w: 300,
                    orig_h: 156,
                },
                masked_text: None,
                is_masked: false,
                spec: dark_spec,
                lang: "zh-CN".to_string(),
                font_size_percent: 100,
                scale_mode: copybox_core::models::UiScaleMode::TextOnly,
                clip_suppressor: None,
            };
            gfx.render_offscreen_png(
                308,
                164,
                1.5,
                &preview_dir.join("v500_pin_image_rounded_308x164.png"),
                |c| {
                    render_pin_card_offscreen(c, img_pin.clone(), 308.0, 164.0, true, 0.0, 1.0, false);
                },
            )
            .unwrap();
            let corners_img = gfx
                .sample_offscreen_corner_alphas(308, 164, |c| {
                    render_pin_card_offscreen(c, img_pin, 308.0, 164.0, false, 0.0, 1.0, false);
                })
                .unwrap();
            assert_eq!(
                corners_img,
                [0, 0, 0, 0, 255],
                "Pinned image outer corners must be fully transparent (true R-corners) and interior opaque, got {corners_img:?}"
            );

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v500_direction_a_card_layout_density_and_row_adaptive_grid() {
        use crate::centered_view::render_centered;
        use crate::state::UiAction;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_card_layout_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.language = "zh-CN".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            settings_mgr.settings.window_opacity = 1.0;

            // Verify legacy compact_list_mode migration, 3-tier API & toolbar 3-way cycle
            settings_mgr.settings.compact_list_mode = true;
            assert_eq!(settings_mgr.settings.effective_card_density(), "SingleLine");
            assert_eq!(settings_mgr.settings.next_card_density(), "Comfortable");
            settings_mgr.settings.set_card_density("Comfortable");
            assert_eq!(settings_mgr.settings.next_card_density(), "Compact");
            settings_mgr.settings.set_card_density("Compact");
            assert!(!settings_mgr.settings.compact_list_mode);
            assert_eq!(settings_mgr.settings.effective_card_density(), "Compact");
            assert_eq!(settings_mgr.settings.next_card_density(), "SingleLine");
            settings_mgr.settings.set_card_density("Comfortable");
            assert_eq!(settings_mgr.settings.effective_card_density(), "Comfortable");

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);

            let mk = |content: &str,
                      kind: &str,
                      app: &str,
                      pinned: bool,
                      tag: &str,
                      hash: &str| {
                let mut it = ClipboardItem {
                    item_type: kind.to_string(),
                    content: content.to_string(),
                    source_app: app.to_string(),
                    is_pinned: false,
                    custom_tag: tag.to_string(),
                    sha256: hash.to_string(),
                    ..Default::default()
                };
                let id = st.db.insert_item(&mut it).unwrap();
                if pinned {
                    let _ = st.db.toggle_pin(id);
                }
                if !tag.is_empty() {
                    let _ = st.db.set_item_custom_tag(id, tag);
                }
                id
            };
            let _ = st.db.add_custom_tag("开发", "💻");

            // Insert in reverse display order (newest non-pinned first; pinned cards at top)
            let _id_file = mk(
                r"C:\Windows\notepad.exe",
                "File",
                "Explorer",
                false,
                "",
                "lay_file",
            );
            let _id_color = mk("#3B82F6", "Text", "Figma", false, "", "lay_color");
            let _id_code = mk(
                "{\n  \"layout\": \"Direction-A\",\n  \"adaptiveRows\": true,\n  \"density\": [\"Comfortable\", \"Compact\", \"SingleLine\"]\n}",
                "Code",
                "VS Code",
                false,
                "开发",
                "lay_code",
            );
            let _id_url = mk(
                "https://github.com/1Than499/CopyBox",
                "Text",
                "Edge",
                false,
                "",
                "lay_url",
            );
            let id_short2 = mk("生产力工具", "Text", "WeChat", false, "", "lay_short2");
            let id_short1 = mk("剪贴板效率天花板", "Text", "Notion", false, "", "lay_short1");
            let id_pin_long = mk(
                "CopyBox v5.0.0 采用正文置顶 + 轻底栏结构：扫读效率最高，悬停右上角浮出操作栏，底部元数据与 [1..9] 角标完全静止不闪烁！",
                "Text",
                "Notepad",
                true,
                "开发",
                "lay_pin_long",
            );
            let _ = (id_short1, id_short2, id_pin_long);
            st.reload_all();

            let gfx = GfxContext::new().unwrap();
            let preview_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("..")
                .join("target")
                .join("ui_previews");
            std::fs::create_dir_all(&preview_dir).unwrap();

            // 1. Sidebar Comfortable (360 DIP) with hover on card #1 (verifies floating hover toolbar + stable footer!)
            gfx.render_offscreen_png(
                360,
                760,
                1.5,
                &preview_dir.join("v500_layout_sidebar_comfortable_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 760.0, None);
                },
            )
            .unwrap();
            let card1_r = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SelectCard(1))
                .unwrap()
                .rect;
            gfx.render_offscreen_png(
                360,
                760,
                1.5,
                &preview_dir.join("v500_layout_sidebar_comfortable_360.png"),
                |c| {
                    render_sidebar(
                        c,
                        &mut st,
                        360.0,
                        760.0,
                        Some((card1_r.x + 28.0, card1_r.y + 18.0)),
                    );
                },
            )
            .unwrap();
            let sb_comf_total = st.sidebar_total_h;

            // 2. Sidebar Compact (360 DIP) — must be noticeably tighter than Comfortable
            st.settings_mgr.settings.set_card_density("Compact");
            gfx.render_offscreen_png(
                360,
                760,
                1.5,
                &preview_dir.join("v500_layout_sidebar_compact_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 760.0, None);
                },
            )
            .unwrap();
            let sb_comp_total = st.sidebar_total_h;
            assert!(
                sb_comp_total + 40.0 < sb_comf_total,
                "Compact density ({sb_comp_total}) must be significantly tighter than Comfortable ({sb_comf_total})"
            );

            // 3. Wide 2-Column Row-Adaptive Grid (780 DIP, Comfortable)
            st.settings_mgr.settings.set_card_density("Comfortable");
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            gfx.render_offscreen_png(
                780,
                560,
                1.5,
                &preview_dir.join("v500_layout_wide_2col_adaptive_780.png"),
                |c| {
                    render_centered(c, &mut st, 780.0, 560.0, None);
                },
            )
            .unwrap();
            assert_eq!(st.wide_cols, 2);
            assert!(st.wide_row_heights.len() >= 3);
            // Row heights must adapt to row content (NOT fixed 122px!)
            let min_row_h = st
                .wide_row_heights
                .iter()
                .copied()
                .fold(f32::INFINITY, f32::min);
            let max_row_h = st
                .wide_row_heights
                .iter()
                .copied()
                .fold(0.0f32, f32::max);
            assert!(
                min_row_h < 78.0 && max_row_h > min_row_h + 12.0,
                "Wide grid rows must adapt to content: rows={:?}",
                st.wide_row_heights
            );
            let wide_comf_total = st.wide_total_h;

            // Compact wide grid must be even tighter
            st.settings_mgr.settings.set_card_density("Compact");
            gfx.render_offscreen_png(780, 560, 1.5, &tmp_dir.join("wide_compact.png"), |c| {
                render_centered(c, &mut st, 780.0, 560.0, None);
            })
            .unwrap();
            assert!(st.wide_total_h + 20.0 < wide_comf_total);

            // 4. Cursor Wide 1-column Light Theme (420 DIP) — adaptive single-column height (zero 122px empty gap!)
            st.settings_mgr.settings.set_card_density("Comfortable");
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            gfx.render_offscreen_png(
                420,
                560,
                1.5,
                &preview_dir.join("v500_layout_wide_1col_420_light.png"),
                |c| {
                    render_centered(c, &mut st, 420.0, 560.0, None);
                },
            )
            .unwrap();
            assert_eq!(st.wide_cols, 1);
            assert!(
                st.wide_row_heights.iter().any(|&h| h <= 60.0),
                "Short 1-line cards in 420 DIP wide mode must shrink cleanly (rows={:?})",
                st.wide_row_heights
            );

            // 5. Settings 3-tier Card Density pill at 320 DIP
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("密度");
            gfx.render_offscreen_png(
                320,
                320,
                1.5,
                &preview_dir.join("v500_layout_settings_density_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 320.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCardDensity("Comfortable")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCardDensity("Compact")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCardDensity("SingleLine")));

            // 6. Settings Ditto import search & render at 320 DIP (Dark + Light)
            st.settings_scroll_y = 0.0;
            st.settings_search_input.set_text("ditto");
            let ditto_out = std::env::var_os("COPYBOX_DITTO_PREVIEW_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| tmp_dir.clone());
            let _ = std::fs::create_dir_all(&ditto_out);
            gfx.render_offscreen_png(
                320,
                400,
                1.5,
                &ditto_out.join("v500_settings_ditto_dark_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 400.0, None);
                },
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ImportDitto),
                "Searching 'ditto' in Settings must surface UiAction::ImportDitto"
            );

            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.language = "en-US".to_string();
            st.ditto_import_busy = true;
            gfx.render_offscreen_png(
                320,
                400,
                1.5,
                &ditto_out.join("v500_settings_ditto_light_busy_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 400.0, None);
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
    fn test_v500_p1_settings_anchors_rule_edit_and_snippet_alias_conflict() {
        use copybox_core::auto_rules::AutoRuleItem;
        use copybox_core::models::SnippetItem;
        use crate::state::{ActiveOverlay, UiAction};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_p1_polish_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.language = "zh-CN".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            settings_mgr.settings.text_expander_prefix = ";;".to_string();
            settings_mgr.settings.custom_auto_rules.push(AutoRuleItem {
                name: "工作链接清洗".to_string(),
                enabled: true,
                match_process: "chrome, msedge".to_string(),
                match_keyword: "utm_".to_string(),
                is_regex: false,
                action_tag: "链接".to_string(),
                action_clean_url: true,
                action_pin: false,
                action_burn_mins: 0,
                ..Default::default()
            });

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut s1 = SnippetItem {
                title: "公司邮箱".to_string(),
                content: "dev@copybox.local".to_string(),
                folder: "工作".to_string(),
                shortcut_alias: "email".to_string(),
                ..Default::default()
            };
            let s1_id = db.insert_snippet(&mut s1).unwrap();

            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            let gfx = GfxContext::new().unwrap();
            let out_dir = std::env::var_os("COPYBOX_P1_PREVIEW_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| tmp_dir.clone());
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Settings 6-section anchor strip (Dark zh-CN + Light en-US)
            st.sidebar_view = SidebarView::Settings;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                320,
                560,
                1.5,
                &out_dir.join("v500_p1_settings_anchors_dark_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 560.0, None);
                },
            )
            .unwrap();
            for idx in 0..6 {
                assert!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::JumpSettingsSection(idx)),
                    "Missing JumpSettingsSection({idx}) hit zone"
                );
            }
            // Jump straight to Rules tab (idx=3), scroll to bottom card, and verify Edit + Delete hit zones
            st.settings_active_tab = 3;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                320,
                560,
                1.5,
                &out_dir.join("v500_p1_settings_rules_section_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 560.0, None);
                },
            )
            .unwrap();
            st.settings_scroll_y = st.settings_max_scroll;
            gfx.render_offscreen_png(
                320,
                560,
                1.5,
                &out_dir.join("v500_p1_settings_rules_section_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 560.0, None);
                },
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::OpenEditAutoRuleOverlay(0)),
                "Rule row must expose UiAction::OpenEditAutoRuleOverlay(0)"
            );
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::DeleteAutoRule(0)),
                "Rule row must expose UiAction::DeleteAutoRule(0)"
            );

            // Light English anchor bar check
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.language = "en-US".to_string();
            st.settings_active_tab = 0;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &out_dir.join("v500_p1_settings_anchors_light_en_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 420.0, None);
                },
            )
            .unwrap();

            // 2. Auto-rule Edit modal render (Dark zh-CN)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.language = "zh-CN".to_string();
            st.edit_auto_rule_idx = Some(0);
            st.add_rule_name.set_text("工作链接清洗");
            st.add_rule_proc.set_text("chrome, msedge");
            st.add_rule_keyword.set_text("utm_");
            st.add_rule_tag.set_text("链接");
            st.add_rule_clean_url = true;
            st.overlay = ActiveOverlay::AddAutoRule;
            gfx.render_offscreen_png(
                340,
                440,
                1.5,
                &out_dir.join("v500_p1_rule_edit_modal_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 340.0, 440.0, None);
                },
            )
            .unwrap();

            // 3. Snippet alias normalization, cross-folder conflict detection & EditSnippet modal
            assert_eq!(st.normalize_snippet_alias(";;email"), "email");
            assert_eq!(st.normalize_snippet_alias("/Email"), "Email");
            // Conflict for new snippet (ignore_id = None), case-insensitive & prefix-stripped
            assert_eq!(
                st.find_conflicting_snippet_alias(";;EMAIL", None),
                Some("公司邮箱")
            );
            // Editing the same snippet itself is NOT a conflict
            assert_eq!(
                st.find_conflicting_snippet_alias("email", Some(s1_id)),
                None
            );
            assert_eq!(st.find_conflicting_snippet_alias("unique_alias", None), None);

            st.overlay = ActiveOverlay::EditSnippet;
            st.edit_snippet_id = None;
            st.edit_snippet_title.set_text("新邮件模板");
            st.edit_snippet_folder.set_text("个人");
            st.edit_snippet_alias.set_text(";;email");
            st.edit_body_input.set_text("你好，{{cursor}}");
            gfx.render_offscreen_png(
                340,
                480,
                1.5,
                &out_dir.join("v500_p1_snippet_conflict_modal_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 340.0, 480.0, None);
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
    fn test_v500_p2_full_matrix_visual_audit() {
        use copybox_core::models::{ClipboardItem, SnippetItem};
        use copybox_core::theme::get_spec;
        use crate::centered_view::render_centered;
        use crate::pin_window::{build_pin_spec_from_card, render_pin_card_offscreen};
        use crate::state::{ActiveOverlay, SidebarView, UiAction};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_p2_full_matrix");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let sample_file = tmp_dir.join("Q4_产品发布会方案.pdf");
            std::fs::write(&sample_file, b"%PDF-1.7 sample").unwrap();
            // Pre-seed local settings.json so load_with_root never migrates host LocalAppData clips into test/showcase renders!
            std::fs::write(tmp_dir.join("settings.json"), "{}").unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.language = "zh-CN".to_string();
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            settings_mgr.settings.auto_mask_sensitive_data = true;
            settings_mgr.settings.set_card_density("Comfortable");

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.add_custom_tag("工作", "💼");
            let _ = db.add_custom_tag("开发", "⚡");
            let _ = db.add_custom_tag("设计", "🎨");

            let burn_exp = (chrono::Local::now() + chrono::Duration::minutes(5))
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);

            let seed_cards = [
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "https://github.com/1Than499/CopyBox/releases".to_string(),
                    summary: "CopyBox 官方发布页".to_string(),
                    source_app: "Chrome".to_string(),
                    is_pinned: true,
                    custom_tag: "工作".to_string(),
                    char_count: 44,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Code".to_string(),
                    content: "{\n  \"app\": \"CopyBox\",\n  \"version\": \"5.0.0\",\n  \"offline\": true,\n  \"memory_mb\": 0.21\n}"
                        .to_string(),
                    summary: "v5.0.0 发布配置".to_string(),
                    source_app: "VS Code".to_string(),
                    custom_tag: "开发".to_string(),
                    char_count: 82,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "sk-proj-9a8b7c6d5e4f3a2b1c0d9e8f7a6b".to_string(),
                    summary: "sk-proj-9a8b7c6d5e4f3a2b1c0d9e8f7a6b".to_string(),
                    source_app: "Terminal".to_string(),
                    char_count: 36,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "#3B82F6".to_string(),
                    summary: "#3B82F6".to_string(),
                    source_app: "Figma".to_string(),
                    custom_tag: "设计".to_string(),
                    char_count: 7,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "File".to_string(),
                    content: sample_file.to_string_lossy().into_owned(),
                    summary: "[文件] Q4_产品发布会方案.pdf".to_string(),
                    source_app: "Explorer".to_string(),
                    custom_tag: "工作".to_string(),
                    char_count: 28,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "CopyBox v5.0.0 采用纯 Rust + Direct2D 1.1 渲染，支持常用短语工作台、全局缩写快输、真圆角钉屏与 Ditto 只读迁移。"
                        .to_string(),
                    summary: "CopyBox v5.0.0 核心简介".to_string(),
                    source_app: "Notion".to_string(),
                    char_count: 66,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Code".to_string(),
                    content: "cargo build -p copybox-app --release\n# Single-file 3.91 MB · 0.21 MB idle RAM"
                        .to_string(),
                    summary: "Release 构建命令".to_string(),
                    source_app: "Windows Terminal".to_string(),
                    custom_tag: "开发".to_string(),
                    char_count: 76,
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "支持从 Ditto.db 100% 离线只读迁移历史剪贴板、图片与分组标签，自动去重且绝不改动原库。"
                        .to_string(),
                    summary: "Ditto 一键无缝迁移".to_string(),
                    source_app: "CopyBox".to_string(),
                    custom_tag: "工作".to_string(),
                    char_count: 54,
                    ..Default::default()
                },
            ];
            let mut inserted_ids = Vec::new();
            for mut item in seed_cards {
                let id = db.insert_item(&mut item).unwrap();
                inserted_ids.push(id);
            }
            // Attach a live burn-after-reading countdown to the API key card
            let _ = db.set_item_expires_at(inserted_ids[2], &burn_exp);

            // Seed realistic Snippets (normal + macro + queue group)
            for mut sn in [
                SnippetItem {
                    title: "日报模板".to_string(),
                    content: "【工作日报 {{date}}】\n1. 已完成：{{cursor}}\n2. 明日计划：".to_string(),
                    folder: "工作".to_string(),
                    shortcut_alias: "daily".to_string(),
                    is_pinned: true,
                    use_count: 18,
                    ..Default::default()
                },
                SnippetItem {
                    title: "常用邮箱签名".to_string(),
                    content: "Best regards,\nCopyBox Team ({{year}})".to_string(),
                    folder: "工作".to_string(),
                    shortcut_alias: "sig".to_string(),
                    use_count: 9,
                    ..Default::default()
                },
                SnippetItem {
                    snippet_type: "QueueGroup".to_string(),
                    title: "报销单连续填表队列".to_string(),
                    content: r#"["张明","研发中心","{{date}}","差旅补贴"]"#.to_string(),
                    folder: "填表".to_string(),
                    shortcut_alias: "".to_string(),
                    use_count: 5,
                    ..Default::default()
                },
            ] {
                let _ = db.insert_snippet(&mut sn);
            }

            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            let gfx = GfxContext::new().unwrap();
            let out_dir = std::env::var_os("COPYBOX_P2_AUDIT_DIR")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| tmp_dir.clone());
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Sidebar Dark Comfortable (360x680) with hover toolbar on card 0
            st.sidebar_view = SidebarView::Clipboard;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.language = "zh-CN".to_string();
            st.settings_mgr.settings.set_card_density("Comfortable");
            gfx.render_offscreen_png(
                360,
                680,
                1.5,
                &out_dir.join("01_sidebar_dark_comfortable_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 680.0, Some((240.0, 178.0)));
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleCompactListMode));

            // 2. Sidebar Light Compact (360x680)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.set_card_density("Compact");
            gfx.render_offscreen_png(
                360,
                680,
                1.5,
                &out_dir.join("02_sidebar_light_compact_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 680.0, None);
                },
            )
            .unwrap();

            // 3. Sidebar Dark SingleLine (360x620)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.set_card_density("SingleLine");
            gfx.render_offscreen_png(
                360,
                620,
                1.5,
                &out_dir.join("03_sidebar_dark_singleline_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 620.0, None);
                },
            )
            .unwrap();

            // 4. Centered Wide Dark Comfortable (860x580)
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.set_card_density("Comfortable");
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &out_dir.join("04_centered_wide_dark_860x580.png"),
                |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                },
            )
            .unwrap();

            // 5. Centered Wide Light English Compact (860x580)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.language = "en-US".to_string();
            st.settings_mgr.settings.set_card_density("Compact");
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &out_dir.join("05_centered_wide_light_en_860x580.png"),
                |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                },
            )
            .unwrap();

            // 6. Cursor Wide minimum width boundary (420x480 Dark zh-CN)
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.language = "zh-CN".to_string();
            st.settings_mgr.settings.set_card_density("Comfortable");
            gfx.render_offscreen_png(
                420,
                480,
                1.5,
                &out_dir.join("06_cursor_wide_420_narrow_edge.png"),
                |c| {
                    render_centered(c, &mut st, 420.0, 480.0, None);
                },
            )
            .unwrap();

            // 7. Snippets Workbench Dark Sidebar (360x640)
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Snippets;
            st.refresh_snippets();
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &out_dir.join("07_snippets_workbench_dark_360.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 640.0, None);
                },
            )
            .unwrap();

            // 8. Snippets Workbench Light Wide (760x540)
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            gfx.render_offscreen_png(
                760,
                540,
                1.5,
                &out_dir.join("08_snippets_workbench_light_wide_760.png"),
                |c| {
                    render_centered(c, &mut st, 760.0, 540.0, None);
                },
            )
            .unwrap();

            // 9. Centered Settings Drawer Overlay (860x580 Dark)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.sidebar_view = SidebarView::Clipboard;
            st.overlay = ActiveOverlay::CenteredSettings;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &out_dir.join("09_centered_settings_overlay_860x580.png"),
                |c| {
                    render_centered(c, &mut st, 860.0, 580.0, None);
                },
            )
            .unwrap();
            for idx in 0..6 {
                assert!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::JumpSettingsSection(idx)),
                    "Centered Settings drawer must expose JumpSettingsSection({idx})"
                );
            }

            // 10. Hotkeys Customizer Drawer (340x580 Dark)
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Hotkeys;
            st.hotkeys_scroll_y = 0.0;
            gfx.render_offscreen_png(
                340,
                580,
                1.5,
                &out_dir.join("10_hotkeys_drawer_dark_340.png"),
                |c| {
                    render_sidebar(c, &mut st, 340.0, 580.0, None);
                },
            )
            .unwrap();

            // 11. Empty Search State at narrowest 320x480 Dark
            st.sidebar_view = SidebarView::Clipboard;
            st.search_input.set_text("zzz_no_such_item_999");
            st.refresh_cards();
            gfx.render_offscreen_png(
                320,
                480,
                1.5,
                &out_dir.join("11_empty_states_dark_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 480.0, None);
                },
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .filter(|z| z.action == UiAction::ClearSearch)
                    .count()
                    >= 2,
                "Empty search state must provide a centered ClearSearch action pill in addition to search-box X"
            );

            // 12. Pinned-to-Screen Code Card with true R-corners (360x230 Dark hovered)
            let code_card = ClipboardItem {
                item_type: "Code".to_string(),
                content: "pub fn copybox_v5() -> &'static str {\n    \"100% Offline · 0.21 MB RAM · Pure Rust\"\n}"
                    .to_string(),
                summary: "v5.0.0 钉屏代码片段".to_string(),
                source_app: "VS Code".to_string(),
                ..Default::default()
            };
            let pin_spec = build_pin_spec_from_card(
                &code_card,
                false,
                get_spec("Dark"),
                "zh-CN",
                100,
            )
            .unwrap();
            gfx.render_offscreen_png(
                360,
                220,
                1.5,
                &out_dir.join("12_pin_code_card_dark_360.png"),
                |c| {
                    render_pin_card_offscreen(c, pin_spec, 360.0, 220.0, true, 0.0, 1.0, false);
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
    fn test_v500_search_box_mouse_hit_test_and_drag_selection() {
        use crate::state::FocusedField;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_search_drag_sel_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            std::fs::write(tmp_dir.join("settings.json"), "{}").unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            let gfx = GfxContext::new().unwrap();

            st.focused = FocusedField::Search;
            st.search_input.set_text("你好CopyBox🚀搜索");
            gfx.render_offscreen_png(
                360,
                400,
                1.5,
                &tmp_dir.join("search_sel_1.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 400.0, None);
                },
            )
            .unwrap();

            let layout = st
                .text_field_layout(FocusedField::Search)
                .expect("Search input must record TextFieldLayout during render");
            assert!(!layout.multiline);
            assert!(layout.text_rect.w > 80.0);

            // Hit-test exact character boundaries across CJK, ASCII, and Emoji
            let text = st.search_input.text.clone();
            let c0 = gfx.hit_test_text_input(&text, layout.role, -4.0, 8.0, layout.text_rect.w, false);
            assert_eq!(c0, 0);

            let x_after_cjk = gfx.measure_text_width("你好", layout.role);
            let x_after_ascii = gfx.measure_text_width("你好CopyBox", layout.role);
            let ci_start = gfx.hit_test_text_input(
                &text,
                layout.role,
                x_after_cjk + 0.5,
                8.0,
                layout.text_rect.w,
                false,
            );
            let ci_end = gfx.hit_test_text_input(
                &text,
                layout.role,
                x_after_ascii + 0.5,
                8.0,
                layout.text_rect.w,
                false,
            );
            assert_eq!(ci_start, 2);
            assert_eq!(ci_end, 9);

            // Simulate mouse-down at ci_start and mouse-drag to ci_end -> selects "CopyBox"
            st.search_input.set_cursor(ci_start, false);
            st.search_input.set_cursor(ci_end, true);
            assert_eq!(st.search_input.selected_text(), Some("CopyBox"));

            // Simulate dragging past right edge -> selects through end including Emoji & CJK
            let ci_far_right = gfx.hit_test_text_input(
                &text,
                layout.role,
                layout.text_rect.w + 100.0,
                8.0,
                layout.text_rect.w,
                false,
            );
            assert_eq!(ci_far_right, text.chars().count());
            st.search_input.set_cursor(ci_far_right, true);
            assert_eq!(st.search_input.selected_text(), Some("CopyBox🚀搜索"));

            // Long text activates horizontal scroll cleanly without overflow
            st.search_input.set_text(
                "https://github.com/1Than499/CopyBox/releases/download/v5.0.0/CopyBox-v5.0.0-Windows-x64.zip",
            );
            gfx.render_offscreen_png(
                320,
                320,
                1.5,
                &tmp_dir.join("search_sel_long.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 320.0, None);
                },
            )
            .unwrap();
            let long_layout = st.text_field_layout(FocusedField::Search).unwrap();
            assert!(
                long_layout.scroll_x > 20.0,
                "Long focused search query must scroll horizontally (scroll_x={})",
                long_layout.scroll_x
            );

            // Ultra-long single-line text (> 4096 DIP) must never truncate hit-testing or width!
            let ultra_long = "CopyBox_UltraLong_Token_1234567890_".repeat(25);
            let ultra_w = gfx.measure_text_width(&ultra_long, long_layout.role);
            assert!(
                ultra_w > 4500.0,
                "measure_text_width must measure beyond legacy 4096 DIP cap (got {ultra_w})"
            );
            let ultra_end = gfx.hit_test_text_input(
                &ultra_long,
                long_layout.role,
                ultra_w - 1.0,
                8.0,
                long_layout.text_rect.w,
                false,
            );
            assert_eq!(ultra_end, ultra_long.chars().count());

            // Multiline Scratchpad soft-wrap: hit-testing, caret Y, and range selection must align on wrapped line 2+
            let out_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);
            st.scratchpad_expanded = true;
            st.focused = FocusedField::Scratchpad;
            let wrapped_note = "这是一段没有换行的超长便签测试内容CopyBox_v500_SoftWrapSelection_用于验证第二行拖拽选区和光标精准对齐";
            st.scratchpad_input.set_text(wrapped_note);
            st.scratchpad_input.set_cursor(26, false);
            st.scratchpad_input.set_cursor(48, true);
            gfx.render_offscreen_png(
                320,
                420,
                1.5,
                &out_dir.join("scratchpad_softwrap_sel_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 420.0, None);
                },
            )
            .unwrap();
            let sp_layout = st
                .text_field_layout(FocusedField::Scratchpad)
                .expect("Scratchpad must record TextFieldLayout");
            assert!(sp_layout.multiline);
            let ml = gfx
                .create_text_input_multiline_layout(wrapped_note, sp_layout.role, sp_layout.text_rect.w)
                .expect("multiline layout");
            let (_, caret_y, _) = GfxContext::caret_pos_in_layout(&ml, wrapped_note, 48)
                .expect("caret_pos_in_layout");
            assert!(
                caret_y > 12.0,
                "Soft-wrapped caret at char 48 must advance onto wrapped line 2+ (caret_y={caret_y})"
            );
            let hit_line2 = gfx.hit_test_text_input(
                wrapped_note,
                sp_layout.role,
                40.0,
                caret_y + 4.0,
                sp_layout.text_rect.w,
                true,
            );
            assert!(
                hit_line2 > 15 && hit_line2 < wrapped_note.chars().count(),
                "Clicking wrapped line 2 must hit an interior char on line 2+ (got {hit_line2})"
            );

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v500_lan_fixed_token_overlay_render() {
        use crate::state::{ActiveOverlay, FocusedField, UiAction};
        use copybox_core::qrcode::encode_to_matrix;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_v500_lan_token_overlay_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            std::fs::write(tmp_dir.join("settings.json"), "{}").unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.language = "zh-CN".to_string();
            settings_mgr.settings.window_mode = "Sidebar".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            let gfx = GfxContext::new().unwrap();

            let out_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Dark zh-CN random-token state (narrow 320x580 sidebar)
            st.overlay = ActiveOverlay::LanSync;
            st.lan_status = "http://192.168.1.42:28560/?t=9f3a8c1b".to_string();
            st.lan_qr = Some(encode_to_matrix(&st.lan_status));
            st.lan_token_input.set_text("9f3a8c1b");
            st.focused = FocusedField::None;
            gfx.render_offscreen_png(
                320,
                580,
                1.5,
                &out_dir.join("lan_token_dark_zh_random_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 580.0, None);
                },
            )
            .unwrap();
            assert!(st.text_field_layout(FocusedField::LanToken).is_some());
            for expected in [
                UiAction::LanSaveFixedToken,
                UiAction::LanResetRandomToken,
                UiAction::LanCopyUrl,
                UiAction::LanHideOverlay,
                UiAction::LanStopService,
            ] {
                let hz = st
                    .hit_zones
                    .iter()
                    .find(|z| z.action == expected)
                    .unwrap_or_else(|| panic!("Missing LAN overlay hit zone: {expected:?}"));
                assert!(hz.rect.x >= 0.0 && hz.rect.x + hz.rect.w <= 320.0);
                assert!(hz.rect.y >= 0.0 && hz.rect.y + hz.rect.h <= 580.0);
            }

            // 2. Light en-US fixed-token state (focused + partial drag selection)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.language = "en-US".to_string();
            st.settings_mgr.settings.lan_fixed_token = "Office_Key-01".to_string();
            st.lan_status = "http://192.168.1.42:28560/?t=Office_Key-01".to_string();
            st.lan_qr = Some(encode_to_matrix(&st.lan_status));
            st.lan_token_input.set_text("Office_Key-01");
            st.lan_token_input.set_cursor(0, false);
            st.lan_token_input.set_cursor(6, true);
            st.focused = FocusedField::LanToken;
            gfx.render_offscreen_png(
                320,
                580,
                1.5,
                &out_dir.join("lan_token_light_en_fixed_320.png"),
                |c| {
                    render_sidebar(c, &mut st, 320.0, 580.0, None);
                },
            )
            .unwrap();

            // 3. Compact short 340x430 cursor window must fit cleanly without clipping buttons
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.language = "zh-CN".to_string();
            st.focused = FocusedField::None;
            gfx.render_offscreen_png(
                340,
                430,
                1.5,
                &out_dir.join("lan_token_dark_zh_short_340x430.png"),
                |c| {
                    render_sidebar(c, &mut st, 340.0, 430.0, None);
                },
            )
            .unwrap();
            let stop_hz = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::LanStopService)
                .expect("Stop button present in short window");
            assert!(
                stop_hz.rect.y + stop_hz.rect.h <= 426.0,
                "Stop button must not clip in 430 DIP window (bottom={})",
                stop_hz.rect.y + stop_hz.rect.h
            );

            // 4. Max 140% font scale + narrow 320x580 + unsaved draft edit in random mode
            let mut gfx_big = GfxContext::new().unwrap();
            gfx_big.set_font_size_percent(140);
            st.settings_mgr.settings.font_size_percent = 140;
            st.settings_mgr.settings.lan_fixed_token.clear();
            st.lan_status = "http://192.168.1.42:28560/?t=9f3a8c1b".to_string();
            st.lan_qr = Some(encode_to_matrix(&st.lan_status));
            st.lan_token_input.set_text("MyHome_2026");
            st.focused = FocusedField::LanToken;
            gfx_big
                .render_offscreen_png(
                    320,
                    580,
                    1.5,
                    &out_dir.join("lan_token_140pct_dirty_320.png"),
                    |c| {
                        render_sidebar(c, &mut st, 320.0, 580.0, None);
                    },
                )
                .unwrap();
            let fix_hz = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::LanSaveFixedToken)
                .expect("Save button present at 140% scale");
            let rand_hz = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::LanResetRandomToken)
                .expect("Random button present at 140% scale");
            assert!(fix_hz.rect.x + fix_hz.rect.w <= rand_hz.rect.x + 0.5);
            assert!(rand_hz.rect.x + rand_hz.rect.w <= 320.0);

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v500_issue28_startup_diagnostics_settings_render() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::state::UiAction;
            use copybox_win::sys_ctrl::{StartupDiagnostics, StartupHealth};

            let tmp_dir = std::env::temp_dir().join("copybox_v500_issue28_startup_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.start_with_windows = true;
            settings_mgr.settings.language = "zh-CN".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("启动");

            let gfx = GfxContext::new().expect("GfxContext init");
            let out_dir = PathBuf::from(r"D:\bank\copybox-rs\target\ui_previews");
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Light theme + BlockedByRunAsAdmin (matches Issue #28 user screenshot theme!)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.startup_diag = StartupDiagnostics {
                health: StartupHealth::BlockedByRunAsAdmin,
                is_task_scheduler: false,
                task_highest: false,
                has_runasadmin_compat: true,
                startup_approved_disabled: false,
            };
            gfx.render_offscreen_png(
                360,
                300,
                1.5,
                &out_dir.join("issue28_startup_blocked_admin_light.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 300.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleStartWithWindows));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchStartupToTaskScheduler));

            // 2. Dark theme + TaskSchedulerOk (Admin, no UAC prompt)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.startup_diag = StartupDiagnostics {
                health: StartupHealth::TaskSchedulerOk {
                    highest_available: true,
                },
                is_task_scheduler: true,
                task_highest: true,
                has_runasadmin_compat: false,
                startup_approved_disabled: false,
            };
            gfx.render_offscreen_png(
                360,
                300,
                1.5,
                &out_dir.join("issue28_startup_task_admin_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 300.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SwitchStartupToRegistry));

            // 3. BlockedByStartupApproved -> exposes one-click RepairStartupNow
            st.startup_diag = StartupDiagnostics {
                health: StartupHealth::BlockedByStartupApproved,
                is_task_scheduler: false,
                task_highest: false,
                has_runasadmin_compat: false,
                startup_approved_disabled: true,
            };
            gfx.render_offscreen_png(
                360,
                300,
                1.5,
                &out_dir.join("issue28_startup_approved_blocked_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 360.0, 300.0, None);
                },
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::RepairStartupNow));

            // 4. Narrow 320 DIP + 140% font scale + en-US BlockedByRunAsAdmin (no text clipping!)
            let mut gfx_big = GfxContext::new().unwrap();
            gfx_big.set_font_size_percent(140);
            st.settings_mgr.settings.font_size_percent = 140;
            st.settings_mgr.settings.language = "en-US".to_string();
            st.settings_search_input.set_text("startup");
            st.startup_diag = StartupDiagnostics {
                health: StartupHealth::BlockedByRunAsAdmin,
                is_task_scheduler: false,
                task_highest: false,
                has_runasadmin_compat: true,
                startup_approved_disabled: false,
            };
            gfx_big
                .render_offscreen_png(
                    320,
                    360,
                    1.5,
                    &out_dir.join("issue28_startup_en_320_140pct.png"),
                    |c| {
                        render_sidebar(c, &mut st, 320.0, 360.0, None);
                    },
                )
                .unwrap();
            let sw_btn = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SwitchStartupToTaskScheduler)
                .expect("Switch button present in 320 DIP 140% en-US");
            assert!(sw_btn.rect.x + sw_btn.rect.w <= 320.0);

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_noactivate_focus_preserving_search_ui_render() {
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{AppState, FocusedField, UiAction};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_noactivate_search_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            std::fs::write(tmp_dir.join("settings.json"), "{}").unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.language = "zh-CN".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut it1 = copybox_core::models::ClipboardItem::default();
            it1.item_type = "Text".to_string();
            it1.content = "项目合同审批单_2026终版".to_string();
            it1.source_app = "文件资源管理器".to_string();
            it1.sha256 = "noact_ht_1".to_string();
            let _ = db.insert_item(&mut it1);
            let mut it2 = copybox_core::models::ClipboardItem::default();
            it2.item_type = "Text".to_string();
            it2.content = "季度预算汇总表_V3".to_string();
            it2.source_app = "Excel".to_string();
            it2.sha256 = "noact_ys_2".to_string();
            let _ = db.insert_item(&mut it2);
            let clip_guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, clip_guard);
            let gfx = GfxContext::new().unwrap();

            let out_dir = std::path::PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Dark Sidebar empty no-activate search (green focus-guard border + compact hint)
            st.focused = FocusedField::Search;
            st.noactivate_search_mode = true;
            st.search_input.clear();
            st.refresh_cards();
            gfx.render_offscreen_png(
                360,
                320,
                1.5,
                &out_dir.join("noact_search_sidebar_dark_empty.png"),
                |c| render_sidebar(c, &mut st, 360.0, 320.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::FocusField(FocusedField::Search)));

            // 2. Light Centered wide search with Pinyin initials typed ("ht" -> matches "项目合同审批单_2026终版")
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.search_input.set_text("ht");
            st.refresh_cards();
            assert_eq!(st.cards.len(), 1);
            assert!(st.cards[0].content.contains("合同"));
            gfx.render_offscreen_png(
                860,
                420,
                1.5,
                &out_dir.join("noact_search_centered_light_pinyin.png"),
                |c| render_centered(c, &mut st, 860.0, 420.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ClearSearch));

            // 3. Light Centered empty wide search (shows wide focus-guard placeholder)
            st.search_input.clear();
            st.refresh_cards();
            gfx.render_offscreen_png(
                860,
                360,
                1.5,
                &out_dir.join("noact_search_centered_light_empty.png"),
                |c| render_centered(c, &mut st, 860.0, 360.0, None),
            )
            .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_d2d_thumb_cache_and_wic_probe_never_lock_user_image_file() {
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::{encode_bgra_to_png, ClipboardGuard};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        use crate::gfx::{probe_wic_image_dimensions, GfxContext, LayeredSurface, ThumbCache};
        use crate::sidebar_view::render_sidebar;
        use crate::state::AppState;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_thumb_nolock_test");
            let user_dir = tmp_dir.join("user_folder");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&user_dir).unwrap();
            std::fs::write(tmp_dir.join("settings.json"), "{}").unwrap();

            let user_img = user_dir.join("screenshot_to_delete.png");
            let bgra = vec![0x88u8; 16 * 16 * 4];
            let png = encode_bgra_to_png(16, 16, &bgra).unwrap();
            std::fs::write(&user_img, &png).unwrap();

            let gfx = GfxContext::new().unwrap();
            let mut surf = LayeredSurface::new(&gfx, 360, 320).unwrap();
            let mut thumbs = ThumbCache::new();

            // 1. Probe dimensions and decode bitmap into LIVE ThumbCache (keeping ID2D1Bitmap alive!)
            assert_eq!(probe_wic_image_dimensions(&gfx.wic, &user_img), Some((16, 16)));
            let bmp = thumbs
                .get_or_load(&gfx, surf.d2d_target(), user_img.to_str().unwrap(), 256)
                .expect("ThumbCache must decode user image from memory stream");
            assert_eq!((bmp.1, bmp.2), (16, 16));

            // 2. Also render a full File card pointing at `user_img` via LayeredSurface
            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut file_card = copybox_core::models::ClipboardItem::default();
            file_card.item_type = "File".to_string();
            file_card.content = user_img.to_string_lossy().into_owned();
            file_card.summary = "[文件] screenshot_to_delete.png".to_string();
            file_card.sha256 = "nolock_file_1".to_string();
            let _ = db.insert_item(&mut file_card);
            let mut st = AppState::new(settings_mgr, db, Arc::new(ClipboardGuard::new()));
            st.refresh_cards();
            surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                render_sidebar(c, &mut st, 360.0, 320.0, None);
            })
            .unwrap();

            // 3. WHILE `bmp`, `thumbs`, `surf`, and `gfx` are ALL STILL ALIVE, user MUST be able to
            //    immediately delete both the image file AND its parent folder with ZERO sharing lock!
            std::fs::remove_file(&user_img)
                .expect("user image must NOT be locked by CopyBox while cached in ThumbCache");
            std::fs::remove_dir(&user_dir)
                .expect("user folder must NOT be locked by CopyBox");
            drop(bmp);
            drop(thumbs);
            drop(surf);

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_cursor_custom_anchor_settings_and_picker_ui_render() {
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{AppState, SidebarView, UiAction};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_cursor_custom_pos_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            std::fs::write(tmp_dir.join("settings.json"), "{}").unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.cursor_panel_style = "Compact".to_string();
            settings_mgr.settings.cursor_anchor = "CustomPosition".to_string();
            settings_mgr.settings.cursor_custom_x = Some(1120);
            settings_mgr.settings.cursor_custom_y = Some(240);
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.language = "zh-CN".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut st = AppState::new(settings_mgr, db, Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().unwrap();

            let out_dir = std::path::PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Dark 360px Compact Settings showing 4-way anchor selector + Custom Position card
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("自定义");
            gfx.render_offscreen_png(
                360,
                340,
                1.5,
                &out_dir.join("cursor_custom_settings_dark_360.png"),
                |c| render_sidebar(c, &mut st, 360.0, 340.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCursorAnchor("CustomPosition")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::StartPickCursorCustomPos));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SaveCurrentAsCursorCustomPos));

            // 2. Light 360px Compact WYSIWYG drag-to-pick overlay
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.sidebar_view = SidebarView::Clipboard;
            st.picking_cursor_custom_pos = true;
            st.picking_cursor_pos_live = (1120, 240);
            gfx.render_offscreen_png(
                360,
                420,
                1.5,
                &out_dir.join("cursor_custom_picker_compact_light.png"),
                |c| render_sidebar(c, &mut st, 360.0, 420.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ConfirmPickCursorCustomPos));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::CancelPickCursorCustomPos));

            // 3. Dark 780px Wide Cursor WYSIWYG drag-to-pick overlay
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.cursor_panel_style = "Wide".to_string();
            gfx.render_offscreen_png(
                780,
                440,
                1.5,
                &out_dir.join("cursor_custom_picker_wide_dark.png"),
                |c| render_centered(c, &mut st, 780.0, 440.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ConfirmPickCursorCustomPos));

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn render_minimal_stream_mode_and_file_four_state_offscreen() {
        use crate::minimal_view::{render_minimal, MINIMAL_RAIL_W};
        use crate::state::UiAction;
        use copybox_core::models::FileOutputMode;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_minimal_ui_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(tmp_dir.join("images")).unwrap();

            // Pre-extract real Win32 source-app PNG icons into tmp_dir/app_icons/
            let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, "explorer.exe");
            let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, "notepad.exe");
            let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, "powershell.exe");
            let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, "cmd.exe");

            // Create a realistic portrait screenshot PNG (140x240) and a real local sample file
            let img_w = 140u32;
            let img_h = 240u32;
            let mut bgra = vec![0u8; (img_w * img_h * 4) as usize];
            for y in 0..img_h {
                for x in 0..img_w {
                    let i = ((y * img_w + x) * 4) as usize;
                    let is_hdr = y < 34;
                    let is_card = y >= 48 && y < 145 && x >= 12 && x < img_w - 12;
                    let is_btn = y >= 165 && y < 194 && x >= 18 && x < img_w - 18;
                    if is_hdr {
                        bgra[i] = 248;
                        bgra[i + 1] = 242;
                        bgra[i + 2] = 232;
                        bgra[i + 3] = 255;
                    } else if is_card {
                        bgra[i] = (175 + (x * 40 / img_w)) as u8;
                        bgra[i + 1] = (135 + (y * 55 / img_h)) as u8;
                        bgra[i + 2] = (95 + (y * 70 / img_h)) as u8;
                        bgra[i + 3] = 255;
                    } else if is_btn {
                        bgra[i] = 212;
                        bgra[i + 1] = 120;
                        bgra[i + 2] = 0;
                        bgra[i + 3] = 255;
                    } else {
                        bgra[i] = 245;
                        bgra[i + 1] = 246;
                        bgra[i + 2] = 248;
                        bgra[i + 3] = 255;
                    }
                }
            }
            let portrait_path = tmp_dir.join("images").join("portrait_demo.png");
            let png_bytes =
                copybox_win::clipboard::encode_bgra_to_png(img_w, img_h, &bgra).expect("png");
            std::fs::write(&portrait_path, &png_bytes).unwrap();

            let sample_file = tmp_dir.join("CopyBox_v5.1.1_ReleaseNotes.pdf");
            std::fs::write(&sample_file, b"%PDF-1.7 copybox sample").unwrap();
            let sample_path_txt = tmp_dir.join("design_spec_final.docx");
            std::fs::write(&sample_path_txt, b"docx sample content").unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.window_mode = "Cursor".to_string();
            mgr.settings.minimal_ui_mode = true;
            mgr.settings.theme_mode = "Light".to_string();
            mgr.settings.window_opacity = 1.0;
            mgr.settings.detect_text_file_paths = true;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.clear_all();

            let items = [
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "CopyBox v5.1.1 — 无焦点防断焦搜索、居中双修、零文件占用与精简流式模式全面上线！".to_string(),
                    summary: "CopyBox v5.1.1 — 无焦点防断焦搜索、居中双修、零文件占用与精简流式模式全面上线！".to_string(),
                    source_app: "Explorer".to_string(),
                    source_process: "explorer.exe".to_string(),
                    is_pinned: true,
                    ..ClipboardItem::default()
                },
                ClipboardItem {
                    item_type: "Image".to_string(),
                    content: "images/portrait_demo.png".to_string(),
                    summary: "[图片]".to_string(),
                    full_image_path: portrait_path.to_string_lossy().into_owned(),
                    source_app: "Notepad".to_string(),
                    source_process: "notepad.exe".to_string(),
                    ..ClipboardItem::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "慢点回啊".to_string(),
                    summary: "慢点回啊".to_string(),
                    source_app: "PowerShell".to_string(),
                    source_process: "powershell.exe".to_string(),
                    ..ClipboardItem::default()
                },
                ClipboardItem {
                    item_type: "File".to_string(),
                    content: sample_file.to_string_lossy().into_owned(),
                    summary: "[文件] CopyBox_v5.1.1_ReleaseNotes.pdf".to_string(),
                    source_app: "Explorer".to_string(),
                    source_process: "explorer.exe".to_string(),
                    ..ClipboardItem::default()
                },
                ClipboardItem {
                    item_type: "File".to_string(),
                    content: sample_path_txt.to_string_lossy().into_owned(),
                    summary: format!("[文件] {}", sample_path_txt.file_name().unwrap().to_string_lossy()),
                    source_app: "CMD".to_string(),
                    source_process: "cmd.exe".to_string(),
                    ..ClipboardItem::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "#0078D4".to_string(),
                    summary: "#0078D4".to_string(),
                    source_app: "Notepad".to_string(),
                    source_process: "notepad.exe".to_string(),
                    ..ClipboardItem::default()
                },
            ];
            for mut it in items.into_iter().rev() {
                let _ = db.insert_item(&mut it);
            }

            let mut st = AppState::new(mgr, db, Arc::new(ClipboardGuard::new()));
            // Set second file card to `Path` mode to visually verify distinct semantic coloring
            if let Some(second_file) = st.cards.iter().filter(|c| c.is_file()).nth(1) {
                st.file_card_modes.insert(second_file.id, FileOutputMode::Path);
            }
            let gfx = GfxContext::new().unwrap();
            let out_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Light Minimal Stream Mode (380x620, 2x HiDPI) — direct visual comparison with user mockup
            gfx.render_offscreen_png(
                380,
                620,
                2.0,
                &out_dir.join("minimal_light_feed.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, Some((210.0, 170.0))),
            )
            .unwrap();

            // Verify calm curated left rail: 9 uncluttered controls (Search | All, Image, File, Tag, Snippets | More, Pin, Exit Minimal)
            // all strictly within MINIMAL_RAIL_W and preserving wide breathing whitespace above the bottom divider!
            for req in [
                UiAction::ToggleMinimalSearch,
                UiAction::SelectCategory("all".to_string()),
                UiAction::SelectCategory("image".to_string()),
                UiAction::SelectCategory("file".to_string()),
                UiAction::OpenMinimalTagFilterMenu,
                UiAction::SwitchTab(SidebarView::Snippets),
                UiAction::OpenMinimalQuickToolsMenu,
                UiAction::TogglePinWindow,
                UiAction::ToggleMinimalUiMode,
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == req)
                    .unwrap_or_else(|| panic!("missing left-rail action {:?}", req));
                assert!(
                    z.rect.x + z.rect.w <= MINIMAL_RAIL_W + 0.5,
                    "rail button {:?} overflowed rail width",
                    req
                );
            }
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|h| h.action == UiAction::SelectCategory("text".to_string())),
                "default calm minimal rail must keep lower-frequency categories in the Tag/Filter menu unless user pins them"
            );
            let sn_bot = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::SwitchTab(SidebarView::Snippets))
                .map(|z| z.rect.y + z.rect.h)
                .unwrap();
            let more_top = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::OpenMinimalQuickToolsMenu)
                .map(|z| z.rect.y)
                .unwrap();
            assert!(
                more_top - sn_bot >= 120.0,
                "620px minimal rail should preserve generous breathing gap between navigation and bottom controls, got {:.1}",
                more_top - sn_bot
            );

            // Verify BOTH real File card AND Text-File-Path card expose all 4 FileOutputMode pills inline!
            let file_mode_hits: Vec<i64> = st
                .cards
                .iter()
                .filter(|c| c.is_file() || st.file_meta_cache.contains_key(&c.id))
                .map(|c| c.id)
                .collect();
            assert_eq!(
                file_mode_hits.len(),
                2,
                "both File card and Text file-path card must be detected as file-like"
            );
            for fid in file_mode_hits {
                for m in [
                    FileOutputMode::File,
                    FileOutputMode::Path,
                    FileOutputMode::Both,
                    FileOutputMode::Sequential,
                ] {
                    assert!(
                        st.hit_zones
                            .iter()
                            .any(|z| z.action == UiAction::SetCardFileMode(fid, m)),
                        "missing inline 4-mode button {:?} for card {}",
                        m,
                        fid
                    );
                }
            }

            // Verify short single-line row ("慢点回啊") is genuinely compact (< 44px) vs portrait image (> 100px)
            assert!(
                st.minimal_row_heights[2] < 44.0,
                "short text row height should be compact, got {}",
                st.minimal_row_heights[2]
            );
            assert!(
                st.minimal_row_heights[1] > 100.0,
                "portrait image row height should preserve aspect, got {}",
                st.minimal_row_heights[1]
            );

            // Verify crisp floating 12px R-corners (outer corners alpha == 0)
            let corners = gfx
                .sample_offscreen_corner_alphas(380, 620, |c| {
                    render_minimal(c, &mut st, 380.0, 620.0, None)
                })
                .unwrap();
            assert_eq!(corners[0], 0);
            assert_eq!(corners[1], 0);
            assert_eq!(corners[2], 0);
            assert_eq!(corners[3], 0);
            assert!(corners[4] >= 250);

            // 2. Dark Minimal Stream Mode with on-demand Search bar expanded + emerald noactivate guard
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.minimal_search_open = true;
            st.focused = crate::state::FocusedField::Search;
            st.noactivate_search_mode = true;
            st.search_input.set_text("CopyBox");
            gfx.render_offscreen_png(
                380,
                620,
                2.0,
                &out_dir.join("minimal_dark_feed_search.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, Some((240.0, 290.0))),
            )
            .unwrap();

            // 3. Minimal Mode -> Settings Drawer (verify MinimalModeCheck toggle appears cleanly)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.sidebar_view = SidebarView::Settings;
            st.focused = crate::state::FocusedField::None;
            st.noactivate_search_mode = false;
            gfx.render_offscreen_png(
                380,
                620,
                2.0,
                &out_dir.join("minimal_light_settings.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleMinimalUiMode));

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_ui_scale_with_font_and_text_only_mode_render() {
        use crate::state::UiAction;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_ui_scale_mode_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            // Default: linked UI + Text scaling is ON
            assert!(mgr.settings.ui_scale_with_font);
            assert!((mgr.settings.effective_ui_zoom() - 1.0).abs() < 1e-4);
            assert_eq!(mgr.settings.effective_gfx_font_percent(), 100);

            // Linked mode @ 130%: UI scales 1.30x via Direct2D DPI while GfxContext stays 100% (no double-scaling!)
            mgr.settings.font_size_percent = 130;
            mgr.settings.ui_scale_with_font = true;
            assert!((mgr.settings.effective_ui_zoom() - 1.30).abs() < 1e-4);
            assert_eq!(mgr.settings.effective_gfx_font_percent(), 100);

            // Text-Only mode @ 130%: UI stays 1.0x while GfxContext scales fonts to 130%
            mgr.settings.ui_scale_with_font = false;
            assert!((mgr.settings.effective_ui_zoom() - 1.0).abs() < 1e-4);
            assert_eq!(mgr.settings.effective_gfx_font_percent(), 130);

            // UiOnly mode @ 130%: UI scales 1.30x while DirectWrite applies exact reciprocal (1/1.30) so physical text stays 100%!
            mgr.settings.set_scale_mode(copybox_core::models::UiScaleMode::UiOnly);
            assert!((mgr.settings.effective_ui_zoom() - 1.30).abs() < 1e-4);
            let (ui_only_c, ui_only_u) = mgr.settings.effective_gfx_font_scales();
            assert!((ui_only_c * mgr.settings.effective_ui_zoom() - 1.0).abs() < 1e-4);
            assert!((ui_only_u * mgr.settings.effective_ui_zoom() - 1.0).abs() < 1e-4);

            // Render Appearance settings section to verify all 3 mode buttons exist & look crisp
            mgr.settings.theme_mode = "Light".to_string();
            mgr.settings.set_scale_mode(copybox_core::models::UiScaleMode::UiAndText);
            mgr.settings.font_size_percent = 115;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut st = AppState::new(mgr, db, Arc::new(ClipboardGuard::new()));
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("缩放");

            let gfx = GfxContext::new().unwrap();
            let out_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            gfx.render_offscreen_png(
                360,
                340,
                2.0 * st.settings_mgr.settings.effective_ui_zoom(),
                &out_dir.join("scale_settings_ui_and_text_115.png"),
                |c| render_sidebar(c, &mut st, 360.0, 340.0, None),
            )
            .unwrap();

            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetUiScaleMode(copybox_core::models::UiScaleMode::UiAndText)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetUiScaleMode(copybox_core::models::UiScaleMode::UiOnly)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetUiScaleMode(copybox_core::models::UiScaleMode::TextOnly)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetFontSizePercent(115)));

            // Switch to Text-Only mode and render verification screenshot
            st.settings_mgr
                .settings
                .set_scale_mode(copybox_core::models::UiScaleMode::TextOnly);
            let mut gfx_text = GfxContext::new().unwrap();
            gfx_text.apply_scale_mode(
                st.settings_mgr.settings.font_size_percent,
                st.settings_mgr.settings.effective_scale_mode(),
            );
            gfx_text
                .render_offscreen_png(
                    360,
                    340,
                    2.0,
                    &out_dir.join("scale_settings_text_only_115.png"),
                    |c| render_sidebar(c, &mut st, 360.0, 340.0, None),
                )
                .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v511_audit_minimal_virtualization_1000_cards_perf_and_edge_renders() {
        use crate::icons::IconKind;
        use crate::minimal_view::{render_minimal, MINIMAL_RAIL_W};
        use crate::pin_window::{build_pin_spec_from_card, render_pin_card_offscreen};
        use crate::popup_menu::{
            measure_popup_menu, render_popup_menu_surface, PopupMenuEntry, PopupMenuHeader,
            PopupMenuItem,
        };
        use crate::preview_window::{compute_preview_dip_size, render_preview_card};
        use crate::state::UiAction;
        use crate::widgets::ThemeRuntime;
        use copybox_core::models::{ClipboardItem, FileOutputMode};
        use copybox_core::theme::get_spec;
        use std::time::Instant;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v511_audit_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let sample_file = tmp_dir.join("release_notes_v511.md");
            std::fs::write(&sample_file, "# v5.1.1 audit").unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.theme_mode = "Light".to_string();
            mgr.settings.window_mode = "Cursor".to_string();
            mgr.settings.minimal_ui_mode = true;
            mgr.settings.auto_mask_sensitive_data = true;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut st = AppState::new(mgr, db, Arc::new(ClipboardGuard::new()));

            // 1. 1,000-card Minimal Stream Mode lazy two-phase virtualization benchmark
            let mut cards = Vec::with_capacity(1000);
            for i in 0..1000i64 {
                let (item_type, content, source_app) = match i % 5 {
                    0 => (
                        "Text",
                        format!("https://github.com/1Than499/CopyBox/releases/tag/v5.1.1/very-long-unbroken-segment-token-{i:04}-abcdefghijklmno1234567890"),
                        "Chrome",
                    ),
                    1 => (
                        "Code",
                        format!("pub fn render_row_{i}(x: f32) -> f32 {{ x * 1.25 }}"),
                        "Code",
                    ),
                    2 => ("Text", format!("ghp_1234567890abcdefghij1234567890abcd{i:02}"), "WindowsTerminal"),
                    3 => ("File", sample_file.to_string_lossy().into_owned(), "Explorer"),
                    _ => ("Text", format!("简短笔记条目 #{i}"), "WeChat"),
                };
                cards.push(ClipboardItem {
                    id: 10_000 + i,
                    content: content.clone(),
                    summary: content.chars().take(60).collect(),
                    item_type: item_type.to_string(),
                    source_app: source_app.to_string(),
                    ..Default::default()
                });
            }
            st.cards = cards;
            st.bump_cards_version();

            let gfx = GfxContext::new().unwrap();
            let out_dir = PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            let t0 = Instant::now();
            gfx.render_offscreen_png(
                360,
                560,
                1.0,
                &out_dir.join("v511_audit_minimal_1000_cards_top.png"),
                |c| render_minimal(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();
            let first_frame_ms = t0.elapsed().as_millis();

            let measured_cnt = st.minimal_row_measured.iter().filter(|&&m| m).count();
            assert!(
                measured_cnt < 80,
                "two-phase lazy virtualization must only measure visible+overscan rows, measured={measured_cnt}/1000"
            );
            assert!(
                st.card_visual_cache.len() < 80,
                "offscreen rows must never thrash card_visual_cache, len={}",
                st.card_visual_cache.len()
            );
            // Long unbroken URL at row 0 must wrap past single-line height thanks to EMERGENCY_BREAK
            assert!(
                st.minimal_row_heights[0] > 48.0,
                "long unbroken URL must wrap cleanly without clipping, got h={}",
                st.minimal_row_heights[0]
            );
            // Mid-scroll check: offsets remain strictly monotonic and scroll_y stays valid
            st.list_scroll_y = st.list_max_scroll * 0.5;
            gfx.render_offscreen_png(
                360,
                560,
                1.0,
                &out_dir.join("v511_audit_minimal_1000_cards_mid.png"),
                |c| render_minimal(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();
            assert!(st.list_scroll_y.is_finite() && st.list_scroll_y >= 0.0);
            for w in st.minimal_row_offsets.windows(2) {
                assert!(w[1] > w[0], "row offsets must stay strictly monotonic");
            }
            assert!(
                first_frame_ms < 1500,
                "1000-card first frame (including PNG encode in debug) unexpectedly slow: {first_frame_ms}ms"
            );

            // 2. Ultra-short & ultra-narrow (300x320 DIP) Minimal Mode with queue bar + empty expanded search
            st.list_scroll_y = 0.0;
            st.minimal_search_open = true;
            st.search_input.clear();
            st.paste_queue.toggle_card_by_id(st.cards[0].clone());
            st.paste_queue.toggle_card_by_id(st.cards[1].clone());
            gfx.render_offscreen_png(
                300,
                320,
                2.0,
                &out_dir.join("v511_audit_minimal_300x320_short_queue.png"),
                |c| render_minimal(c, &mut st, 300.0, 320.0, Some((180.0, 140.0))),
            )
            .unwrap();

            // Verify left rail buttons NEVER overlap or clip below 320px even in ultra-short window
            let mut rail_zones: Vec<_> = st
                .hit_zones
                .iter()
                .filter(|z| z.rect.x + z.rect.w <= MINIMAL_RAIL_W + 1.0 && z.rect.w > 4.0)
                .filter(|z| !matches!(z.action, UiAction::DragWindowHeader))
                .collect();
            rail_zones.sort_by(|a, b| a.rect.y.partial_cmp(&b.rect.y).unwrap());
            assert!(
                rail_zones.len() >= 7 && rail_zones.len() <= 9,
                "ultra-short minimal rail must stay calm and retain all core icons + exit button without crowding, got {}",
                rail_zones.len()
            );
            for pair in rail_zones.windows(2) {
                assert!(
                    pair[0].rect.y + pair[0].rect.h <= pair[1].rect.y + 0.5,
                    "left-rail buttons overlapped in 300x320 window: {:?} vs {:?}",
                    pair[0].rect,
                    pair[1].rect
                );
            }
            assert!(
                rail_zones.last().unwrap().rect.y + rail_zones.last().unwrap().rect.h <= 320.0,
                "bottom rail button clipped past 320px height"
            );
            // Verify all queue bar buttons stay inside 300px right edge
            for q_act in [
                UiAction::PasteNextQueue,
                UiAction::PasteAllQueue,
                UiAction::ToggleQueueLoop,
                UiAction::ClearQueue,
            ] {
                if let Some(z) = st.hit_zones.iter().find(|h| h.action == q_act) {
                    assert!(
                        z.rect.x + z.rect.w <= 300.0,
                        "narrow minimal queue button {:?} overflowed 300px width: {:?}",
                        q_act,
                        z.rect
                    );
                }
            }
            // Verify file card (index 3) still exposes 4-mode pills cleanly
            for m in [
                FileOutputMode::File,
                FileOutputMode::Path,
                FileOutputMode::Both,
                FileOutputMode::Sequential,
            ] {
                assert!(st
                    .hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SetCardFileMode(10_003, m)));
            }

            // 3. 140% Font-Only secondary windows (Hover Preview + Pin Color + Popup Menu)
            let mut gfx140 = GfxContext::new().unwrap();
            gfx140.set_font_size_percent(140);
            let dark_th = ThemeRuntime::from_spec(get_spec("Dark"), "Default", 0.98);
            let color_item = ClipboardItem {
                id: 777,
                item_type: "Text".to_string(),
                content: "#3B82F6".to_string(),
                summary: "#3B82F6".to_string(),
                source_app: "Figma".to_string(),
                custom_tag: "BrandBlue".to_string(),
                ..Default::default()
            };
            let (pw, ph) = compute_preview_dip_size(&gfx140, &color_item, false);
            gfx140
                .render_offscreen_png(
                    pw.round() as u32,
                    ph.round() as u32,
                    2.0,
                    &out_dir.join("v511_audit_preview_color_140_text_only.png"),
                    |c| render_preview_card(c, &dark_th, "zh-CN", &color_item, false, pw, ph),
                )
                .unwrap();

            let pin_color_140 =
                build_pin_spec_from_card(&color_item, false, get_spec("Dark"), "zh-CN", 140)
                    .unwrap()
                    .with_ui_scale(false);
            gfx140
                .render_offscreen_png(
                    330,
                    188,
                    2.0,
                    &out_dir.join("v511_audit_pin_color_140_text_only.png"),
                    |c| render_pin_card_offscreen(c, pin_color_140, 330.0, 188.0, true, 0.0, 1.0, true),
                )
                .unwrap();

            // 130% Linked UI + Text Pin Code card (verify no double-scaling!)
            let code_item = ClipboardItem {
                id: 778,
                item_type: "Code".to_string(),
                content: "fn scale_check(ui_linked: bool) -> f32 {\n    if ui_linked { 1.30 } else { 1.0 }\n}".to_string(),
                summary: "scale_check".to_string(),
                source_app: "VS Code".to_string(),
                ..Default::default()
            };
            let rebuilt_code: String =
                copybox_core::card_meta::tokenize_code_with_limit(&code_item.content, 4096)
                    .into_iter()
                    .map(|t| t.text)
                    .collect();
            assert_eq!(
                rebuilt_code, code_item.content,
                "code tokenizer must be 100% lossless (never drop digits in identifiers like f32)"
            );
            let pin_code_130 =
                build_pin_spec_from_card(&code_item, false, get_spec("Dark"), "zh-CN", 130)
                    .unwrap()
                    .with_ui_scale(true);
            assert_eq!(pin_code_130.effective_gfx_font_percent(), 100);
            assert!((pin_code_130.effective_ui_zoom() - 1.30).abs() < 1e-4);
            gfx.render_offscreen_png(
                420,
                180,
                2.0 * pin_code_130.effective_ui_zoom(),
                &out_dir.join("v511_audit_pin_code_130_ui_linked.png"),
                |c| render_pin_card_offscreen(c, pin_code_130, 420.0, 180.0, true, 0.0, 1.0, false),
            )
            .unwrap();

            // 140% Font-Only Popup Menu scaling
            let hdr = PopupMenuHeader {
                title: "CopyBox".to_string(),
                version: "v5.1.1".to_string(),
                status_badge: Some(("极简流式模式".to_string(), false)),
            };
            let entries = vec![
                PopupMenuEntry::Item(
                    PopupMenuItem::new(1, "复制为纯文本并移除尾随换行")
                        .icon(IconKind::Copy)
                        .shortcut("Shift+Enter"),
                ),
                PopupMenuEntry::Item(
                    PopupMenuItem::new(2, "钉在屏幕最上方（支持自由缩放）")
                        .icon(IconKind::Pin)
                        .shortcut("S"),
                ),
                PopupMenuEntry::Separator,
                PopupMenuEntry::Item(
                    PopupMenuItem::new(3, "删除此剪贴板记录")
                        .icon(IconKind::Trash)
                        .danger(true)
                        .shortcut("Del"),
                ),
            ];
            let m = measure_popup_menu(&gfx140, Some(&hdr), &entries, 600.0);
            assert!(
                m.row_h > 30.0,
                "140% font-only popup menu row_h should expand beyond 30 DIP, got {}",
                m.row_h
            );
            gfx140
                .render_offscreen_png(
                    m.surface_w.round() as u32,
                    m.surface_h.round() as u32,
                    2.0,
                    &out_dir.join("v511_audit_popup_menu_140_text_only.png"),
                    |c| render_popup_menu_surface(c, &dark_th, Some(&hdr), &entries, &m, Some(1), None, 0.0),
                )
                .unwrap();

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v511_fixed_frame_responsive_scale_and_border_resize_ui_switch() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::minimal_view::render_minimal;
            use crate::state::{ActiveOverlay, UiAction};
            use copybox_core::models::FileOutputMode;

            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v511_fixed_scale_work_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let out_dir = std::env::temp_dir().join("copybox_v511_fixed_scale");
            std::fs::create_dir_all(&out_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.theme_mode = "Dark".to_string();
            settings_mgr.settings.window_opacity = 0.98;
            settings_mgr.settings.ui_scale_with_font = true;
            settings_mgr.settings.resize_scales_ui = false;

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut c1 = ClipboardItem::default();
            c1.item_type = "Text".to_string();
            c1.content = "固定外框窗口尺寸，仅内部 UI 与排版随文字大小自适应缩放并重排".to_string();
            c1.summary = "固定外框响应式缩放".to_string();
            c1.source_app = "Code".to_string();
            c1.is_pinned = true;
            c1.sha256 = "ff_1".to_string();
            let _ = db.insert_item(&mut c1);

            let mut c2 = ClipboardItem::default();
            c2.item_type = "Code".to_string();
            c2.content = "let dpi_scale = monitor_dpi * effective_ui_zoom();\nlet outer_px = saved_dip * monitor_dpi;".to_string();
            c2.summary = "dpi_scale".to_string();
            c2.source_app = "Code".to_string();
            c2.sha256 = "ff_2".to_string();
            let _ = db.insert_item(&mut c2);

            let sample_file = tmp_dir.join("CopyBox_v5.1.1_spec.pdf");
            std::fs::write(&sample_file, b"spec").unwrap();
            let mut c3 = ClipboardItem::default();
            c3.item_type = "File".to_string();
            c3.content = sample_file.to_string_lossy().into_owned();
            c3.summary = "[文件] CopyBox_v5.1.1_spec.pdf".to_string();
            c3.source_app = "Explorer".to_string();
            c3.sha256 = "ff_3".to_string();
            let _ = db.insert_item(&mut c3);

            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.reload_all();
            st.memory_text = "4.2 MB".to_string();

            let gfx = GfxContext::new().expect("GfxContext::new");

            // 1. Fixed 360x560 Sidebar: 100% vs 130% (same outer pixel size: 540x840 @ 1.5x monitor DPI!)
            st.sidebar_view = SidebarView::Clipboard;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.font_size_percent = 100;
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &out_dir.join("01_sidebar_360x560_100pct.png"),
                |c| render_sidebar(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();

            st.settings_mgr.settings.font_size_percent = 130;
            let dw_130 = (360.0f32 / 1.30).round() as u32; // 277 DIP
            let dh_130 = (560.0f32 / 1.30).round() as u32; // 431 DIP
            gfx.render_offscreen_png(
                dw_130,
                dh_130,
                1.5 * 1.30,
                &out_dir.join("02_sidebar_360x560_130pct.png"),
                |c| render_sidebar(c, &mut st, dw_130 as f32, dh_130 as f32, None),
            )
            .unwrap();
            // Verify zero header overlap at 360px @ 130% (277 render DIP)
            let tab_max_x = st
                .hit_zones
                .iter()
                .filter(|z| matches!(z.action, UiAction::SwitchTab(_)))
                .map(|z| z.rect.x + z.rect.w)
                .fold(0.0f32, f32::max);
            let min_right_tool_x = st
                .hit_zones
                .iter()
                .filter(|z| {
                    matches!(
                        z.action,
                        UiAction::ToggleMinimalUiMode
                            | UiAction::ToggleLanOverlay
                            | UiAction::QuickToggleTheme
                            | UiAction::TogglePinWindow
                            | UiAction::OpenSettings
                    )
                })
                .map(|z| z.rect.x)
                .fold(f32::INFINITY, f32::min);
            assert!(
                tab_max_x <= min_right_tool_x,
                "Sidebar 360px@130% header tab ({tab_max_x}) overlapped right tools ({min_right_tool_x})"
            );

            // 2. Settings panel showing new border-resize UI toggle (filtered to scale/border section)
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.text = "边框".to_string();
            st.settings_scroll_y = 0.0;
            st.settings_mgr.settings.font_size_percent = 100;
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &out_dir.join("03_settings_scale_border_switch_100pct.png"),
                |c| render_sidebar(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();
            let keep_z = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SetResizeScalesUi(false))
                .expect("SetResizeScalesUi(false) button missing");
            let scale_z = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SetResizeScalesUi(true))
                .expect("SetResizeScalesUi(true) button missing");
            assert!(
                keep_z.rect.x + keep_z.rect.w <= scale_z.rect.x + 0.5,
                "Border resize buttons overlap: {:?} vs {:?}",
                keep_z.rect,
                scale_z.rect
            );

            // Also verify settings panel at 360px @ 130% in UiOnly mode (UI scales 1.3x, text stays exact 100%!)
            st.settings_mgr.settings.resize_scales_ui = true;
            st.settings_mgr.settings.font_size_percent = 130;
            st.settings_mgr
                .settings
                .set_scale_mode(copybox_core::models::UiScaleMode::UiOnly);
            let mut gfx_ui_only = GfxContext::new().expect("GfxContext::new");
            gfx_ui_only.apply_scale_mode(130, copybox_core::models::UiScaleMode::UiOnly);
            gfx_ui_only
                .render_offscreen_png(
                    dw_130,
                    dh_130,
                    1.5 * 1.30,
                    &out_dir.join("04_settings_scale_border_switch_130pct.png"),
                    |c| render_sidebar(c, &mut st, dw_130 as f32, dh_130 as f32, None),
                )
                .unwrap();

            // Fixed 360x560 Sidebar cards in UiOnly @ 130% (same outer size, roomier UI chrome, 100% text!)
            st.sidebar_view = SidebarView::Clipboard;
            gfx_ui_only
                .render_offscreen_png(
                    dw_130,
                    dh_130,
                    1.5 * 1.30,
                    &out_dir.join("08_sidebar_360x560_ui_only_130pct.png"),
                    |c| render_sidebar(c, &mut st, dw_130 as f32, dh_130 as f32, None),
                )
                .unwrap();

            // Restore UiAndText for subsequent 140% narrow stress renders
            st.settings_mgr
                .settings
                .set_scale_mode(copybox_core::models::UiScaleMode::UiAndText);

            // 3. Narrowest 420x380 Centered window at 140% (300x271 render DIP) + resize badge
            st.settings_search_input.text.clear();
            st.sidebar_view = SidebarView::Clipboard;
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_mgr.settings.font_size_percent = 140;
            st.set_resize_badge_with_scale(420, 380, Some(1), Some(140));
            let cdw = (420.0f32 / 1.40).round() as u32; // 300 DIP
            let cdh = (380.0f32 / 1.40).round() as u32; // 271 DIP
            gfx.render_offscreen_png(
                cdw,
                cdh,
                1.5 * 1.40,
                &out_dir.join("05_centered_420x380_140pct_badge.png"),
                |c| render_centered(c, &mut st, cdw as f32, cdh as f32, None),
            )
            .unwrap();
            let c_tab_max = st
                .hit_zones
                .iter()
                .filter(|z| matches!(z.action, UiAction::SwitchTab(_)))
                .map(|z| z.rect.x + z.rect.w)
                .fold(0.0f32, f32::max);
            let c_tool_min = st
                .hit_zones
                .iter()
                .filter(|z| {
                    matches!(
                        z.action,
                        UiAction::ToggleMinimalUiMode
                            | UiAction::ToggleLanOverlay
                            | UiAction::QuickToggleTheme
                            | UiAction::OpenSettings
                            | UiAction::MinimizeWindow
                            | UiAction::CloseWindow
                    )
                })
                .map(|z| z.rect.x)
                .fold(f32::INFINITY, f32::min);
            assert!(
                c_tab_max <= c_tool_min,
                "Centered 420px@140% header tab ({c_tab_max}) overlapped right buttons ({c_tool_min})"
            );

            // 4. Narrowest 300x360 Minimal Mode at 140% (214x257 render DIP) with active Paste Queue bar!
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.paste_queue.clear();
            st.paste_queue.push_back(st.cards[0].clone());
            st.paste_queue.push_back(st.cards[1].clone());
            st.set_resize_badge_with_scale(300, 360, None, Some(140));
            let mdw = (300.0f32 / 1.40).round() as u32; // 214 DIP
            let mdh = (360.0f32 / 1.40).round() as u32; // 257 DIP
            gfx.render_offscreen_png(
                mdw,
                mdh,
                1.5 * 1.40,
                &out_dir.join("06_minimal_300x360_140pct_queue.png"),
                |c| render_minimal(c, &mut st, mdw as f32, mdh as f32, None),
            )
            .unwrap();
            for q_act in [
                UiAction::PasteNextQueue,
                UiAction::UndoLastQueue,
                UiAction::SkipNextQueue,
                UiAction::PasteAllQueue,
                UiAction::ToggleQueueBatchSep,
                UiAction::ClearQueue,
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == q_act)
                    .unwrap_or_else(|| panic!("missing queue action {:?} at 300px@140%", q_act));
                assert!(
                    z.rect.x + z.rect.w <= mdw as f32 + 0.5,
                    "Queue button {:?} overflowed {} DIP width: {:?}",
                    q_act,
                    mdw,
                    z.rect
                );
            }
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| matches!(z.action, UiAction::SetCardFileMode(_, FileOutputMode::File))),
                "File 4-mode pills should remain visible in Minimal 300px@140%"
            );

            // 5. Minimal Settings at 300x360 @ 140% (verifies 2x3 anchor wrap!)
            st.sidebar_view = SidebarView::Settings;
            st.resize_badge = None;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                mdw,
                mdh,
                1.5 * 1.40,
                &out_dir.join("07_minimal_settings_300x360_140pct.png"),
                |c| render_minimal(c, &mut st, mdw as f32, mdh as f32, None),
            )
            .unwrap();
            for idx in 0..6 {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == UiAction::JumpSettingsSection(idx))
                    .expect("section anchor missing");
                assert!(
                    z.rect.x + z.rect.w <= mdw as f32 + 0.5,
                    "Anchor {idx} overflowed {} DIP width: {:?}",
                    mdw,
                    z.rect
                );
            }

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v511_double_tap_wake_settings_render_and_hit_zones() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            use crate::state::{ActiveOverlay, UiAction};
            use copybox_core::hotkeys::format_toggle_hotkey_display;
            use copybox_core::models::DoubleTapWakeMode;

            let tmp_dir = std::env::temp_dir().join("copybox_v511_double_tap_ui_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.window_mode = "Cursor".to_string();
            settings_mgr.settings.theme_mode = "Light".to_string();
            settings_mgr.settings.window_opacity = 1.0;
            settings_mgr.settings.double_tap_wake_mode = "DoubleV".to_string();
            settings_mgr.settings.double_tap_interval_ms = 300;
            settings_mgr.settings.vv_auto_erase_char = true;

            assert_eq!(
                format_toggle_hotkey_display(&settings_mgr.settings),
                "Alt+V · V+V"
            );

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db, guard);
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("vv");

            let gfx = GfxContext::new().expect("GfxContext::new");
            let out_dir = PathBuf::from(r"C:\Users\47389\AppData\Local\Temp\copybox_v511_double_tap");
            std::fs::create_dir_all(&out_dir).unwrap();

            // 1. Standard 360x560 settings panel filtered by "vv"
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &out_dir.join("01_settings_double_tap_vv_360x560.png"),
                |c| render_sidebar(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();

            for act in [
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::Off),
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleV),
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleCtrl),
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleAlt),
                UiAction::SetDoubleTapIntervalMs(220),
                UiAction::SetDoubleTapIntervalMs(300),
                UiAction::SetDoubleTapIntervalMs(420),
                UiAction::ToggleVvAutoEraseChar,
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == act)
                    .unwrap_or_else(|| panic!("Missing hit zone for {act:?} in 360x560 settings"));
                assert!(
                    z.rect.x >= 0.0 && z.rect.x + z.rect.w <= 360.5,
                    "Control {act:?} overflowed 360px width: {:?}",
                    z.rect
                );
            }

            // 2. Narrowest 300x420 @ 130% (231x323 render DIP) with DoubleCtrl mode
            st.settings_mgr.settings.double_tap_wake_mode = "DoubleCtrl".to_string();
            st.settings_mgr.settings.font_size_percent = 130;
            let dw = (300.0f32 / 1.30).round() as u32;
            let dh = (420.0f32 / 1.30).round() as u32;
            gfx.render_offscreen_png(
                dw,
                dh,
                1.5 * 1.30,
                &out_dir.join("02_settings_double_tap_ctrl_narrow_130pct.png"),
                |c| render_sidebar(c, &mut st, dw as f32, dh as f32, None),
            )
            .unwrap();

            for act in [
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::Off),
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleV),
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleCtrl),
                UiAction::SetDoubleTapWakeMode(DoubleTapWakeMode::DoubleAlt),
                UiAction::SetDoubleTapIntervalMs(220),
                UiAction::SetDoubleTapIntervalMs(300),
                UiAction::SetDoubleTapIntervalMs(420),
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == act)
                    .unwrap_or_else(|| panic!("Missing hit zone for {act:?} in narrow 130% settings"));
                assert!(
                    z.rect.x >= 0.0 && z.rect.x + z.rect.w <= dw as f32 + 0.5,
                    "Control {act:?} overflowed {dw} DIP width: {:?}",
                    z.rect
                );
            }
            // VvAutoEraseChar toggle must NOT show when mode is DoubleCtrl
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|h| h.action == UiAction::ToggleVvAutoEraseChar),
                "VvAutoEraseChar should only be shown in DoubleV mode"
            );

            // 3. Extreme 300x360 @ 140% (214x257 render DIP): custom picker & modals MUST stay inside bounds!
            let dw140 = (300.0f32 / 1.40).round() as u32;
            let dh140 = (360.0f32 / 1.40).round() as u32;
            st.settings_mgr.settings.font_size_percent = 140;
            st.sidebar_view = SidebarView::Clipboard;
            st.picking_cursor_custom_pos = true;
            st.picking_cursor_pos_live = (640, 360);
            gfx.render_offscreen_png(
                dw140,
                dh140,
                1.5 * 1.40,
                &out_dir.join("03_picker_300x360_140pct_bounds.png"),
                |c| render_sidebar(c, &mut st, dw140 as f32, dh140 as f32, None),
            )
            .unwrap();
            for act in [
                UiAction::ConfirmPickCursorCustomPos,
                UiAction::CancelPickCursorCustomPos,
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == act)
                    .unwrap_or_else(|| panic!("Missing picker button {act:?} at 300x360@140%"));
                assert!(
                    z.rect.x >= 0.0
                        && z.rect.y >= 0.0
                        && z.rect.x + z.rect.w <= dw140 as f32 + 0.5
                        && z.rect.y + z.rect.h <= dh140 as f32 + 0.5,
                    "Picker button {act:?} overflowed {dw140}x{dh140}: {:?}",
                    z.rect
                );
            }
            st.picking_cursor_custom_pos = false;

            st.overlay = ActiveOverlay::RenameCard;
            gfx.render_offscreen_png(
                dw140,
                dh140,
                1.5 * 1.40,
                &out_dir.join("04_rename_modal_300x360_140pct_bounds.png"),
                |c| render_sidebar(c, &mut st, dw140 as f32, dh140 as f32, None),
            )
            .unwrap();
            for act in [
                UiAction::RenameCardClear,
                UiAction::RenameCardSave,
                UiAction::OverlayCancel,
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == act)
                    .unwrap_or_else(|| panic!("Missing modal button {act:?} at 300x360@140%"));
                assert!(
                    z.rect.x >= 0.0
                        && z.rect.y >= 0.0
                        && z.rect.x + z.rect.w <= dw140 as f32 + 0.5
                        && z.rect.y + z.rect.h <= dh140 as f32 + 0.5,
                    "Modal button {act:?} overflowed {dw140}x{dh140}: {:?}",
                    z.rect
                );
            }
            let r_clear = st
                .hit_zones
                .iter()
                .find(|h| h.action == UiAction::RenameCardClear)
                .unwrap()
                .rect;
            let r_cancel = st
                .hit_zones
                .iter()
                .rev()
                .find(|h| h.action == UiAction::OverlayCancel && h.rect.y > 100.0)
                .unwrap()
                .rect;
            assert!(
                r_clear.x + r_clear.w <= r_cancel.x + 0.5,
                "RenameCardClear ({r_clear:?}) overlapped Cancel ({r_cancel:?}) at 300x360@140%"
            );

            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_mega_excel_legacy_db_open_render_context_menu_and_on_demand_resolve() {
        use std::sync::Arc;
        use std::time::Instant;

        use copybox_core::database::DatabaseService;
        use copybox_core::models::{ClipboardItem, LIST_PREVIEW_CONTENT_MAX_CHARS};
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::context_menu::build_card_context_menu;
        use crate::gfx::{GfxContext, LayeredSurface, ThumbCache};
        use crate::minimal_view::render_minimal;
        use crate::pin_window::build_pin_spec_from_card;
        use crate::popup_menu::PopupMenuEntry;
        use crate::sidebar_view::render_sidebar;
        use crate::state::AppState;

        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_mega_excel_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).expect("open db"));

            // Seed 3 huge ~8 MiB legacy Excel TSV rows (24 MiB total in SQLite!)
            let row = "销售明细\t华北区\t2026-12\t客户A\t13900139000\t128900.50\r\n";
            let mega_body = row.repeat(120_000);
            assert!(mega_body.len() > 7 * 1024 * 1024);
            let mega_chars = mega_body.chars().count() as i64;
            let mut mega_ids = Vec::new();
            for k in 0..3 {
                let mut it = ClipboardItem {
                    item_type: "Text".to_string(),
                    content: mega_body.clone(),
                    summary: format!("销售明细 #{k} 华北区 2026-12..."),
                    source_app: "Microsoft Excel".to_string(),
                    source_process: "EXCEL".to_string(),
                    char_count: mega_chars,
                    sha256: format!("mega_excel_sha_{k}"),
                    ..Default::default()
                };
                mega_ids.push(db.insert_item(&mut it).expect("insert mega excel"));
            }

            // 1. Opening CopyBox (AppState::new -> reload_all) must stay lightweight & fast
            let t_open = Instant::now();
            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            assert!(
                t_open.elapsed().as_millis() < 2_500,
                "AppState::new stalled on 24 MiB legacy Excel DB: {:?}",
                t_open.elapsed()
            );
            let total_ram_bytes: usize = st.cards.iter().map(|c| c.content.len()).sum();
            assert!(
                total_ram_bytes < 256 * 1024,
                "st.cards must hold only lightweight previews (<256 KiB), got {total_ram_bytes} bytes!"
            );
            let first_mega = st
                .cards
                .iter()
                .find(|c| c.id == mega_ids[2])
                .expect("latest mega excel card present");
            assert!(first_mega.content_truncated);
            assert_eq!(
                first_mega.content.chars().count(),
                LIST_PREVIEW_CONTENT_MAX_CHARS
            );

            // 2. Context menu on Excel card must detect table in O(1) without converting full sheet
            let t_menu = Instant::now();
            let menu = build_card_context_menu(
                "zh-CN",
                first_mega,
                &st.custom_tags,
                false,
                true,
                false,
            );
            assert!(
                t_menu.elapsed().as_millis() < 100,
                "build_card_context_menu stalled on mega Excel card: {:?}",
                t_menu.elapsed()
            );
            let md_excel_lbl = copybox_core::i18n::tr("zh-CN", "TransformMdExcel");
            let has_md_excel_cmd = menu.iter().any(|entry| match entry {
                PopupMenuEntry::Item(it) => it.submenu.iter().any(|sub| {
                    matches!(sub, PopupMenuEntry::Item(s) if s.label == md_excel_lbl)
                }),
                PopupMenuEntry::Separator => false,
            });
            assert!(
                has_md_excel_cmd,
                "Excel TSV card context menu must still offer Markdown <-> Excel transform"
            );

            // 3. Pin spec on truncated Excel card must build cleanly without cloning 8 MiB
            let pin_spec = build_pin_spec_from_card(
                first_mega,
                true,
                copybox_core::theme::get_spec("Dark"),
                "zh-CN",
                100,
            );
            assert!(pin_spec.is_some());

            // 4. Multi-select on-demand resolver MUST return 100% lossless full 8 MiB text
            st.selected_card_ids = vec![mega_ids[2]];
            let resolved = st.selected_multi_items();
            assert_eq!(resolved.len(), 1);
            assert!(!resolved[0].content_truncated);
            assert_eq!(resolved[0].content.len(), mega_body.len());
            st.clear_multi_select();

            // 5. Render Sidebar, Centered Wide Grid, and Minimal UI cleanly with zero crash
            let gfx = GfxContext::new().expect("GfxContext::new");
            let mut thumbs = ThumbCache::new();
            let mut sb = LayeredSurface::new(&gfx, 450, 720).unwrap();
            let t_render = Instant::now();
            sb.render_only(&gfx, &mut thumbs, 1.25, |c| {
                render_sidebar(c, &mut st, 360.0, 576.0, Some((160.0, 180.0)));
            })
            .unwrap();
            let mut wide = LayeredSurface::new(&gfx, 950, 625).unwrap();
            wide.render_only(&gfx, &mut thumbs, 1.25, |c| {
                render_centered(c, &mut st, 760.0, 500.0, Some((240.0, 220.0)));
            })
            .unwrap();
            sb.render_only(&gfx, &mut thumbs, 1.25, |c| {
                render_minimal(c, &mut st, 360.0, 576.0, Some((160.0, 180.0)));
            })
            .unwrap();
            assert!(
                t_render.elapsed().as_millis() < 2_000,
                "3-mode rendering with 24 MiB legacy Excel DB took too long: {:?}",
                t_render.elapsed()
            );

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v511_memory_optimization_budgets_reclaim_deferred_and_editor_cleanup() {
        use std::sync::Arc;

        use copybox_core::database::DatabaseService;
        use copybox_core::models::{ClipboardItem, SnippetItem, LIST_PREVIEW_CONTENT_MAX_CHARS};
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::{encode_bgra_to_png, ClipboardGuard};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::gfx::{GfxContext, LayeredSurface, RectF, ThumbCache};
        use crate::sidebar_view::draw_snippets_view;
        use crate::state::{AppState, SidebarView};
        use crate::widgets::ThemeRuntime;

        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_mem_opt_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).expect("open db"));

            // Seed 260 cards (20 pinned, plus long text > 4,096 chars) and 6 snippets
            let long_body = "内存优化长文本样本0123456789\n".repeat(400);
            assert!(long_body.chars().count() > LIST_PREVIEW_CONTENT_MAX_CHARS);
            for i in 0..260usize {
                let mut it = ClipboardItem {
                    item_type: if i % 4 == 0 { "Code" } else { "Text" }.to_string(),
                    content: if i == 0 {
                        long_body.clone()
                    } else {
                        format!("fn card_{i}() {{ let x = {i}; println!(\"item {i}\"); }}")
                    },
                    summary: format!("card_{i}"),
                    is_pinned: i < 20,
                    char_count: if i == 0 {
                        long_body.chars().count() as i64
                    } else {
                        48
                    },
                    sha256: format!("mem_opt_sha_{i:04}"),
                    ..Default::default()
                };
                db.insert_item(&mut it).expect("insert card");
            }
            for s in 0..6usize {
                let mut sn = SnippetItem {
                    title: format!("常用片段 #{s}"),
                    content: format!("模板正文 #{s}"),
                    shortcut_alias: format!("s{s}"),
                    ..Default::default()
                };
                db.insert_snippet(&mut sn).expect("insert snippet");
            }

            // 1. Deferred silent startup must NOT eagerly load cards or duplicate pinned favorites
            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new_deferred(settings_mgr, db.clone(), guard);
            assert!(st.cards.is_empty(), "deferred boot must not eagerly load cards");
            assert!(st.pinned_favorites.is_empty());
            assert!(st.snippets.is_empty());
            assert!(!st.snippets_loaded);

            // 2. Opening Clipboard tab loads 4,096-char truncated cards while keeping Snippets/Pinned lazy
            st.reload_all();
            assert!(st.cards.len() >= 260);
            assert!(
                !st.snippets_loaded && st.pinned_favorites.is_empty() && st.snippets.is_empty(),
                "Clipboard tab reload must NOT duplicate 200 pinned_favorites or load snippets"
            );
            let long_card = st
                .cards
                .iter()
                .find(|c| c.sha256 == "mem_opt_sha_0000")
                .expect("long card present");
            assert!(long_card.content_truncated);
            assert_eq!(
                long_card.content.chars().count(),
                LIST_PREVIEW_CONTENT_MAX_CHARS
            );

            // 3. Card visual cache must stay strictly bounded at <= 192 entries across 260 cards
            for idx in 0..260 {
                let _ = st.get_or_build_card_visual(idx);
            }
            assert!(
                st.card_visual_cache.len() <= 192,
                "card_visual_cache exceeded tightened 192 LRU cap: {}",
                st.card_visual_cache.len()
            );

            // 4. Switching to Snippets view lazily auto-loads snippets & pinned_favorites on first render
            let gfx = GfxContext::new().expect("GfxContext::new");
            let mut surf = LayeredSurface::new(&gfx, 400, 600).expect("surface");
            let mut thumbs = ThumbCache::with_budget(4, 1024 * 1024);
            st.sidebar_view = SidebarView::Snippets;
            surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                let th = ThemeRuntime::from_state(&st);
                draw_snippets_view(c, &mut st, &th, RectF::new(0.0, 0.0, 400.0, 600.0), None, false);
            })
            .expect("render snippets view");
            assert!(st.snippets_loaded);
            assert_eq!(st.snippets.len(), 6);
            assert_eq!(st.pinned_favorites.len(), 20);

            // 5. ThumbCache byte-budget LRU strictly caps total decoded pixel bytes
            let bgra = vec![0x88u8; 400 * 400 * 4]; // 640 KiB per decoded 400x400 bitmap
            let png = encode_bgra_to_png(400, 400, &bgra).expect("encode 400x400 png");
            let mut img_paths = Vec::new();
            for k in 0..5usize {
                let p = tmp_dir.join(format!("thumb_budget_{k}.png"));
                std::fs::write(&p, &png).expect("write png");
                img_paths.push(p);
            }
            for p in &img_paths {
                let loaded = thumbs.get_or_load(
                    &gfx,
                    surf.d2d_target(),
                    p.to_str().unwrap(),
                    400,
                );
                assert!(loaded.is_some());
                assert!(
                    thumbs.cached_bytes() <= 1024 * 1024,
                    "ThumbCache exceeded 1 MiB byte budget: {} bytes ({} entries)",
                    thumbs.cached_bytes(),
                    thumbs.cached_entries()
                );
            }
            assert!(
                thumbs.cached_entries() <= 1,
                "Two 640 KiB bitmaps exceed 1 MiB budget, so only 1 should remain resident (got {})",
                thumbs.cached_entries()
            );
            thumbs.clear_and_shrink();
            assert_eq!(thumbs.cached_bytes(), 0);
            assert_eq!(thumbs.cached_entries(), 0);

            // 6. Inline editor clear_editor_buffers must drop text + undo_stack allocations
            st.edit_orig_content = "X".repeat(120_000);
            st.edit_body_input.set_text(&st.edit_orig_content);
            for _ in 0..10 {
                st.edit_body_input.insert_char('!');
            }
            st.clear_editor_buffers();
            assert!(st.edit_orig_content.is_empty());
            assert_eq!(st.edit_orig_content.capacity(), 0);
            assert!(st.edit_body_input.text.is_empty());
            assert_eq!(st.edit_body_input.text.capacity(), 0);

            // 7. Two-stage idle reclaim + SQLite shrink_memory preserve user filters/queue while freeing caches
            st.sidebar_view = SidebarView::Clipboard;
            st.search_input.set_text("card");
            st.selected_card_ids = vec![st.cards[0].id];
            st.paste_queue.push_back(st.cards[0].clone());

            st.reclaim_light_idle_caches();
            db.shrink_memory();
            assert!(st.card_visual_cache.is_empty());
            assert!(st.file_meta_cache.is_empty());
            assert!(st.pinned_favorites.is_empty());
            assert!(!st.cards.is_empty(), "Stage-1 light idle must keep cards warm");

            st.reclaim_deep_idle_memory();
            db.shrink_memory();
            assert!(st.cards.is_empty(), "Stage-2 deep idle must release card rows");
            assert_eq!(st.cards.capacity(), 0);
            assert_eq!(st.search_input.text, "card", "user search text must survive deep idle");
            assert_eq!(st.selected_card_ids.len(), 1, "multi-select IDs must survive deep idle");
            assert_eq!(st.paste_queue.len(), 1, "paste queue must survive deep idle");

            // Reopening after deep idle restores cards cleanly
            st.search_input.clear();
            st.reload_all();
            assert!(st.cards.len() >= 260);

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    #[ignore]
    fn generate_v511_readme_screenshots() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use copybox_core::database::DatabaseService;
        use copybox_core::models::{
            ClipboardItem, DoubleTapWakeMode, FileOutputMode, SnippetItem, UiScaleMode,
        };
        use copybox_core::settings::SettingsManager;
        use copybox_core::theme::get_spec;
        use copybox_win::clipboard::{encode_bgra_to_png, ClipboardGuard};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::pin_window::{build_pin_spec_from_card, render_pin_card_offscreen};
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, SidebarView};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("CopyBox_Docs");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(tmp_dir.join("images")).unwrap();

            // Extract real Win32 colorful application icons into tmp_dir/app_icons/
            for proc_name in ["explorer.exe", "notepad.exe", "powershell.exe", "cmd.exe", "mspaint.exe"] {
                let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, proc_name);
            }

            // Generate a crisp rich gradient dashboard preview image (320x200)
            let (iw, ih) = (320u32, 200u32);
            let mut bgra = vec![0u8; (iw * ih * 4) as usize];
            for y in 0..ih {
                for x in 0..iw {
                    let i = ((y * iw + x) * 4) as usize;
                    let fx = x as f32 / iw as f32;
                    let fy = y as f32 / ih as f32;
                    let in_top = y < 34;
                    let in_card1 = (18..152).contains(&x) && (50..130).contains(&y);
                    let in_card2 = (168..302).contains(&x) && (50..130).contains(&y);
                    let in_bar = (18..302).contains(&x) && (146..182).contains(&y);
                    let (r, g, b) = if in_top {
                        (24u8, 32u8, 52u8)
                    } else if in_card1 {
                        (
                            (45.0 + fx * 60.0) as u8,
                            (115.0 + fy * 80.0) as u8,
                            (225.0 - fy * 30.0) as u8,
                        )
                    } else if in_card2 {
                        (
                            (18.0 + fx * 40.0) as u8,
                            (168.0 - fy * 35.0) as u8,
                            (145.0 + fx * 40.0) as u8,
                        )
                    } else if in_bar {
                        (36u8, 44u8, 66u8)
                    } else {
                        (
                            (16.0 + fy * 16.0) as u8,
                            (20.0 + fy * 18.0) as u8,
                            (34.0 + fx * 22.0) as u8,
                        )
                    };
                    bgra[i] = b;
                    bgra[i + 1] = g;
                    bgra[i + 2] = r;
                    bgra[i + 3] = 255;
                }
            }
            let demo_img = tmp_dir.join("images").join("v511_demo_shot.png");
            let png_bytes = encode_bgra_to_png(iw, ih, &bgra).expect("encode demo png");
            std::fs::write(&demo_img, &png_bytes).unwrap();

            // Generate a realistic local file for 4-way File card display
            let sample_pdf = tmp_dir.join("CopyBox_v5.1.1_ReleaseNotes.pdf");
            std::fs::write(&sample_pdf, b"%PDF-1.7 CopyBox v5.1.1").unwrap();
            let sample_xlsx = tmp_dir.join("Q4_财务预算汇总表.xlsx");
            std::fs::write(&sample_xlsx, b"PK\x03\x04 sample xlsx").unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.clear_all();
            let _ = db.add_custom_tag("开发", "💻");
            let _ = db.add_custom_tag("工作", "📁");
            let _ = db.add_custom_tag("常用", "⭐");

            let burn_exp = (chrono::Local::now() + chrono::Duration::minutes(5))
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);

            let cards = [
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "CopyBox v5.1.1 — 极简流式模式、双击快唤（VV/Ctrl/Alt）、三模式定框缩放、防断焦检索与千万级 Excel 大数据防崩溃全面升级！".to_string(),
                    summary: "CopyBox v5.1.1 版本核心亮点".to_string(),
                    source_app: "Notepad".to_string(),
                    source_process: "notepad.exe".to_string(),
                    is_pinned: true,
                    custom_tag: "工作".to_string(),
                    char_count: 66,
                    sha256: "shot_v511_1".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "File".to_string(),
                    content: sample_pdf.to_string_lossy().into_owned(),
                    summary: "[文件] CopyBox_v5.1.1_ReleaseNotes.pdf".to_string(),
                    source_app: "Explorer".to_string(),
                    source_process: "explorer.exe".to_string(),
                    custom_tag: "工作".to_string(),
                    sha256: "shot_v511_2".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Code".to_string(),
                    content: "pub fn decode_utf16_bounded(slice: &[u16], max: usize) -> Outcome {\n    if slice.len() > max { return Outcome::TooLarge; }\n    Outcome::Text(String::from_utf16_lossy(slice))\n}".to_string(),
                    summary: "[代码] 大文本零放大捕获护栏".to_string(),
                    source_app: "PowerShell".to_string(),
                    source_process: "powershell.exe".to_string(),
                    custom_tag: "开发".to_string(),
                    char_count: 182,
                    sha256: "shot_v511_3".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Image".to_string(),
                    content: "images\\v511_demo_shot.png".to_string(),
                    full_image_path: demo_img.to_string_lossy().into_owned(),
                    summary: "[截图/图片] 320 × 200 px".to_string(),
                    source_app: "Paint".to_string(),
                    source_process: "mspaint.exe".to_string(),
                    sha256: "shot_v511_4".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "OPENAI_API_KEY=sk-proj-9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d".to_string(),
                    summary: "OPENAI_API_KEY=sk-proj-9a8b...".to_string(),
                    source_app: "CMD".to_string(),
                    source_process: "cmd.exe".to_string(),
                    expires_at: burn_exp.clone(),
                    char_count: 55,
                    sha256: "shot_v511_5".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "File".to_string(),
                    content: sample_xlsx.to_string_lossy().into_owned(),
                    summary: "[文件] Q4_财务预算汇总表.xlsx".to_string(),
                    source_app: "Explorer".to_string(),
                    source_process: "explorer.exe".to_string(),
                    sha256: "shot_v511_6".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "#0078D4".to_string(),
                    summary: "#0078D4".to_string(),
                    source_app: "Notepad".to_string(),
                    source_process: "notepad.exe".to_string(),
                    char_count: 7,
                    sha256: "shot_v511_7".to_string(),
                    ..Default::default()
                },
                ClipboardItem {
                    item_type: "Text".to_string(),
                    content: "https://github.com/1Than499/CopyBox".to_string(),
                    summary: "https://github.com/1Than499/CopyBox".to_string(),
                    source_app: "Explorer".to_string(),
                    source_process: "explorer.exe".to_string(),
                    char_count: 35,
                    sha256: "shot_v511_8".to_string(),
                    ..Default::default()
                },
            ];
            for mut it in cards.into_iter().rev() {
                let id = db.insert_item(&mut it).unwrap();
                if !it.expires_at.is_empty() {
                    let _ = db.set_item_expires_at(id, &it.expires_at);
                }
            }

            let snippets = [
                SnippetItem {
                    title: "日报模板（自动填日期+光标落位）".to_string(),
                    content: "【{{date}} 工作日报】\n1. 今日完成：{{cursor}}\n2. 明日计划：".to_string(),
                    folder: "办公".to_string(),
                    shortcut_alias: "daily".to_string(),
                    is_pinned: true,
                    use_count: 38,
                    ..Default::default()
                },
                SnippetItem {
                    title: "发票抬头与税号".to_string(),
                    content: "公司名称：示例科技有限公司\n税号：91110108MA0012345X".to_string(),
                    folder: "财务".to_string(),
                    shortcut_alias: "fp".to_string(),
                    is_pinned: true,
                    use_count: 21,
                    ..Default::default()
                },
                SnippetItem {
                    snippet_type: "QueueGroup".to_string(),
                    title: "入职表单连贴组（3 步自动 Tab）".to_string(),
                    content: SnippetItem::encode_queue_steps(&[
                        "张明远".to_string(),
                        "研发部".to_string(),
                        "mingyuan@example.com".to_string(),
                    ]),
                    folder: "连贴组".to_string(),
                    use_count: 12,
                    ..Default::default()
                },
            ];
            for mut sn in snippets {
                let _ = db.insert_snippet(&mut sn);
            }

            let assets_dir = PathBuf::from(r"D:\bank\assets");
            let _ = std::fs::create_dir_all(&assets_dir);
            let gfx = GfxContext::new().unwrap();

            // 1. Centered Wide Dark (v511_wide_dark.png)
            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.window_mode = "Centered".to_string();
            mgr.settings.window_opacity = 1.0;
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.auto_mask_sensitive_data = true;
            mgr.settings.enable_text_expander = true;
            mgr.settings.double_tap_wake_mode = DoubleTapWakeMode::DoubleV.as_str().to_string();
            mgr.settings.cursor_anchor = "Custom".to_string();
            mgr.settings.cursor_custom_x = Some(1420);
            mgr.settings.cursor_custom_y = Some(180);
            mgr.settings.set_scale_mode(UiScaleMode::UiAndText);
            mgr.settings.resize_scales_ui = true;
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            st.memory_text = "0.1 MB".to_string();
            if let Some(f2) = st.cards.iter().filter(|c| c.is_file()).nth(1) {
                st.file_card_modes.insert(f2.id, FileOutputMode::Both);
            }
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v511_wide_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 2. Minimal Stream Mode Dark (v511_minimal_dark.png)
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.minimal_search_open = false;
            st.invalidate_minimal_layout();
            gfx.render_offscreen_png(
                380,
                640,
                1.5,
                &assets_dir.join("v511_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 640.0, Some((200.0, 210.0))),
            )
            .unwrap();

            // 3. Minimal Stream Mode Light + On-demand Search Open (v511_minimal_light.png)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.minimal_search_open = true;
            st.noactivate_search_mode = true;
            st.focused = crate::state::FocusedField::Search;
            st.invalidate_minimal_layout();
            gfx.render_offscreen_png(
                380,
                640,
                1.5,
                &assets_dir.join("v511_minimal_light.png"),
                |c| render_minimal(c, &mut st, 380.0, 640.0, None),
            )
            .unwrap();

            // 4. Centered Settings Dark showcasing v5.1.1 features (v511_settings_dark.png)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.settings_mgr.settings.minimal_ui_mode = false;
            st.minimal_search_open = false;
            st.noactivate_search_mode = false;
            st.focused = crate::state::FocusedField::None;
            st.overlay = ActiveOverlay::CenteredSettings;
            // First render computes section offsets so we scroll cleanly right onto Double-Tap & Appearance
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v511_settings_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();
            // Scroll cleanly to frame Custom Anchor + Double-Tap Quick Wake (VV / Ctrl / Alt) + Minimal Mode
            let target_scroll = 155.0f32;
            st.settings_scroll_y = target_scroll.min(st.settings_max_scroll);
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v511_settings_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 5. Snippets Workbench Dark (v511_snippets_dark.png)
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Snippets;
            st.refresh_snippets();
            gfx.render_offscreen_png(
                360,
                640,
                1.5,
                &assets_dir.join("v511_snippets_dark.png"),
                |c| render_sidebar(c, &mut st, 360.0, 640.0, None),
            )
            .unwrap();

            // 6. True Alpha R-Corner Resizable Pin Code Card (v511_pin_code_card.png)
            let code_card = st
                .cards
                .iter()
                .find(|c| c.is_code())
                .cloned()
                .expect("code card");
            let pin_spec = build_pin_spec_from_card(
                &code_card,
                false,
                get_spec("Dark"),
                "zh-CN",
                100,
            )
            .expect("pin spec");
            gfx.render_offscreen_png(
                360,
                220,
                1.5,
                &assets_dir.join("v511_pin_code_card.png"),
                |c| render_pin_card_offscreen(c, pin_spec, 360.0, 220.0, true, 0.0, 1.0, false),
            )
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    #[ignore]
    fn generate_v521_readme_screenshots() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use copybox_core::database::DatabaseService;
        use copybox_core::models::{
            ClipboardItem, CustomCategoryDef, DoubleTapWakeMode, FileOutputMode, RichFormatPayload,
            SnippetItem, UiScaleMode, RICH_FORMAT_NAME_HTML,
        };
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::{encode_bgra_to_png, ClipboardGuard};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, FocusedField};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("CopyBox_v521_Docs");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(tmp_dir.join("images")).unwrap();

            for proc_name in [
                "msedge.exe",
                "explorer.exe",
                "notepad.exe",
                "powershell.exe",
                "cmd.exe",
                "mspaint.exe",
            ] {
                let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, proc_name);
            }

            // Generate a sleek transparent-rounded PNG preview image (320x192)
            let (iw, ih) = (320u32, 192u32);
            let mut bgra = vec![0u8; (iw * ih * 4) as usize];
            let rad = 24.0f32;
            for y in 0..ih {
                for x in 0..iw {
                    let i = ((y * iw + x) * 4) as usize;
                    let fx = x as f32;
                    let fy = y as f32;
                    let dx = if fx < rad {
                        rad - fx
                    } else if fx > (iw as f32 - 1.0 - rad) {
                        fx - (iw as f32 - 1.0 - rad)
                    } else {
                        0.0
                    };
                    let dy = if fy < rad {
                        rad - fy
                    } else if fy > (ih as f32 - 1.0 - rad) {
                        fy - (ih as f32 - 1.0 - rad)
                    } else {
                        0.0
                    };
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist > rad {
                        continue;
                    }
                    let alpha = ((rad - dist).clamp(0.0, 1.0) * 255.0) as u8;
                    let u = fx / iw as f32;
                    let v = fy / ih as f32;
                    let in_hdr = y < 38;
                    let in_chip = (22..154).contains(&x) && (56..136).contains(&y);
                    let in_chip2 = (168..298).contains(&x) && (56..136).contains(&y);
                    let (r, g, b) = if in_hdr {
                        (18u8, 30u8, 52u8)
                    } else if in_chip {
                        (
                            (16.0 + u * 45.0) as u8,
                            (165.0 + v * 45.0) as u8,
                            (135.0 + u * 60.0) as u8,
                        )
                    } else if in_chip2 {
                        (
                            (38.0 + u * 40.0) as u8,
                            (128.0 + v * 50.0) as u8,
                            (230.0 - v * 35.0) as u8,
                        )
                    } else {
                        (
                            (14.0 + v * 16.0) as u8,
                            (22.0 + v * 18.0) as u8,
                            (38.0 + u * 24.0) as u8,
                        )
                    };
                    bgra[i] = b;
                    bgra[i + 1] = g;
                    bgra[i + 2] = r;
                    bgra[i + 3] = alpha;
                }
            }
            let demo_img = tmp_dir.join("images").join("v521_rounded_alpha_demo.png");
            let png_bytes = encode_bgra_to_png(iw, ih, &bgra).expect("encode rounded alpha png");
            std::fs::write(&demo_img, &png_bytes).unwrap();

            let sample_pdf = tmp_dir.join("CopyBox_v5.2.1_Christmas_Notes.pdf");
            std::fs::write(&sample_pdf, b"%PDF-1.7 CopyBox v5.2.1").unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.clear_all();
            let _ = db.add_custom_tag("开发", "💻");
            let _ = db.add_custom_tag("财务", "🧾");
            let _ = db.add_custom_tag("工作", "📁");

            let burn_exp = (chrono::Local::now() + chrono::Duration::minutes(5))
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);

            let cards: Vec<(ClipboardItem, Option<&str>)> = vec![
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "CopyBox v5.2.🎄 圣诞特别版 — 透明圆角 PNG 不发白、9 键清爽极简左轨、主界面自由定制分类与 14 项按钮、KeePass 置顶不遮挡、全量数据 ZIP 备份！".to_string(),
                        summary: "CopyBox v5.2.🎄 圣诞版核心亮点".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        is_pinned: true,
                        custom_tag: "工作".to_string(),
                        char_count: 74,
                        sha256: "shot_v521_1".to_string(),
                        ..Default::default()
                    },
                    Some("<b>CopyBox v5.2.🎄</b> 圣诞特别版：支持<i>原格式 / 纯文本</i>卡片内一键切换！"),
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "报销发票清单：2026 Q4 差旅与办公采购明细已核对归档，税号 91110105MA00ABC123。".to_string(),
                        summary: "报销发票清单：2026 Q4 差旅明细".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        custom_tag: "财务".to_string(),
                        char_count: 42,
                        sha256: "shot_v521_2".to_string(),
                        ..Default::default()
                    },
                    Some("<p>报销<strong>发票</strong>清单：2026 Q4 差旅与办公采购明细已归档。</p>"),
                ),
                (
                    ClipboardItem {
                        item_type: "File".to_string(),
                        content: sample_pdf.to_string_lossy().into_owned(),
                        summary: "[文件] CopyBox_v5.2.1_Christmas_Notes.pdf".to_string(),
                        source_app: "Explorer".to_string(),
                        source_process: "explorer.exe".to_string(),
                        custom_tag: "工作".to_string(),
                        sha256: "shot_v521_3".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Link".to_string(),
                        content: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.1".to_string(),
                        summary: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.1".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        char_count: 55,
                        sha256: "shot_v521_4".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Code".to_string(),
                        content: "pub fn merge_imported_full_data_settings(dst: &mut AppSettings, src: &AppSettings) {\n    // Restore portable prefs while keeping local paths intact\n    dst.sanitize();\n}".to_string(),
                        summary: "[代码] 全量数据 ZIP 设置恢复".to_string(),
                        source_app: "PowerShell".to_string(),
                        source_process: "powershell.exe".to_string(),
                        custom_tag: "开发".to_string(),
                        char_count: 168,
                        sha256: "shot_v521_5".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Image".to_string(),
                        content: "images\\v521_rounded_alpha_demo.png".to_string(),
                        full_image_path: demo_img.to_string_lossy().into_owned(),
                        summary: "[透明圆角 PNG] 320 × 192 px · Alpha 保真".to_string(),
                        source_app: "Paint".to_string(),
                        source_process: "mspaint.exe".to_string(),
                        sha256: "shot_v521_6".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "OPENAI_API_KEY=sk-proj-9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d".to_string(),
                        summary: "OPENAI_API_KEY=sk-proj-9a8b...".to_string(),
                        source_app: "CMD".to_string(),
                        source_process: "cmd.exe".to_string(),
                        expires_at: burn_exp.clone(),
                        char_count: 55,
                        sha256: "shot_v521_7".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "晚上 7 点团队圣诞聚餐地址已发微信群里，记得准时到场！".to_string(),
                        summary: "团队圣诞聚餐地址通知".to_string(),
                        source_app: "WeChat".to_string(),
                        source_process: "WeChat.exe".to_string(),
                        char_count: 26,
                        sha256: "shot_v521_8".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "SQL 模板：SELECT id, summary FROM ClipboardItems ORDER BY SortOrder DESC LIMIT 50;".to_string(),
                        summary: "SQL 查询模板".to_string(),
                        source_app: "Notepad".to_string(),
                        source_process: "notepad.exe".to_string(),
                        char_count: 82,
                        sha256: "shot_v521_9".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Code".to_string(),
                        content: "fn main() {\n    println!(\"Merry Christmas from CopyBox v5.2.🎄!\");\n}".to_string(),
                        summary: "Merry Christmas Rust 彩蛋".to_string(),
                        source_app: "PowerShell".to_string(),
                        source_process: "powershell.exe".to_string(),
                        char_count: 68,
                        sha256: "shot_v521_10".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
            ];

            for (mut it, rich_html) in cards.into_iter().rev() {
                let id = db.insert_item(&mut it).unwrap();
                if !it.expires_at.is_empty() {
                    let _ = db.set_item_expires_at(id, &it.expires_at);
                }
                if let Some(html) = rich_html {
                    let _ = db.save_item_rich_formats(
                        id,
                        &[RichFormatPayload {
                            format_name: RICH_FORMAT_NAME_HTML.to_string(),
                            raw_bytes: html.as_bytes().to_vec(),
                        }],
                    );
                }
            }

            let snippets = [
                SnippetItem {
                    title: "公司发票抬头与税号".to_string(),
                    content: "公司名称：北京示例科技有限公司\n税号：91110105MA00ABC123".to_string(),
                    folder: "财务".to_string(),
                    shortcut_alias: "fp".to_string(),
                    is_pinned: true,
                    use_count: 42,
                    ..Default::default()
                },
                SnippetItem {
                    title: "日报模板（自动填日期+光标落位）".to_string(),
                    content: "【{{date}} 工作日报】\n1. 今日完成：{{cursor}}\n2. 明日计划：".to_string(),
                    folder: "办公".to_string(),
                    shortcut_alias: "daily".to_string(),
                    is_pinned: true,
                    use_count: 35,
                    ..Default::default()
                },
            ];
            for mut sn in snippets {
                let _ = db.insert_snippet(&mut sn);
            }

            let assets_dir = PathBuf::from(r"D:\bank\assets");
            let _ = std::fs::create_dir_all(&assets_dir);
            let gfx = GfxContext::new().unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.window_mode = "Centered".to_string();
            mgr.settings.window_opacity = 1.0;
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.auto_mask_sensitive_data = true;
            mgr.settings.enable_text_expander = true;
            mgr.settings.card_source_display_mode = "Icon".to_string();
            mgr.settings.minimal_show_source_icon = true;
            mgr.settings.link_clipboard_and_snippets_search = true;
            mgr.settings.double_tap_wake_mode = DoubleTapWakeMode::DoubleV.as_str().to_string();
            mgr.settings.set_scale_mode(UiScaleMode::UiAndText);
            mgr.settings.search_toolbar_buttons = vec![
                "density".to_string(),
                "multi_select".to_string(),
                "external_batch".to_string(),
                "scratchpad".to_string(),
                "rich_mode".to_string(),
                "source_display".to_string(),
            ];
            let wx_key = mgr
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_wx521".to_string(),
                    name: "微信".to_string(),
                    base_type: "text".to_string(),
                    match_apps: "WeChat".to_string(),
                    ..Default::default()
                })
                .unwrap();
            let inv_key = mgr
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_inv521".to_string(),
                    name: "发票".to_string(),
                    base_type: "text".to_string(),
                    match_keywords: "发票,税号".to_string(),
                    ..Default::default()
                })
                .unwrap();
            mgr.settings.visible_categories = vec![
                wx_key,
                inv_key,
                "text".to_string(),
                "link".to_string(),
                "image".to_string(),
                "file".to_string(),
                "code".to_string(),
            ];
            mgr.settings.minimal_rail_categories =
                copybox_core::models::default_minimal_rail_categories();

            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            st.reload_all();
            st.memory_text = "0.1 MB".to_string();
            if let Some(f1) = st.cards.iter().find(|c| c.is_file()) {
                st.file_card_modes.insert(f1.id, FileOutputMode::File);
            }

            // 1. Centered Wide Dark (v521_wide_dark.png) — custom cats, 6 quick tools + inline edit,
            //    right-side real app source icons, rich-text pills, centered pin button!
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v521_wide_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 2. Minimal Stream Mode Dark (v521_minimal_dark.png) — 9-key calm rail with generous whitespace,
            //    crisp card separation, right-side app icons, rich pills + scrolled floating Back-to-Top button!
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.minimal_search_open = false;
            st.invalidate_minimal_layout();
            // First render computes exact max_scroll, then scroll slightly down to showcase the floating `↑` top button
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v521_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();
            st.list_scroll_y = (st.list_max_scroll).min(170.0).max(130.0);
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v521_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();

            // 3. Minimal Stream Mode Light + Focus-Preserving Search & Quick Tools Drawer (v521_minimal_light.png)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.list_scroll_y = 0.0;
            st.minimal_search_open = true;
            st.noactivate_search_mode = true;
            st.focused = FocusedField::Search;
            st.invalidate_minimal_layout();
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v521_minimal_light.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();

            // 4. Main-view Manage Categories Modal with per-row `极简` rail toggle (v521_manage_categories_dark.png)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.minimal_ui_mode = false;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.minimal_search_open = false;
            st.noactivate_search_mode = false;
            st.focused = FocusedField::None;
            st.overlay = ActiveOverlay::ManageCategories;
            st.manage_modal_scroll_y = 0.0;
            gfx.render_offscreen_png(
                420,
                530,
                1.5,
                &assets_dir.join("v521_manage_categories_dark.png"),
                |c| render_sidebar(c, &mut st, 420.0, 530.0, None),
            )
            .unwrap();

            // 5. Centered Settings Dark showcasing v5.2.🎄 badge & Full-Data ZIP Export/Import (v521_settings_fulldata_dark.png)
            st.refresh_storage_usage();
            st.settings_mgr.settings.storage_directory = r"D:\Portable\CopyBox".to_string();
            st.overlay = ActiveOverlay::CenteredSettings;
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_search_input.set_text("数据");
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v521_settings_fulldata_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 6. Cross-Tab Clipboard <-> Snippets Linked Search (v521_linked_search_dark.png)
            st.overlay = ActiveOverlay::None;
            st.settings_search_input.clear();
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.search_input.set_text("发票");
            st.snippet_search_input.set_text("发票");
            st.refresh_cards();
            st.refresh_snippets();
            gfx.render_offscreen_png(
                380,
                580,
                1.5,
                &assets_dir.join("v521_linked_search_dark.png"),
                |c| render_sidebar(c, &mut st, 380.0, 580.0, None),
            )
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    #[ignore]
    fn generate_v524_readme_screenshots() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use copybox_core::database::DatabaseService;
        use copybox_core::models::{
            ClipboardItem, CustomCategoryDef, DoubleTapWakeMode, FileOutputMode, RichFormatPayload,
            SnippetItem, UiScaleMode, RICH_FORMAT_NAME_HTML,
        };
        use copybox_core::qrcode::encode_to_matrix;
        use copybox_core::settings::SettingsManager;
        use copybox_core::updater::{UpdateLineKind, UpdateReleaseInfo, UpdateSummaryLine};
        use copybox_win::clipboard::{encode_bgra_to_png, ClipboardGuard};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, FocusedField, SelfUpdateUiState};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("CopyBox_v524_Docs");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(tmp_dir.join("images")).unwrap();

            for proc_name in [
                "msedge.exe",
                "explorer.exe",
                "notepad.exe",
                "powershell.exe",
                "cmd.exe",
                "mspaint.exe",
            ] {
                let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, proc_name);
            }

            // Generate a sleek transparent-rounded PNG preview image (320x192)
            let (iw, ih) = (320u32, 192u32);
            let mut bgra = vec![0u8; (iw * ih * 4) as usize];
            let rad = 24.0f32;
            for y in 0..ih {
                for x in 0..iw {
                    let i = ((y * iw + x) * 4) as usize;
                    let fx = x as f32;
                    let fy = y as f32;
                    let dx = if fx < rad {
                        rad - fx
                    } else if fx > (iw as f32 - 1.0 - rad) {
                        fx - (iw as f32 - 1.0 - rad)
                    } else {
                        0.0
                    };
                    let dy = if fy < rad {
                        rad - fy
                    } else if fy > (ih as f32 - 1.0 - rad) {
                        fy - (ih as f32 - 1.0 - rad)
                    } else {
                        0.0
                    };
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist > rad {
                        continue;
                    }
                    let alpha = ((rad - dist).clamp(0.0, 1.0) * 255.0) as u8;
                    let u = fx / iw as f32;
                    let v = fy / ih as f32;
                    let in_hdr = y < 38;
                    let in_chip = (22..154).contains(&x) && (56..136).contains(&y);
                    let in_chip2 = (168..298).contains(&x) && (56..136).contains(&y);
                    let (r, g, b) = if in_hdr {
                        (18u8, 30u8, 52u8)
                    } else if in_chip {
                        (
                            (16.0 + u * 45.0) as u8,
                            (165.0 + v * 45.0) as u8,
                            (135.0 + u * 60.0) as u8,
                        )
                    } else if in_chip2 {
                        (
                            (38.0 + u * 40.0) as u8,
                            (128.0 + v * 50.0) as u8,
                            (230.0 - v * 35.0) as u8,
                        )
                    } else {
                        (
                            (14.0 + v * 16.0) as u8,
                            (22.0 + v * 18.0) as u8,
                            (38.0 + u * 24.0) as u8,
                        )
                    };
                    bgra[i] = b;
                    bgra[i + 1] = g;
                    bgra[i + 2] = r;
                    bgra[i + 3] = alpha;
                }
            }
            let demo_img = tmp_dir.join("images").join("v524_rounded_alpha_demo.png");
            let png_bytes = encode_bgra_to_png(iw, ih, &bgra).expect("encode rounded alpha png");
            std::fs::write(&demo_img, &png_bytes).unwrap();

            let sample_pdf = tmp_dir.join("CopyBox_v5.2.4_Release_Guide.pdf");
            std::fs::write(&sample_pdf, b"%PDF-1.7 CopyBox v5.2.4").unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.clear_all();
            let _ = db.add_custom_tag("开发", "💻");
            let _ = db.add_custom_tag("办公", "📁");
            let _ = db.add_custom_tag("财务", "🧾");

            let burn_exp = (chrono::Local::now() + chrono::Duration::minutes(5))
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);

            let cards: Vec<(ClipboardItem, Option<&str>)> = vec![
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "CopyBox v5.2.4 发布：新增 WebDAV 轻量加密同步（DPAPI + 可选 AES-256-GCM）、应用内一键原地自动更新、以及图片/文件单次隔离扫码直传手机！".to_string(),
                        summary: "CopyBox v5.2.4 核心更新亮点".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        is_pinned: true,
                        custom_tag: "办公".to_string(),
                        char_count: 78,
                        sha256: "shot_v524_1".to_string(),
                        ..Default::default()
                    },
                    Some("<b>CopyBox v5.2.4</b>：WebDAV 加密同步 + <i>原地自动更新</i> + 扫码直传手机！"),
                ),
                (
                    ClipboardItem {
                        item_type: "File".to_string(),
                        content: sample_pdf.to_string_lossy().into_owned(),
                        summary: "[文件] CopyBox_v5.2.4_Release_Guide.pdf".to_string(),
                        source_app: "Explorer".to_string(),
                        source_process: "explorer.exe".to_string(),
                        custom_tag: "办公".to_string(),
                        sha256: "shot_v524_2".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Image".to_string(),
                        content: "images\\v524_rounded_alpha_demo.png".to_string(),
                        full_image_path: demo_img.to_string_lossy().into_owned(),
                        summary: "[透明圆角 PNG] 320 × 192 px · 可扫码直传手机".to_string(),
                        source_app: "Paint".to_string(),
                        source_process: "mspaint.exe".to_string(),
                        sha256: "shot_v524_3".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Code".to_string(),
                        content: "let srv = QuickShareServer::start_files(\n    lan_ip, files, skipped_dirs, missing, truncated,\n)?;\n// 128-bit token · 64 KiB streaming · Range 206".to_string(),
                        summary: "[代码] QuickShareServer 局域网直传".to_string(),
                        source_app: "PowerShell".to_string(),
                        source_process: "powershell.exe".to_string(),
                        custom_tag: "开发".to_string(),
                        char_count: 148,
                        sha256: "shot_v524_4".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Link".to_string(),
                        content: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.4".to_string(),
                        summary: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.4".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        char_count: 55,
                        sha256: "shot_v524_5".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "OPENAI_API_KEY=sk-proj-9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d".to_string(),
                        summary: "OPENAI_API_KEY=sk-proj-9a8b...".to_string(),
                        source_app: "CMD".to_string(),
                        source_process: "cmd.exe".to_string(),
                        expires_at: burn_exp.clone(),
                        char_count: 55,
                        sha256: "shot_v524_6".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "报销发票清单：2026 Q4 差旅与云服务账单已核对归档，税号 91110105MA00ABC123。".to_string(),
                        summary: "报销发票清单：2026 Q4 账单明细".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        custom_tag: "财务".to_string(),
                        char_count: 43,
                        sha256: "shot_v524_7".to_string(),
                        ..Default::default()
                    },
                    Some("<p>报销<strong>发票</strong>清单：2026 Q4 账单已归档。</p>"),
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "SQL 模板：SELECT id, summary FROM ClipboardItems ORDER BY SortOrder DESC LIMIT 50;".to_string(),
                        summary: "SQL 查询模板".to_string(),
                        source_app: "Notepad".to_string(),
                        source_process: "notepad.exe".to_string(),
                        char_count: 82,
                        sha256: "shot_v524_8".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
            ];

            for (mut it, rich_html) in cards.into_iter().rev() {
                let id = db.insert_item(&mut it).unwrap();
                if !it.expires_at.is_empty() {
                    let _ = db.set_item_expires_at(id, &it.expires_at);
                }
                if let Some(html) = rich_html {
                    let _ = db.save_item_rich_formats(
                        id,
                        &[RichFormatPayload {
                            format_name: RICH_FORMAT_NAME_HTML.to_string(),
                            raw_bytes: html.as_bytes().to_vec(),
                        }],
                    );
                }
            }

            let snippets = [
                SnippetItem {
                    title: "生产数据库只读口令".to_string(),
                    content: "DB_PASS=DemoMask_2026!@#OnlyForPreview".to_string(),
                    folder: "开发".to_string(),
                    shortcut_alias: "dbro".to_string(),
                    is_pinned: true,
                    is_sensitive: true,
                    use_count: 19,
                    ..Default::default()
                },
                SnippetItem {
                    title: "公司发票抬头与税号".to_string(),
                    content: "公司名称：北京示例科技有限公司\n税号：91110105MA00ABC123".to_string(),
                    folder: "财务".to_string(),
                    shortcut_alias: "fp".to_string(),
                    is_pinned: true,
                    use_count: 42,
                    ..Default::default()
                },
                SnippetItem {
                    title: "日报模板（自动填日期+光标落位）".to_string(),
                    content: "【{{date}} 工作日报】\n1. 今日完成：{{cursor}}\n2. 明日计划：".to_string(),
                    folder: "办公".to_string(),
                    shortcut_alias: "daily".to_string(),
                    use_count: 35,
                    ..Default::default()
                },
            ];
            for mut sn in snippets {
                let _ = db.insert_snippet(&mut sn);
            }

            let assets_dir = PathBuf::from(r"D:\bank\assets");
            let _ = std::fs::create_dir_all(&assets_dir);
            let gfx = GfxContext::new().unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.window_mode = "Centered".to_string();
            mgr.settings.window_opacity = 1.0;
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.auto_mask_sensitive_data = true;
            mgr.settings.enable_text_expander = true;
            mgr.settings.card_source_display_mode = "Icon".to_string();
            mgr.settings.minimal_show_source_icon = true;
            mgr.settings.link_clipboard_and_snippets_search = true;
            mgr.settings.double_tap_wake_mode = DoubleTapWakeMode::DoubleV.as_str().to_string();
            mgr.settings.set_scale_mode(UiScaleMode::UiAndText);
            mgr.settings.webdav_enabled = true;
            mgr.settings.webdav_url = "https://dav.jianguoyun.com/dav/CopyBox/".to_string();
            mgr.settings.webdav_username = "demo@copybox.local".to_string();
            mgr.settings.webdav_sync_snippets = true;
            mgr.settings.webdav_sync_tags = true;
            mgr.settings.webdav_sync_settings = true;
            mgr.settings.webdav_sync_pinned_items = true;
            mgr.settings.webdav_auto_sync_on_startup = true;
            mgr.settings.webdav_last_sync_at = "2026-12-30 19:30".to_string();
            mgr.settings.search_toolbar_buttons = vec![
                "density".to_string(),
                "multi_select".to_string(),
                "external_batch".to_string(),
                "scratchpad".to_string(),
                "rich_mode".to_string(),
                "source_display".to_string(),
            ];
            let inv_key = mgr
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_inv524".to_string(),
                    name: "发票".to_string(),
                    base_type: "text".to_string(),
                    match_keywords: "发票,税号".to_string(),
                    ..Default::default()
                })
                .unwrap();
            mgr.settings.visible_categories = vec![
                inv_key,
                "text".to_string(),
                "link".to_string(),
                "image".to_string(),
                "file".to_string(),
                "code".to_string(),
            ];
            mgr.settings.minimal_rail_categories =
                copybox_core::models::default_minimal_rail_categories();

            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            st.reload_all();
            st.memory_text = "0.05 MB".to_string();
            if let Some(f1) = st.cards.iter().find(|c| c.is_file()) {
                st.file_card_modes.insert(f1.id, FileOutputMode::File);
            }

            // 1. Centered Wide Dark (v524_wide_dark.png)
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v524_wide_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 2. Minimal Stream Mode Dark (v524_minimal_dark.png)
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.minimal_search_open = false;
            st.invalidate_minimal_layout();
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v524_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();
            st.list_scroll_y = (st.list_max_scroll).min(170.0).max(120.0);
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v524_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();

            // 3. WebDAV Encrypted Sync Modal Dark (v524_webdav_sync_dark.png)
            st.settings_mgr.settings.minimal_ui_mode = false;
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.list_scroll_y = 0.0;
            st.overlay = crate::state::ActiveOverlay::WebDavSync;
            st.focused = FocusedField::None;
            st.webdav_url_input
                .set_text("https://dav.jianguoyun.com/dav/CopyBox/");
            st.webdav_user_input.set_text("demo@copybox.local");
            st.webdav_pass_input.clear();
            st.webdav_e2e_input.clear();
            st.webdav_tag_filter_input.set_text("办公");
            st.webdav_has_saved_pass = true;
            st.webdav_has_saved_e2e = true;
            st.webdav_status_msg = "✓ 双向同步成功 · 常用片段 3 条 · 自定义标签 3 项 · 已启用 AES-256-GCM".to_string();
            st.webdav_status_is_err = false;
            st.webdav_modal_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v524_webdav_sync_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 4. LAN Quick-Share QR Modal for Files Dark (v524_qr_lan_share_dark.png)
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.overlay = ActiveOverlay::CardQrCode;
            st.qr_is_lan_share = true;
            st.qr_is_file_share = true;
            st.qr_preview_label = "共 3 个文件 · 42.5 MB".to_string();
            st.qr_text = "http://192.168.1.20:28580/s/8f3c9d1a7e2b4065a1c8e9f034b72d51".to_string();
            st.qr_matrix = Some(encode_to_matrix(&st.qr_text));
            st.qr_truncated = false;
            gfx.render_offscreen_png(
                380,
                580,
                1.5,
                &assets_dir.join("v524_qr_lan_share_dark.png"),
                |c| render_sidebar(c, &mut st, 380.0, 580.0, None),
            )
            .unwrap();

            // 5. In-App One-Click Auto-Update Modal Downloading Dark (v524_auto_update_dark.png)
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.overlay = ActiveOverlay::UpdateAvailable;
            st.available_update = Some(UpdateReleaseInfo {
                tag_name: "v5.2.5".to_string(),
                version: "5.2.5".to_string(),
                title: "CopyBox v5.2.5 示例预览".to_string(),
                published_date: "2027-01-05".to_string(),
                html_url: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.5".to_string(),
                asset_hint: Some("CopyBox-v5.2.5-Windows-x64-Portable.zip (2.5 MB)".to_string()),
                download_url: Some("https://github.com/1Than499/CopyBox/releases/download/v5.2.5/CopyBox-v5.2.5-Windows-x64-Portable.zip".to_string()),
                asset_name: Some("CopyBox-v5.2.5-Windows-x64-Portable.zip".to_string()),
                asset_size: 2_580_000,
                asset_sha256: Some("a".repeat(64)),
                summary_lines: vec![
                    UpdateSummaryLine {
                        kind: UpdateLineKind::Bullet,
                        text: "支持应用内流式下载便携包并校验 SHA-256 与 PE 架构".to_string(),
                    },
                    UpdateSummaryLine {
                        kind: UpdateLineKind::Bullet,
                        text: "两阶段原子换轨替换主程序，失败自动回滚保护原文件".to_string(),
                    },
                    UpdateSummaryLine {
                        kind: UpdateLineKind::Bullet,
                        text: "同时保留「GitHub 下载」入口，方便手动获取离线包".to_string(),
                    },
                ],
            });
            st.self_update_state = SelfUpdateUiState::Downloading {
                downloaded: 1_806_000,
                total: 2_580_000,
            };
            st.update_modal_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v524_auto_update_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 6. Centered Light Settings showing WebDAV sync card & Storage/Backup (v524_settings_webdav_light.png)
            st.refresh_storage_usage();
            st.settings_mgr.settings.storage_directory = r"D:\Portable\CopyBox".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.available_update = None;
            st.self_update_state = SelfUpdateUiState::Idle;
            st.overlay = ActiveOverlay::CenteredSettings;
            st.settings_search_input.set_text("同步");
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v524_settings_webdav_light.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v519_link_pill_select_all_reset_view_and_confirm_delete_overlays() {
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, PendingDeleteConfirm, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::ClipboardItem;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use std::sync::Arc;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v519_ui_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.language = "zh-CN".to_string();
            sm.settings.theme_mode = "Dark".to_string();
            sm.settings.reset_view_on_show = true;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();

            let mut c1 = ClipboardItem {
                item_type: "Link".to_string(),
                content: "https://github.com/1Than499/CopyBox".to_string(),
                summary: "https://github.com/1Than499/CopyBox".to_string(),
                sha256: "v519_ui_1".to_string(),
                is_pinned: true,
                ..Default::default()
            };
            let id1 = db.insert_item(&mut c1).unwrap();
            let mut c2 = ClipboardItem {
                item_type: "Text".to_string(),
                content: "常规文本卡片".to_string(),
                summary: "常规文本卡片".to_string(),
                sha256: "v519_ui_2".to_string(),
                ..Default::default()
            };
            let id2 = db.insert_item(&mut c2).unwrap();

            let mut st = AppState::new(sm, Arc::clone(&db), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().expect("gfx");

            // 1. Centered wide view renders all 7 category pills including Link & Pinned coexisting
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();
            gfx.render_offscreen_png(860, 580, 1.0, &out_dir.join("wide_cats.png"), |c| {
                render_centered(c, &mut st, 860.0, 580.0, None);
            })
            .unwrap();
            for cat in ["all", "text", "link", "image", "file", "code", "pinned"] {
                assert!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::SelectCategory(cat.to_string())),
                    "centered view missing category pill '{cat}'"
                );
            }

            // 2. Minimal mode defaults to calm curated rail (keeps Link in Tag/Filter menu until pinned),
            //    and exposes dedicated Link icon on left rail immediately when user pins it!
            st.settings_mgr.settings.minimal_ui_mode = true;
            gfx.render_offscreen_png(380, 640, 1.0, &out_dir.join("minimal_rail_default.png"), |c| {
                render_minimal(c, &mut st, 380.0, 640.0, None);
            })
            .unwrap();
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SelectCategory("link".to_string())),
                "calm default minimal rail should not crowd with link icon unless pinned"
            );
            st.settings_mgr.settings.toggle_minimal_rail_category("link");
            gfx.render_offscreen_png(380, 640, 1.0, &out_dir.join("minimal_rail.png"), |c| {
                render_minimal(c, &mut st, 380.0, 640.0, None);
            })
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SelectCategory("link".to_string())));
            st.settings_mgr.settings.toggle_minimal_rail_category("link");
            st.settings_mgr.settings.minimal_ui_mode = false;

            // 3. Multi-select bar (both compact & wide) exposes MultiToggleSelectAll and toggles cleanly
            st.multi_select_mode = true;
            assert!(!st.are_all_visible_cards_selected());
            st.toggle_select_all_visible_cards();
            assert!(st.are_all_visible_cards_selected());
            assert_eq!(st.selected_card_ids.len(), 2);
            st.toggle_select_all_visible_cards();
            assert!(!st.are_all_visible_cards_selected());
            assert!(st.multi_select_mode);

            for (w, h, wide) in [(360u32, 640u32, false), (860u32, 580u32, true)] {
                gfx.render_offscreen_png(w, h, 1.0, &out_dir.join(format!("multi_{w}.png")), |c| {
                    if wide {
                        render_centered(c, &mut st, w as f32, h as f32, None);
                    } else {
                        render_sidebar(c, &mut st, w as f32, h as f32, None);
                    }
                })
                .unwrap();
                assert!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::MultiToggleSelectAll),
                    "multi-select bar ({w}x{h}) missing Select All toggle button"
                );
            }

            // 4. ConfirmDelete overlay renders cleanly for PinnedCard, Snippet, and mixed BatchCards
            let scenarios = [
                (
                    "pinned",
                    PendingDeleteConfirm::PinnedCard {
                        id: id1,
                        preview: "https://github.com/1Than499/CopyBox".to_string(),
                    },
                    false,
                ),
                (
                    "snippet",
                    PendingDeleteConfirm::Snippet {
                        id: 99,
                        title: "日报模板 (;;daily)".to_string(),
                    },
                    false,
                ),
                (
                    "batch_mixed",
                    PendingDeleteConfirm::BatchCards {
                        all_ids: vec![id1, id2],
                        unpinned_ids: vec![id2],
                        pinned_count: 1,
                    },
                    true,
                ),
            ];
            for (tag, pending, expect_unpinned_btn) in scenarios {
                st.pending_delete_confirm = Some(pending);
                st.overlay = ActiveOverlay::ConfirmDelete;
                gfx.render_offscreen_png(
                    360,
                    640,
                    1.0,
                    &out_dir.join(format!("confirm_{tag}.png")),
                    |c| {
                        render_sidebar(c, &mut st, 360.0, 640.0, None);
                    },
                )
                .unwrap();
                assert!(st
                    .hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::OverlayCancel));
                assert!(st
                    .hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ConfirmDeleteProceedAll));
                assert_eq!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::ConfirmDeleteProceedUnpinnedOnly),
                    expect_unpinned_btn
                );
            }

            // 5. `reset_to_default_view` resets tab, category, search, scroll, selection & multi-select
            st.sidebar_view = SidebarView::Snippets;
            st.overlay = ActiveOverlay::ConfirmDelete;
            st.search_input.set_text("github");
            st.active_category = "link".to_string();
            st.list_scroll_y = 240.0;
            st.selected_index = 1;
            st.minimal_search_open = true;
            st.select_all_visible_cards();
            assert!(st.reset_to_default_view());
            assert_eq!(st.sidebar_view, SidebarView::Clipboard);
            assert_eq!(st.overlay, ActiveOverlay::None);
            assert!(st.pending_delete_confirm.is_none());
            assert!(st.search_input.text.is_empty());
            assert_eq!(st.active_category, "all");
            assert_eq!(st.list_scroll_y, 0.0);
            assert_eq!(st.selected_index, 0);
            assert!(!st.multi_select_mode);
            assert!(st.selected_card_ids.is_empty());
            assert!(!st.minimal_search_open);
            // Second call on already-default view needs no redundant SQLite requery
            assert!(!st.reset_to_default_view());

            // 6. Settings General view exposes ToggleResetViewOnShow toggle
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("默认列表");
            gfx.render_offscreen_png(360, 640, 1.0, &out_dir.join("settings_reset.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 640.0, None);
            })
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleResetViewOnShow));

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v520_rich_card_pill_minimal_mode_narrow_confirm_and_settings_render() {
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, PendingDeleteConfirm, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::{
            ClipboardItem, RichFormatPayload, RichOutputMode, RICH_FORMAT_NAME_HTML,
            RICH_FORMAT_NAME_RTF,
        };
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use std::sync::Arc;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v520_ui_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.language = "zh-CN".to_string();
            sm.settings.theme_mode = "Dark".to_string();
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();

            let mut rich_item = ClipboardItem {
                item_type: "Text".to_string(),
                content: "2026 年度财务核算报表（含颜色表格与字体样式）".to_string(),
                summary: "2026 年度财务核算报表（含颜色表格与字体样式）".to_string(),
                source_app: "Microsoft Excel".to_string(),
                source_process: "EXCEL.EXE".to_string(),
                sha256: "v520_ui_rich_1".to_string(),
                pending_rich_formats: vec![
                    RichFormatPayload {
                        format_name: RICH_FORMAT_NAME_HTML.to_string(),
                        raw_bytes: b"<html><body><table><tr><td>Q4</td><td>100%</td></tr></table></body></html>".to_vec(),
                    },
                    RichFormatPayload {
                        format_name: RICH_FORMAT_NAME_RTF.to_string(),
                        raw_bytes: b"{\\rtf1\\ansi 2026 Q4}".to_vec(),
                    },
                ],
                ..Default::default()
            };
            let rid = db.insert_item(&mut rich_item).unwrap();

            let mut st = AppState::new(sm, Arc::clone(&db), Arc::new(ClipboardGuard::new()));
            st.refresh_storage_usage();
            let gfx = GfxContext::new().expect("gfx");
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            // 1. Sidebar & Centered views emit per-card `原格式 | 纯文本` toggle hit zones with card_idx=None
            for (w, h, wide) in [(360u32, 640u32, false), (860u32, 580u32, true)] {
                gfx.render_offscreen_png(w, h, 1.0, &out_dir.join(format!("rich_{w}.png")), |c| {
                    if wide {
                        render_centered(c, &mut st, w as f32, h as f32, None);
                    } else {
                        render_sidebar(c, &mut st, w as f32, h as f32, None);
                    }
                })
                .unwrap();
                for mode in [RichOutputMode::Rich, RichOutputMode::Plain] {
                    let z = st
                        .hit_zones
                        .iter()
                        .find(|z| z.action == UiAction::SetCardRichMode(rid, mode))
                        .unwrap_or_else(|| panic!("missing rich pill {:?} in {w}x{h}", mode));
                    assert!(z.card_idx.is_none());
                }
            }

            // 2. Single-Line compact density also exposes a clickable rich-mode toggle pill
            st.settings_mgr.settings.set_card_density("SingleLine");
            gfx.render_offscreen_png(360, 640, 1.0, &out_dir.join("rich_single.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 640.0, None);
            })
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| matches!(z.action, UiAction::SetCardRichMode(id, _) if id == rid)));
            st.settings_mgr.settings.set_card_density("Comfortable");

            // 3. Minimal Stream Mode exposes inline `原格式 | 纯文本` pills cleanly
            st.settings_mgr.settings.minimal_ui_mode = true;
            gfx.render_offscreen_png(380, 640, 1.0, &out_dir.join("rich_minimal.png"), |c| {
                render_minimal(c, &mut st, 380.0, 640.0, None);
            })
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCardRichMode(rid, RichOutputMode::Rich)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetCardRichMode(rid, RichOutputMode::Plain)));
            st.settings_mgr.settings.minimal_ui_mode = false;

            // 4. Audit regression: narrow scaled ConfirmDelete (214 DIP wide) stacks 3 buttons with ZERO overlap!
            st.pending_delete_confirm = Some(PendingDeleteConfirm::BatchCards {
                all_ids: vec![rid, 999],
                unpinned_ids: vec![rid],
                pinned_count: 1,
            });
            st.overlay = ActiveOverlay::ConfirmDelete;
            gfx.render_offscreen_png(214, 460, 1.0, &out_dir.join("confirm_narrow.png"), |c| {
                render_sidebar(c, &mut st, 214.0, 460.0, None);
            })
            .unwrap();
            // Use `.rfind` so we check the actual Cancel button rect (not the full-screen backdrop dismiss zone!)
            let r_cancel = st
                .hit_zones
                .iter()
                .rfind(|z| z.action == UiAction::OverlayCancel)
                .unwrap()
                .rect;
            let r_all = st
                .hit_zones
                .iter()
                .rfind(|z| z.action == UiAction::ConfirmDeleteProceedAll)
                .unwrap()
                .rect;
            let r_unpin = st
                .hit_zones
                .iter()
                .rfind(|z| z.action == UiAction::ConfirmDeleteProceedUnpinnedOnly)
                .unwrap()
                .rect;
            let overlaps = |a: crate::gfx::RectF, b: crate::gfx::RectF| {
                a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
            };
            assert!(!overlaps(r_cancel, r_all), "Cancel and Danger buttons must NEVER overlap");
            assert!(!overlaps(r_cancel, r_unpin), "Cancel and Unpinned buttons must NEVER overlap");
            assert!(!overlaps(r_all, r_unpin), "Danger and Unpinned buttons must NEVER overlap");
            st.overlay = ActiveOverlay::None;
            st.pending_delete_confirm = None;

            // 5. Settings renders Rich Text controls & Storage Rich Cache cleaner button
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("富文本");
            gfx.render_offscreen_png(360, 720, 1.0, &out_dir.join("settings_rich.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 720.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::TogglePreserveRichText));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetDefaultRichOutputMode("Rich")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetRichMaxItemMb(4)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SetRichMaxItems(500)));

            st.settings_search_input.set_text("存储");
            gfx.render_offscreen_png(360, 720, 1.0, &out_dir.join("settings_storage.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 720.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::CleanRichCacheNow));

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v521_christmas_display_version_and_color_emoji_render() {
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::context_menu::build_tray_context_menu;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::popup_menu::{measure_popup_menu, render_popup_menu_surface};
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, SidebarView, UiAction};
        use crate::widgets::ThemeRuntime;

        assert_eq!(copybox_core::APP_VERSION, "5.2.5");
        assert_eq!(copybox_core::APP_DISPLAY_VERSION, "5.2.5");

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v521_xmas_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let custom_out = std::env::var("COPYBOX_V521_VERIFY_DIR")
                .ok()
                .map(std::path::PathBuf::from);
            let out_dir = custom_out.clone().unwrap_or_else(|| tmp_dir.join("renders"));
            let _ = std::fs::create_dir_all(&out_dir);

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.theme_mode = "Dark".to_string();
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let mut gfx = GfxContext::new().unwrap();

            // 1. Seeded welcome card & JSON snippet carry `5.2.5`
            assert!(
                st.cards.iter().any(|it| it.content.contains("5.2.5")),
                "seeded items should mention 5.2.5"
            );

            // 2. Sidebar Settings (header version pill + About card) at 100% and 140% scale
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("关于");
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &out_dir.join("v521_xmas_sidebar_settings.png"),
                |c| render_sidebar(c, &mut st, 360.0, 520.0, None),
            )
            .unwrap();
            let sb_ver = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::OpenGithubReleases)
                .expect("sidebar version badge");
            assert!(
                sb_ver.rect.w >= 52.0 && sb_ver.rect.x + sb_ver.rect.w <= 355.0,
                "sidebar version badge out of bounds: {:?}",
                sb_ver.rect
            );

            gfx.set_font_size_percent(140);
            st.settings_mgr.settings.font_size_percent = 140;
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &out_dir.join("v521_xmas_sidebar_settings_140.png"),
                |c| render_sidebar(c, &mut st, 360.0, 520.0, None),
            )
            .unwrap();
            let sb_ver_140 = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::OpenGithubReleases)
                .expect("sidebar 140% version badge");
            assert!(
                sb_ver_140.rect.w >= 52.0 && sb_ver_140.rect.w <= 86.5,
                "sidebar 140% badge width unexpected: {:?}",
                sb_ver_140.rect
            );
            gfx.set_font_size_percent(100);
            st.settings_mgr.settings.font_size_percent = 100;

            // 3. Centered Settings modal version badge
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.overlay = ActiveOverlay::CenteredSettings;
            st.settings_search_input.set_text("关于");
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &out_dir.join("v521_xmas_centered_settings.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::OpenGithubReleases));
            st.overlay = ActiveOverlay::None;

            // 4. Minimal Settings version badge
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.sidebar_view = SidebarView::Settings;
            gfx.render_offscreen_png(
                380,
                520,
                1.5,
                &out_dir.join("v521_xmas_minimal_settings.png"),
                |c| render_minimal(c, &mut st, 380.0, 520.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::OpenGithubReleases));

            // 5. Tray Popup Menu header displays `v5.2.5`
            let (tray_hdr, tray_entries) =
                build_tray_context_menu("zh-CN", false, false, false, false);
            assert_eq!(tray_hdr.version, "v5.2.5");
            let tray_metrics = measure_popup_menu(&gfx, Some(&tray_hdr), &tray_entries, 700.0);
            let th = ThemeRuntime::from_state(&st);
            gfx.render_offscreen_png(
                tray_metrics.surface_w.ceil() as u32,
                tray_metrics.surface_h.ceil() as u32,
                1.5,
                &out_dir.join("v521_xmas_tray_menu.png"),
                |c| {
                    render_popup_menu_surface(
                        c,
                        &th,
                        Some(&tray_hdr),
                        &tray_entries,
                        &tray_metrics,
                        Some(0),
                        None,
                        0.0,
                    );
                },
            )
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v521_five_ux_features_customize_minimal_top_fulldata_linked_search() {
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::models::{ClipboardItem, SnippetItem};
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{AppState, ScrollbarTarget, SidebarView, UiAction};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v521_five_ux_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let custom_out = std::env::var("COPYBOX_V521_FIVE_VERIFY_DIR")
                .ok()
                .map(std::path::PathBuf::from);
            let out_dir = custom_out.unwrap_or_else(|| tmp_dir.join("renders"));
            let _ = std::fs::create_dir_all(&out_dir);

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();

            // Seed rich set of 14 items so lists genuinely scroll past Back-to-Top threshold
            let sample_texts = [
                ("Text", "报销发票清单：2026 Q4 差旅与办公采购明细已归档，请核对。", true, "WPS Writer"),
                ("Code", "fn main() {\n    println!(\"CopyBox v5.2.🎄\");\n}", false, "VS Code"),
                ("Link", "https://github.com/1Than499/CopyBox/releases", false, "Microsoft Edge"),
                ("Text", "会议纪要：本周五下午 3 点评审前端界面改版与性能优化方案。", false, "Feishu"),
                ("Text", "项目进度同步：极简模式卡片边框与间距已优化，深浅主题对比更清晰。", false, "WeChat"),
                ("Text", "快递单号 SF1029384756123 预计明日上午送达前台。", false, "Chrome"),
                ("Text", "设计规范：卡片圆角 7.5px，间距 6px，焦点态蓝色高亮描边。", false, "Figma"),
                ("Text", "SQL 查询模板：SELECT id, summary FROM ClipboardItems LIMIT 50;", false, "DataGrip"),
                ("Text", "客户对接人：林经理 138-0000-1234（北京朝阳区）", false, "DingTalk"),
                ("Text", "待办清单：1. 核对版本说明 2. 生成最新截图 3. 发布圣诞版", false, "Notion"),
                ("Text", "常用命令：cargo test --workspace -- --test-threads=4", false, "Windows Terminal"),
                ("Text", "圣诞贺卡文案：愿你新的一年代码无 Bug，剪贴板井井有条 🎄", false, "Notepad"),
                ("Text", "运维记录：数据库定期 VACUUM 后体积缩减 42%，运行丝滑。", false, "Terminal"),
                ("Text", "产品建议：支持自定义搜索栏快捷按钮与分类排序，提升高频效率。", false, "Feishu"),
                ("Text", "备份提示：完整数据 .zip 内含数据库快照、全部截图与可读 CSV 表格。", false, "WPS Writer"),
            ];
            for (i, (itype, body, pinned, app)) in sample_texts.iter().enumerate() {
                let mut it = ClipboardItem {
                    item_type: (*itype).to_string(),
                    content: (*body).to_string(),
                    summary: (*body).chars().take(48).collect(),
                    source_app: (*app).to_string(),
                    source_process: (*app).to_string(),
                    is_pinned: *pinned,
                    sha256: format!("five_ux_sha_{i}"),
                    ..Default::default()
                };
                db.insert_item(&mut it).unwrap();
            }

            let mut sn1 = SnippetItem {
                title: "公司发票抬头".to_string(),
                content: "北京示例科技有限公司 税号 91110105MA00ABC123".to_string(),
                folder: "财务".to_string(),
                shortcut_alias: "fp".to_string(),
                is_pinned: true,
                ..Default::default()
            };
            let sn1_id = db.insert_snippet(&mut sn1).unwrap();
            let mut sn2 = SnippetItem {
                title: "标准邮件落款".to_string(),
                content: "Best regards,\nCopyBox Team".to_string(),
                folder: "办公".to_string(),
                ..Default::default()
            };
            db.insert_snippet(&mut sn2).unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.theme_mode = "Dark".to_string();
            let mut st = AppState::new(mgr, Arc::clone(&db), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().expect("gfx");

            // 1. Minimal Mode card differentiation (Dark & Light) + Back-to-Top button when scrolled
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.list_scroll_y = 0.0;
            gfx.render_offscreen_png(380, 560, 1.5, &out_dir.join("v521_5ux_minimal_dark.png"), |c| {
                render_minimal(c, &mut st, 380.0, 560.0, None);
            })
            .unwrap();
            assert!(
                !st.hit_zones.iter().any(|z| matches!(z.action, UiAction::ScrollToTop(_))),
                "Back-to-top must stay hidden at scroll_y = 0"
            );

            st.settings_mgr.settings.theme_mode = "Light".to_string();
            gfx.render_offscreen_png(380, 560, 1.5, &out_dir.join("v521_5ux_minimal_light.png"), |c| {
                render_minimal(c, &mut st, 380.0, 560.0, None);
            })
            .unwrap();

            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.list_scroll_y = 260.0;
            gfx.render_offscreen_png(
                380,
                560,
                1.5,
                &out_dir.join("v521_5ux_minimal_scrolled_topbtn.png"),
                |c| render_minimal(c, &mut st, 380.0, 560.0, None),
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ScrollToTop(ScrollbarTarget::CardList)),
                "Minimal feed must show ScrollToTop button when scrolled down"
            );
            st.settings_mgr.settings.minimal_ui_mode = false;

            // 2. Sidebar & Centered Back-to-Top button + Custom Search Bar Buttons & Category Pills
            st.settings_mgr.settings.toggle_search_toolbar_button("scratchpad");
            assert!(st.settings_mgr.settings.move_search_toolbar_button("multi_select", -1));
            st.settings_mgr.settings.toggle_visible_category("code");
            assert!(st.settings_mgr.settings.move_visible_category("image", -1));
            assert!(st.settings_mgr.settings.move_visible_category("image", -1));

            st.list_scroll_y = 240.0;
            gfx.render_offscreen_png(
                360,
                600,
                1.5,
                &out_dir.join("v521_5ux_sidebar_custom_topbtn.png"),
                |c| render_sidebar(c, &mut st, 360.0, 600.0, None),
            )
            .unwrap();
            assert!(!st.hit_zones.iter().any(|z| z.action == UiAction::ToggleScratchpad));
            assert!(!st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SelectCategory("code".to_string())));
            let multi_x = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::ToggleMultiSelectMode)
                .unwrap()
                .rect
                .x;
            let density_x = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::ToggleCompactListMode)
                .unwrap()
                .rect
                .x;
            assert!(multi_x < density_x, "Reordered multi_select must appear before density");
            let img_cat_x = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SelectCategory("image".to_string()))
                .unwrap()
                .rect
                .x;
            let txt_cat_x = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SelectCategory("text".to_string()))
                .unwrap()
                .rect
                .x;
            assert!(img_cat_x < txt_cat_x, "Reordered image category must appear before text");
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ScrollToTop(ScrollbarTarget::CardList)));

            // Centered mode also respects custom buttons + shows ScrollToTop
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            gfx.render_offscreen_png(
                860,
                540,
                1.5,
                &out_dir.join("v521_5ux_centered_custom_topbtn.png"),
                |c| render_centered(c, &mut st, 860.0, 540.0, None),
            )
            .unwrap();
            assert!(!st.hit_zones.iter().any(|z| z.action == UiAction::ToggleScratchpad));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ScrollToTop(ScrollbarTarget::CardList)));
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.reset_search_toolbar_buttons();
            st.settings_mgr.settings.reset_visible_categories();
            st.list_scroll_y = 0.0;

            // 3. Linked Clipboard <-> Snippets Search (ON vs OFF)
            st.settings_mgr.settings.link_clipboard_and_snippets_search = true;
            st.search_input.set_text("发票");
            st.snippet_search_input.set_text("发票");
            st.refresh_cards();
            assert_eq!(st.linked_snippet_hits.len(), 1);
            assert_eq!(st.linked_snippet_hits[0].id, sn1_id);
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &out_dir.join("v521_5ux_linked_search_clipboard.png"),
                |c| render_sidebar(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::SnippetActivate(sn1_id)));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::JumpLinkedSnippets));

            st.sidebar_view = SidebarView::Snippets;
            st.refresh_snippets();
            // Pinned item matched in Pinned Favorites; search "会议" hits an UNPINNED clipboard item!
            st.search_input.set_text("会议");
            st.snippet_search_input.set_text("会议");
            st.refresh_snippets();
            assert_eq!(st.linked_clipboard_hits.len(), 1);
            let linked_clip_id = st.linked_clipboard_hits[0].id;
            gfx.render_offscreen_png(
                360,
                560,
                1.5,
                &out_dir.join("v521_5ux_linked_search_snippets.png"),
                |c| render_sidebar(c, &mut st, 360.0, 560.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::LinkedClipActivate(linked_clip_id)));

            // Turning linked search OFF clears cross-tab hits cleanly
            st.settings_mgr.settings.link_clipboard_and_snippets_search = false;
            st.refresh_cards();
            st.refresh_snippets();
            assert!(st.linked_snippet_hits.is_empty());
            assert!(st.linked_clipboard_hits.is_empty());

            // 4. Settings UI renders Toolbar/Category customizer, Link Search toggle, and Full Data Export/Import
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("自定义");
            gfx.render_offscreen_png(
                360,
                840,
                1.5,
                &out_dir.join("v521_5ux_settings_customize.png"),
                |c| render_sidebar(c, &mut st, 360.0, 840.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleSearchToolbarButton("density")));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ResetSearchToolbarButtons));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleVisibleCategory("link".to_string())));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ResetVisibleCategories));

            st.settings_search_input.set_text("打通");
            gfx.render_offscreen_png(
                360,
                420,
                1.5,
                &out_dir.join("v521_5ux_settings_link_search.png"),
                |c| render_sidebar(c, &mut st, 360.0, 420.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ToggleLinkClipboardSnippetsSearch));

            st.settings_search_input.set_text("数据");
            gfx.render_offscreen_png(
                360,
                520,
                1.5,
                &out_dir.join("v521_5ux_settings_fulldata.png"),
                |c| render_sidebar(c, &mut st, 360.0, 520.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ExportFullData));
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::ImportFullData));

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_centered_header_pin_button_order_and_narrow_width() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::centered_view::render_centered;
        use crate::gfx::{GfxContext, RectF};
        use crate::state::{AppState, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("copybox_centered_pin_hdr_test");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.window_mode = "Centered".to_string();
            sm.settings.language = "zh-CN".to_string();
            sm.settings.minimal_ui_mode = false;
            let guard = std::sync::Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(sm, db.clone(), guard);
            st.is_pinned = true;
            let gfx = GfxContext::new().unwrap();
            let out_dir = tmp_dir.join("out");
            let _ = std::fs::create_dir_all(&out_dir);

            let find_rect = |st: &AppState, act: &UiAction| -> RectF {
                st.hit_zones
                    .iter()
                    .find(|z| &z.action == act)
                    .map(|z| z.rect)
                    .unwrap_or_else(|| panic!("Missing hit zone for {act:?}"))
            };

            for &(w, h, fname) in &[
                (860u32, 560u32, "centered_pin_wide.png"),
                (420u32, 480u32, "centered_pin_narrow.png"),
            ] {
                gfx.render_offscreen_png(w, h, 1.5, &out_dir.join(fname), |c| {
                    render_centered(c, &mut st, w as f32, h as f32, None);
                })
                .unwrap();
                let r_min_mode = find_rect(&st, &UiAction::ToggleMinimalUiMode);
                let r_lan = find_rect(&st, &UiAction::ToggleLanOverlay);
                let r_thm = find_rect(&st, &UiAction::QuickToggleTheme);
                let r_pin = find_rect(&st, &UiAction::TogglePinWindow);
                let r_set = find_rect(&st, &UiAction::OpenSettings);
                let r_min = find_rect(&st, &UiAction::MinimizeWindow);
                let r_cls = find_rect(&st, &UiAction::CloseWindow);

                let seq = [r_min_mode, r_lan, r_thm, r_pin, r_set, r_min, r_cls];
                for pair in seq.windows(2) {
                    assert!(
                        pair[0].x + pair[0].w <= pair[1].x + 0.01,
                        "Centered header buttons overlap at width {w}: {:?} vs {:?}",
                        pair[0],
                        pair[1]
                    );
                }
                let r_tab_snip = find_rect(&st, &UiAction::SwitchTab(SidebarView::Snippets));
                assert!(
                    r_tab_snip.x + r_tab_snip.w <= r_min_mode.x + 0.01,
                    "Centered tab switcher overlaps right controls at width {w}: tab={:?} first_btn={:?}",
                    r_tab_snip,
                    r_min_mode
                );
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_card_source_icon_and_minimal_source_toggle_renders() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{AppState, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::ClipboardItem;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_source_icon_test_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let out_dir = std::env::var("COPYBOX_SOURCE_ICON_VERIFY_DIR")
                .ok()
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| tmp_dir.join("renders"));
            std::fs::create_dir_all(&out_dir).unwrap();

            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();
            for (i, (kind, txt, app, proc_name, pinned)) in [
                ("Text", "项目周报：完成极简与常规模式来源图标显示与设置开关，并补充多模式离屏视觉验收。", "Microsoft Edge", "msedge.exe", true),
                ("Code", "pub fn draw_source_app_icon(c: &mut Canvas, rect: RectF) {\n    println!(\"Clean right icon!\");\n}", "Visual Studio Code", "Code.exe", false),
                ("Link", "https://github.com/1Than499/CopyBox/releases/tag/v5.2.1", "Google Chrome", "chrome.exe", false),
                ("Text", "财务审批单 #2026-1225：请核对报销凭证和发票抬头信息后提交。", "Windows Explorer", "explorer.exe", false),
            ]
            .iter()
            .enumerate()
            {
                let mut item = ClipboardItem {
                    item_type: (*kind).to_string(),
                    content: (*txt).to_string(),
                    summary: (*txt).chars().take(48).collect(),
                    source_app: (*app).to_string(),
                    source_process: (*proc_name).to_string(),
                    is_pinned: *pinned,
                    sha256: format!("source_icon_sha_{i}"),
                    ..Default::default()
                };
                db.insert_item(&mut item).unwrap();
            }

            // Pre-extract real explorer.exe / notepad.exe icons into local cache so screenshots show real Windows icons!
            let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, "explorer.exe");
            let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, "msedge.exe");

            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.language = "zh-CN".to_string();
            sm.settings.theme_mode = "Dark".to_string();
            let guard = std::sync::Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(sm, db.clone(), guard);
            st.reload_all();
            assert!(st.settings_mgr.settings.minimal_show_source_icon);
            assert!(!st.settings_mgr.settings.is_card_source_icon_mode());

            let gfx = GfxContext::new().unwrap();

            // 1. Minimal mode: source icon ON vs OFF
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.minimal_show_source_icon = true;
            gfx.render_offscreen_png(360, 520, 1.5, &out_dir.join("minimal_source_icon_on.png"), |c| {
                render_minimal(c, &mut st, 360.0, 520.0, None);
            })
            .unwrap();
            assert!(st.minimal_layout_show_source_icon);

            st.settings_mgr.settings.minimal_show_source_icon = false;
            gfx.render_offscreen_png(360, 520, 1.5, &out_dir.join("minimal_source_icon_off.png"), |c| {
                render_minimal(c, &mut st, 360.0, 520.0, None);
            })
            .unwrap();
            assert!(!st.minimal_layout_show_source_icon);

            // 2. Standard Sidebar mode: Bottom Text vs Right Icon (Comfortable)
            st.settings_mgr.settings.minimal_ui_mode = false;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.set_card_density("Comfortable");
            st.settings_mgr.settings.set_card_source_display_mode("Text");
            gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("sidebar_source_text.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, None);
            })
            .unwrap();

            st.settings_mgr.settings.set_card_source_display_mode("Icon");
            gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("sidebar_source_icon.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, None);
            })
            .unwrap();

            // 3. Standard Single-Line density with Right Icon
            st.settings_mgr.settings.set_card_density("SingleLine");
            gfx.render_offscreen_png(380, 460, 1.5, &out_dir.join("singleline_source_icon.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 460.0, None);
            })
            .unwrap();

            // 4. Standard Centered wide mode with Right Icon
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.settings_mgr.settings.set_card_density("Comfortable");
            gfx.render_offscreen_png(860, 540, 1.5, &out_dir.join("centered_source_icon.png"), |c| {
                render_centered(c, &mut st, 860.0, 540.0, None);
            })
            .unwrap();

            // 5. Settings search "来源" must expose BOTH Minimal source-icon toggle AND Regular Text/Icon switcher!
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("来源");
            gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("settings_source_display.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, None);
            })
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleMinimalShowSourceIcon),
                "Missing MinimalShowSourceIcon toggle in Settings!"
            );
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SetCardSourceDisplayMode("Text")),
                "Missing CardSourceDisplayMode(Text) button in Settings!"
            );
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::SetCardSourceDisplayMode("Icon")),
                "Missing CardSourceDisplayMode(Icon) button in Settings!"
            );

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_custom_categories_rename_add_and_14_quick_tools_with_minimal() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, FocusedField, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::{ClipboardItem, CustomCategoryDef};
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_custom_cat_tools_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let out_dir = std::env::var("COPYBOX_CUSTOM_CAT_TOOLS_VERIFY_DIR")
                .ok()
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| tmp_dir.join("renders"));
            std::fs::create_dir_all(&out_dir).unwrap();

            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();
            for (i, (kind, txt, app, proc_name)) in [
                ("Text", "报销发票：北京示例科技有限公司 税号 91110105MA00ABC123", "Microsoft Edge", "msedge.exe"),
                ("Text", "晚上 7 点团队聚餐地址发群里了", "WeChat", "WeChat.exe"),
                ("Code", "cargo test --workspace -- --test-threads=4", "Windows Terminal", "WindowsTerminal.exe"),
                ("Link", "https://github.com/1Than499/CopyBox", "Google Chrome", "chrome.exe"),
            ]
            .iter()
            .enumerate()
            {
                let mut it = ClipboardItem {
                    item_type: (*kind).to_string(),
                    content: (*txt).to_string(),
                    summary: (*txt).chars().take(48).collect(),
                    source_app: (*app).to_string(),
                    source_process: (*proc_name).to_string(),
                    sha256: format!("cat_tool_sha_{i}"),
                    ..Default::default()
                };
                db.insert_item(&mut it).unwrap();
            }

            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.language = "zh-CN".to_string();
            sm.settings.theme_mode = "Dark".to_string();
            // Enable 8 quick tools (original 4 + 4 promoted from Settings!)
            for extra in ["pause_monitor", "rich_mode", "auto_mask", "source_display"] {
                sm.settings.toggle_search_toolbar_button(extra);
            }
            // Rename built-in "text" -> "笔记" and add 2 custom categories ("微信", "发票")
            sm.settings.set_builtin_category_label("text", "笔记");
            let wx_key = sm
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_wx01".to_string(),
                    name: "微信".to_string(),
                    base_type: "all".to_string(),
                    match_keywords: String::new(),
                    match_apps: "WeChat".to_string(),
                    match_tag: String::new(),
                })
                .unwrap();
            let inv_key = sm
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_inv01".to_string(),
                    name: "发票".to_string(),
                    base_type: "text".to_string(),
                    match_keywords: "发票,税号".to_string(),
                    match_apps: String::new(),
                    match_tag: String::new(),
                })
                .unwrap();
            // Put custom categories right up front so Minimal rail displays them immediately too!
            sm.settings.visible_categories = vec![
                wx_key.clone(),
                inv_key.clone(),
                "text".to_string(),
                "link".to_string(),
                "image".to_string(),
                "file".to_string(),
            ];

            let guard = std::sync::Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(sm, db.clone(), guard);
            st.reload_all();
            let gfx = GfxContext::new().unwrap();

            // 1. Sidebar with 8 quick tools (wraps to 2nd row cleanly) + custom category active filtering!
            st.active_category = inv_key.clone();
            st.refresh_cards();
            assert_eq!(st.cards.len(), 1, "Custom category '发票' must filter strictly to 1 matching invoice card");
            assert!(st.cards[0].content.contains("发票"));

            st.active_category = "all".to_string();
            st.refresh_cards();
            assert_eq!(st.cards.len(), 4);
            gfx.render_offscreen_png(360, 560, 1.5, &out_dir.join("sidebar_8_tools_and_custom_cats.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 560.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::TogglePauseMonitoring));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleRichDefaultOutputMode));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageToolbarButtonsOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageCategoriesOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SelectCategory(wx_key.clone())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SelectCategory(inv_key.clone())));

            // 2. Centered wide mode with 8 quick tools + custom categories + inline right-end edit buttons
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            gfx.render_offscreen_png(860, 540, 1.5, &out_dir.join("centered_8_tools_and_custom_cats.png"), |c| {
                render_centered(c, &mut st, 860.0, 540.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::TogglePauseMonitoring));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageToolbarButtonsOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageCategoriesOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SelectCategory(wx_key.clone())));

            // 2b. Centered wide mode default 4 buttons (1-row toolbar) also shows both right-end edit buttons cleanly
            let saved_btns = st.settings_mgr.settings.search_toolbar_buttons.clone();
            st.settings_mgr.settings.reset_search_toolbar_buttons();
            gfx.render_offscreen_png(860, 540, 1.5, &out_dir.join("centered_4_tools_inline_edit.png"), |c| {
                render_centered(c, &mut st, 860.0, 540.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageToolbarButtonsOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageCategoriesOverlay));
            st.settings_mgr.settings.search_toolbar_buttons = saved_btns;

            // 3. Minimal mode: pin custom categories explicitly onto Minimal rail + bottom `⋯` More menu + expanded search quick tools strip!
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.minimal_rail_categories = vec![
                wx_key.clone(),
                inv_key.clone(),
            ];
            st.minimal_search_open = true;
            st.active_category = wx_key.clone();
            st.refresh_cards();
            assert_eq!(st.cards.len(), 1);
            assert_eq!(st.cards[0].source_app, "WeChat");
            gfx.render_offscreen_png(360, 540, 1.5, &out_dir.join("minimal_custom_cat_rail_and_tools.png"), |c| {
                render_minimal(c, &mut st, 360.0, 540.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenMinimalQuickToolsMenu));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenManageToolbarButtonsOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::TogglePauseMonitoring));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SelectCategory(wx_key.clone())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SelectCategory(inv_key.clone())));

            // 3b. Default calm Light Minimal Mode at user-reported compact 360x460 height (visual regression capture)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.settings_mgr.settings.minimal_rail_categories = copybox_core::models::default_minimal_rail_categories();
            st.minimal_search_open = false;
            st.active_category = "all".to_string();
            st.refresh_cards();
            gfx.render_offscreen_png(360, 460, 2.0, &out_dir.join("minimal_light_calm_rail_360x460.png"), |c| {
                render_minimal(c, &mut st, 360.0, 460.0, None);
            })
            .unwrap();
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();

            // 4. Settings page: verify 14 quick buttons (2-col candidates) + "+ Add" / "✎ Edit" / "🗑 Delete" category controls
            st.settings_mgr.settings.minimal_ui_mode = false;
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("排序");
            gfx.render_offscreen_png(360, 740, 1.5, &out_dir.join("settings_14_tools_and_cat_custom.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 740.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenAddCategoryOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenEditCategoryOverlay("all".to_string())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleMinimalRailCategory("image".to_string())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleMinimalRailCategory(wx_key.clone())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenEditCategoryOverlay(wx_key.clone())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::DeleteCustomCategory(wx_key.clone())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleSearchToolbarButton("pause_monitor")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleSearchToolbarButton("clear_clipboard")));

            // 5. Add Custom Category modal overlay
            st.edit_cat_target_id = None;
            st.edit_cat_is_builtin = false;
            st.edit_cat_name.set_text("工作待办");
            st.edit_cat_base_type = "text".to_string();
            st.edit_cat_keywords.set_text("待办,会议,周报");
            st.edit_cat_apps.set_text("Feishu,WeChat");
            st.overlay = ActiveOverlay::EditCategory;
            st.focused = FocusedField::CategoryName;
            gfx.render_offscreen_png(420, 480, 1.5, &out_dir.join("modal_add_custom_category.png"), |c| {
                render_sidebar(c, &mut st, 420.0, 480.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::CategoryModalSave));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::CategoryModalSetBaseType("link")));

            // 6. Rename Built-in Category modal overlay
            st.edit_cat_target_id = Some("text".to_string());
            st.edit_cat_is_builtin = true;
            st.edit_cat_name.set_text("笔记");
            gfx.render_offscreen_png(400, 340, 1.5, &out_dir.join("modal_rename_builtin_category.png"), |c| {
                render_sidebar(c, &mut st, 400.0, 340.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::CategoryModalSave));

            // 7. Main-view Manage Categories & Manage Toolbar Buttons dedicated modals!
            st.sidebar_view = SidebarView::Clipboard;
            st.overlay = ActiveOverlay::ManageCategories;
            st.manage_modal_scroll_y = 0.0;
            gfx.render_offscreen_png(420, 520, 1.5, &out_dir.join("modal_manage_categories.png"), |c| {
                render_sidebar(c, &mut st, 420.0, 520.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenAddCategoryOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenEditCategoryOverlay("all".to_string())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleMinimalRailCategory("image".to_string())));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleMinimalRailCategory(wx_key.clone())));

            st.overlay = ActiveOverlay::ManageToolbarButtons;
            st.manage_modal_scroll_y = 0.0;
            gfx.render_offscreen_png(420, 520, 1.5, &out_dir.join("modal_manage_toolbar_buttons.png"), |c| {
                render_sidebar(c, &mut st, 420.0, 520.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleSearchToolbarButton("pause_monitor")));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ResetSearchToolbarButtons));

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v521_audit_linked_sync_narrow_compact_and_modal_hover_isolation() {
        use crate::gfx::GfxContext;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::{ClipboardItem, SnippetItem};
        use copybox_core::settings::SettingsManager;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "cb_v521_ui_audit_{}",
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.storage_directory = tmp_dir.to_string_lossy().into_owned();
            mgr.settings.link_clipboard_and_snippets_search = true;
            mgr.settings.card_density = "SingleLine".to_string();

            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();
            let mut item = ClipboardItem {
                item_type: "Text".to_string(),
                content: "Alpha linked item content".to_string(),
                summary: "Alpha linked item".to_string(),
                custom_tag: "工作".to_string(),
                sha256: "v521-ui-card-1".to_string(),
                ..Default::default()
            };
            db.insert_item(&mut item).unwrap();
            let mut snip = SnippetItem {
                title: "Alpha Snippet".to_string(),
                content: "Alpha snippet body".to_string(),
                ..Default::default()
            };
            db.insert_snippet(&mut snip).unwrap();

            let guard = std::sync::Arc::new(copybox_win::clipboard::ClipboardGuard::new());
            let mut st = AppState::new(mgr, db.clone(), guard);
            st.search_input.set_text("Alpha");
            st.refresh_cards();
            assert_eq!(st.linked_snippet_hits.len(), 1);

            // 1. Deleting snippet and calling refresh_snippets MUST clear linked_snippet_hits immediately!
            db.delete_snippet(snip.id).unwrap();
            st.refresh_snippets();
            assert!(
                st.linked_snippet_hits.is_empty(),
                "linked_snippet_hits must never retain ghost deleted snippets"
            );

            // 2. Narrow single-line compact row (210 DIP) renders cleanly & hover stays within bounds
            let gfx = GfxContext::new().expect("gfx init");
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();
            st.search_input.clear();
            st.refresh_cards();
            st.sidebar_view = SidebarView::Clipboard;
            st.overlay = ActiveOverlay::None;
            gfx.render_offscreen_png(210, 320, 1.0, &out_dir.join("narrow_single.png"), |c| {
                render_sidebar(c, &mut st, 210.0, 320.0, Some((100.0, 145.0)));
            })
            .unwrap();
            assert!(!st.card_rects.is_empty());
            let card_r = st.card_rects[0].1;
            let card_mid = (card_r.x + card_r.w * 0.5, card_r.y + card_r.h * 0.5);

            // 3. When a modal overlay is open, hovering over card coordinates MUST NOT hover underlying cards!
            st.overlay = ActiveOverlay::ManageCategories;
            gfx.render_offscreen_png(360, 420, 1.0, &out_dir.join("modal_no_hover_leak.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 420.0, Some(card_mid));
            })
            .unwrap();
            assert!(
                st.hovered_card_idx.is_none(),
                "hovered_card_idx must remain None while a modal overlay is active"
            );

            // 4. EditCategory at cramped 260x280 keeps Save/Cancel accessible & unclipped
            st.overlay = ActiveOverlay::EditCategory;
            st.edit_cat_is_builtin = false;
            gfx.render_offscreen_png(260, 280, 1.0, &out_dir.join("edit_cat_cramped.png"), |c| {
                render_sidebar(c, &mut st, 260.0, 280.0, None);
            })
            .unwrap();
            let save_z = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::CategoryModalSave)
                .expect("Save button must exist even in 260x280 modal");
            assert!(save_z.rect.w > 40.0 && save_z.rect.h >= 24.0);
            assert!(save_z.rect.y + save_z.rect.h <= 280.0);

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v521_minimal_narrow_category_rows_no_overlap_and_perf_caches() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::{FontRole, GfxContext};
        use crate::minimal_view::render_minimal;
        use crate::state::{ActiveOverlay, AppState, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::{ClipboardItem, CustomCategoryDef};
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v521_narrow_perf_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            db.clear_all().unwrap();
            for i in 0..4 {
                let mut it = ClipboardItem {
                    item_type: "Text".to_string(),
                    content: format!("测试卡片 #{i} ghp_1234567890abcdef1234567890abcdef1234"),
                    summary: format!("测试卡片 #{i}"),
                    sha256: format!("v521_np_{i}"),
                    ..Default::default()
                };
                db.insert_item(&mut it).unwrap();
            }

            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.minimal_ui_mode = true;
            let wx_key = sm
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_wx_narrow".to_string(),
                    name: "微信工作群".to_string(),
                    base_type: "text".to_string(),
                    match_apps: "WeChat".to_string(),
                    ..Default::default()
                })
                .unwrap();
            // Place custom category first so it sits immediately in the first viewport of the narrow modal
            sm.settings.visible_categories.retain(|c| c != &wx_key);
            sm.settings.visible_categories.insert(0, wx_key.clone());
            let mut st = AppState::new(sm, db.clone(), std::sync::Arc::new(ClipboardGuard::new()));
            st.reload_all();
            let mut gfx = GfxContext::new().unwrap();

            // 1. DirectWrite width cache consistency + automatic invalidation on font scale change
            let w1 = gfx.measure_text_width("CopyBox 极简左轨", FontRole::Ui115);
            let w2 = gfx.measure_text_width("CopyBox 极简左轨", FontRole::Ui115);
            assert!((w1 - w2).abs() < 0.001);
            gfx.set_font_scales(1.35, 1.35);
            let w3 = gfx.measure_text_width("CopyBox 极简左轨", FontRole::Ui115);
            assert!(w3 > w1 + 4.0, "width cache must invalidate on font scale change");
            gfx.set_font_scales(1.0, 1.0);

            // 2. Single-row sensitive mask invalidation must NOT nuke whole-list layout version
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();
            gfx.render_offscreen_png(340, 460, 1.0, &out_dir.join("min_init.png"), |c| {
                render_minimal(c, &mut st, 340.0, 460.0, None);
            })
            .unwrap();
            let ver_before = st.minimal_layout_ver;
            assert!(ver_before > 0);
            assert!(st.minimal_row_measured[0]);
            let first_id = st.cards[0].id;
            st.invalidate_minimal_row_by_id(first_id);
            assert_eq!(st.minimal_layout_ver, ver_before);
            assert!(!st.minimal_row_measured[0]);
            assert!(st.minimal_row_measured[1]);

            // 3. Narrow Minimal 300px @ 140% zoom (~214 DIP): ManageCategories modal has zero overlap & accurate hit_test!
            st.overlay = ActiveOverlay::ManageCategories;
            gfx.render_offscreen_png(214, 420, 1.0, &out_dir.join("narrow_manage_cats.png"), |c| {
                render_minimal(c, &mut st, 214.0, 420.0, None);
            })
            .unwrap();
            let mini_z = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::ToggleMinimalRailCategory(wx_key.clone()))
                .expect("narrow ManageCategories must expose minimal rail pill")
                .rect;
            let hit = st.hit_test(mini_z.x + mini_z.w * 0.5, mini_z.y + mini_z.h * 0.5);
            assert_eq!(
                hit.map(|(_, z)| z.action.clone()),
                Some(UiAction::ToggleMinimalRailCategory(wx_key.clone())),
                "ToggleMinimalRailCategory pill must never be hijacked by ToggleVisibleCategory on narrow widths!"
            );

            // 4. Narrow Minimal Settings page (214 DIP) reserves >= 13 DIP right edge for scrollbar
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("排序");
            gfx.render_offscreen_png(214, 480, 1.0, &out_dir.join("narrow_settings_cats.png"), |c| {
                render_minimal(c, &mut st, 214.0, 480.0, None);
            })
            .unwrap();
            if let Some(del_z) = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::DeleteCustomCategory(wx_key.clone()))
            {
                assert!(
                    del_z.rect.x + del_z.rect.w <= 214.0 - 13.0 + 0.5,
                    "trailing delete button {:?} must leave >=13 DIP clearance for scrollbar",
                    del_z.rect
                );
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_issue37_expander_prefix_discoverability_and_edit_snippet_inline_controls() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::GfxContext;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, FocusedField, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_issue37_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let sm = SettingsManager::load_with_root(tmp_dir.clone());
            let mut st = AppState::new(sm, db.clone(), std::sync::Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().unwrap();
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            // 1. Even with enable_text_expander == false, searching "分号" or "短语" in Settings
            //    IMMEDIATELY reveals the toggle, all 4 prefix presets (including `,,`), AND custom input!
            assert!(!st.settings_mgr.settings.enable_text_expander);
            st.sidebar_view = SidebarView::Settings;
            for q in ["分号", "短语", "触发词"] {
                st.settings_search_input.set_text(q);
                st.settings_scroll_y = 0.0;
                gfx.render_offscreen_png(380, 620, 1.0, &out_dir.join(format!("set_{q}.png")), |c| {
                    render_sidebar(c, &mut st, 380.0, 620.0, None);
                })
                .unwrap();
                assert!(
                    st.hit_zones.iter().any(|z| z.action == UiAction::ToggleTextExpander),
                    "settings search '{q}' must match ToggleTextExpander"
                );
                assert!(
                    st.hit_zones.iter().any(|z| z.action == UiAction::SetTextExpanderPrefix(";;")),
                    "settings search '{q}' must show ;; prefix preset even when disabled"
                );
                assert!(
                    st.hit_zones.iter().any(|z| z.action == UiAction::SetTextExpanderPrefix(",,")),
                    "settings search '{q}' must show ,, prefix preset"
                );
                assert!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == UiAction::FocusField(FocusedField::ExpanderPrefix)),
                    "settings search '{q}' must expose custom expander prefix input field"
                );
            }

            // 2. EditSnippet modal shows 1-click "Enable Now" when expander is OFF, and switches to
            //    quick "Prefix ;;" cycler when expander is ON!
            st.sidebar_view = SidebarView::Snippets;
            st.overlay = ActiveOverlay::EditSnippet;
            st.edit_snippet_alias.set_text("daily");
            gfx.render_offscreen_png(420, 520, 1.0, &out_dir.join("edit_snip_off.png"), |c| {
                render_sidebar(c, &mut st, 420.0, 520.0, None);
            })
            .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::ToggleTextExpander),
                "EditSnippet modal must show 1-click Enable button when global expander is OFF"
            );

            st.settings_mgr.settings.enable_text_expander = true;
            gfx.render_offscreen_png(420, 520, 1.0, &out_dir.join("edit_snip_on.png"), |c| {
                render_sidebar(c, &mut st, 420.0, 520.0, None);
            })
            .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::CycleTextExpanderPrefix),
                "EditSnippet modal must show quick prefix switcher when global expander is ON"
            );

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_top_dock_sidebar_wide_minimal_and_copy_capture_sound_ui() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::state::{ActiveOverlay, AppState, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::models::ClipboardItem;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_top_dock_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            for i in 1..=10 {
                let mut it = ClipboardItem::default();
                it.item_type = if i % 3 == 0 {
                    "Link".to_string()
                } else {
                    "Text".to_string()
                };
                it.content = if i % 3 == 0 {
                    format!("https://github.com/Ethan499/CopyBox/issues/{i}")
                } else {
                    format!("CopyBox 顶部停靠多列卡片测试样本 #{i}\n支持 2~5 列自适应宽屏与复制成功提示音")
                };
                it.summary = it.default_auto_summary();
                it.source_app = "Explorer".to_string();
                it.source_process = "explorer".to_string();
                it.sha256 = format!("topdock_hash_{i}");
                let _ = db.insert_item(&mut it);
            }
            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.window_mode = "Sidebar".to_string();
            sm.settings.dock_edge = "Top".to_string();
            sm.settings.theme_mode = "Light".to_string();
            sm.settings.copy_capture_sound = true;
            let mut st = AppState::new(sm, db.clone(), std::sync::Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().unwrap();
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            // 1. Standard Top-Docked wide drawer (1480x320 -> 5 columns, no Minimize button!)
            gfx.render_offscreen_png(1480, 320, 1.0, &out_dir.join("top_wide.png"), |c| {
                render_centered(c, &mut st, 1480.0, 320.0, None);
            })
            .unwrap();
            assert_eq!(st.wide_cols, 5);
            assert!(
                !st.hit_zones.iter().any(|z| z.action == UiAction::MinimizeWindow),
                "top-docked sidebar must omit Minimize button"
            );
            assert!(st.card_rects.len() >= 5, "should render at least a full 5-column row");

            // 2. Settings drawer inside Top-Docked sidebar exposes Top dock option & CopyCaptureSound toggle
            st.overlay = ActiveOverlay::CenteredSettings;
            st.settings_search_input.set_text("顶部");
            gfx.render_offscreen_png(1280, 340, 1.0, &out_dir.join("top_set_dock.png"), |c| {
                render_centered(c, &mut st, 1280.0, 340.0, None);
            })
            .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::SetDockEdge("Top")),
                "Settings must expose Top dock edge option"
            );

            st.settings_search_input.set_text("复制成功提示音");
            gfx.render_offscreen_png(1280, 340, 1.0, &out_dir.join("top_set_sound.png"), |c| {
                render_centered(c, &mut st, 1280.0, 340.0, None);
            })
            .unwrap();
            assert!(
                st.hit_zones.iter().any(|z| z.action == UiAction::ToggleCopyCaptureSound),
                "Settings must expose CopyCaptureSound toggle"
            );

            // 3. Minimal mode in Top-Docked wide drawer (1200x300 -> multi-column minimal grid!)
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Clipboard;
            st.settings_mgr.settings.minimal_ui_mode = true;
            gfx.render_offscreen_png(1200, 300, 1.0, &out_dir.join("top_minimal.png"), |c| {
                render_minimal(c, &mut st, 1200.0, 300.0, None);
            })
            .unwrap();
            assert_eq!(st.wide_cols, 3);
            assert!(st.card_rects.len() >= 3);

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_update_banner_summary_modal_and_settings_controls() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, SidebarView, UiAction};
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_core::updater::{parse_github_release_json, UpdateCheckOutcome};
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_update_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let db = std::sync::Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut sm = SettingsManager::load_with_root(tmp_dir.clone());
            sm.settings.theme_mode = "Light".to_string();
            let mut st = AppState::new(sm, db.clone(), std::sync::Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().unwrap();
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            let sample_json = r###"{
                "tag_name": "v5.3.0",
                "name": "CopyBox v5.3.0 — 顶部停靠与复制提示音",
                "published_at": "2026-12-28T09:00:00Z",
                "html_url": "https://github.com/1Than499/CopyBox/releases/tag/v5.3.0",
                "body": "## ✨ 核心新增\n- **顶部屏幕停靠**：支持 1~5 列宽屏与极简多列网格\n- **复制成功提示音**：清脆双音确认并支持独立开关\n- **更新检测与摘要**：弹窗预览下版本更新内容\n### 🐛 修复优化\n- 修复 Win10 文件管理器搜索框与路径栏失焦问题\n- 完整适配 Windows 10/11 32 位系统",
                "assets": [
                    {"name": "CopyBox-v5.3.0-Windows-x64-Portable.zip", "size": 2550000},
                    {"name": "CopyBox-v5.3.0-Windows-x86-Portable.zip", "size": 2440000}
                ]
            }"###;
            let UpdateCheckOutcome::UpdateAvailable(info) =
                parse_github_release_json(sample_json, "5.2.1", false).unwrap()
            else {
                panic!("expected UpdateAvailable");
            };
            st.available_update = Some(info);
            assert!(st.should_show_update_banner());

            // 1. Sidebar feed renders non-intrusive update banner with click-to-open & dismiss
            gfx.render_offscreen_png(380, 560, 1.25, &out_dir.join("sb_update_banner.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 560.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::DismissUpdateBanner));

            // 2. Centered / Wide view renders update summary modal cleanly with Download / Skip / Cancel
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.overlay = ActiveOverlay::UpdateAvailable;
            gfx.render_offscreen_png(760, 520, 1.25, &out_dir.join("centered_update_modal.png"), |c| {
                render_centered(c, &mut st, 760.0, 520.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateDownloadUrl));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::SkipAvailableUpdate));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OverlayCancel));

            // 3. Top-Docked compact height (320 DIP) also fits UpdateAvailable modal cleanly!
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.dock_edge = "Top".to_string();
            gfx.render_offscreen_png(1120, 320, 1.0, &out_dir.join("top_update_modal.png"), |c| {
                render_centered(c, &mut st, 1120.0, 320.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateDownloadUrl));

            // 4. Settings About card exposes AutoCheck toggle, Check Updates button, AND found-update entry
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.dock_edge = "Right".to_string();
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("更新");
            gfx.render_offscreen_png(380, 560, 1.0, &out_dir.join("settings_about_update.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 560.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::ToggleAutoCheckUpdates));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::CheckForUpdatesManual));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateOverlay));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenGithubReleases));

            // 5. Minimal mode displays update banner too; ignoring version suppresses banner cleanly
            st.sidebar_view = SidebarView::Clipboard;
            st.settings_mgr.settings.minimal_ui_mode = true;
            gfx.render_offscreen_png(340, 500, 1.0, &out_dir.join("minimal_update_banner.png"), |c| {
                render_minimal(c, &mut st, 340.0, 500.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateOverlay));

            st.settings_mgr.settings.ignored_update_version = "5.3.0".to_string();
            assert!(!st.should_show_update_banner());

            if let Ok(preview_dir) = std::env::var("COPYBOX_SAVE_UPDATE_PREVIEW") {
                let dst = std::path::PathBuf::from(preview_dir);
                let _ = std::fs::create_dir_all(&dst);
                for f in [
                    "sb_update_banner.png",
                    "centered_update_modal.png",
                    "settings_about_update.png",
                ] {
                    let _ = std::fs::copy(out_dir.join(f), dst.join(f));
                }
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_mouse_wake_settings_render_and_hit_zones() {
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::models::MouseWakeMode;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::gfx::GfxContext;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{AppState, SidebarView, UiAction};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_mouse_wake_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.theme_mode = "Light".to_string();
            mgr.settings.mouse_wake_mode = "MiddleHold".to_string();
            mgr.settings.mouse_wake_hold_ms = 350;
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let mut gfx = GfxContext::new().unwrap();

            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("鼠标快唤");

            // 1. Standard 360px Sidebar Settings with Hold-Middle active -> all 5 modes + 3 hold presets hit-testable
            gfx.render_offscreen_png(
                360,
                540,
                1.5,
                &out_dir.join("mouse_wake_settings_100.png"),
                |c| render_sidebar(c, &mut st, 360.0, 540.0, None),
            )
            .unwrap();
            for expected in [
                UiAction::SetMouseWakeMode(MouseWakeMode::Off),
                UiAction::SetMouseWakeMode(MouseWakeMode::MiddleHold),
                UiAction::SetMouseWakeMode(MouseWakeMode::MiddleDouble),
                UiAction::SetMouseWakeMode(MouseWakeMode::XButton1Hold),
                UiAction::SetMouseWakeMode(MouseWakeMode::XButton2Hold),
                UiAction::SetMouseWakeHoldMs(250),
                UiAction::SetMouseWakeHoldMs(350),
                UiAction::SetMouseWakeHoldMs(500),
            ] {
                let z = st
                    .hit_zones
                    .iter()
                    .find(|h| h.action == expected)
                    .unwrap_or_else(|| panic!("missing mouse wake control {expected:?}"));
                assert!(
                    z.rect.w >= 70.0 && z.rect.x >= 0.0 && z.rect.x + z.rect.w <= 360.0,
                    "mouse wake button rect out of bounds: {expected:?} -> {:?}",
                    z.rect
                );
            }

            // 2. Dark 140% large-font stress check
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.font_size_percent = 140;
            gfx.set_font_size_percent(140);
            gfx.render_offscreen_png(
                360,
                540,
                1.5,
                &out_dir.join("mouse_wake_settings_140_dark.png"),
                |c| render_sidebar(c, &mut st, 360.0, 540.0, None),
            )
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|h| h.action == UiAction::SetMouseWakeHoldMs(350)));

            // 3. Double-Click Middle hides Hold duration row cleanly
            st.settings_mgr.settings.font_size_percent = 100;
            gfx.set_font_size_percent(100);
            st.settings_mgr.settings.mouse_wake_mode = "MiddleDouble".to_string();
            gfx.render_offscreen_png(
                360,
                540,
                1.0,
                &out_dir.join("mouse_wake_settings_double.png"),
                |c| render_sidebar(c, &mut st, 360.0, 540.0, None),
            )
            .unwrap();
            assert!(!st
                .hit_zones
                .iter()
                .any(|h| matches!(h.action, UiAction::SetMouseWakeHoldMs(_))));

            if let Ok(preview_dir) = std::env::var("COPYBOX_SAVE_MOUSE_WAKE_PREVIEW") {
                let dst = std::path::PathBuf::from(preview_dir);
                let _ = std::fs::create_dir_all(&dst);
                for f in [
                    "mouse_wake_settings_100.png",
                    "mouse_wake_settings_140_dark.png",
                ] {
                    let _ = std::fs::copy(out_dir.join(f), dst.join(f));
                }
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v522_audit_update_modal_top_dock_and_search_match() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::models::ClipboardItem;
        use copybox_core::settings::SettingsManager;
        use copybox_core::updater::{UpdateLineKind, UpdateReleaseInfo, UpdateSummaryLine};
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::{GfxContext, RectF};
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::{render_sidebar, settings_match};
        use crate::state::{ActiveOverlay, AppState, UiAction};

        // 1. Zero-allocation case-insensitive multi-word settings_match checks
        assert!(settings_match("250MS 长按", &["长按中键", "250ms 触发时长"]));
        assert!(settings_match("mouse   HOLD", &["Mouse Wake", "Middle Hold"]));
        assert!(!settings_match("mouse bluetooth", &["Mouse Wake", "Middle Hold"]));

        let rects_overlap = |a: RectF, b: RectF| -> bool {
            a.x + 0.5 < b.x + b.w
                && a.x + a.w > b.x + 0.5
                && a.y + 0.5 < b.y + b.h
                && a.y + a.h > b.y + 0.5
        };

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_v522_audit_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            for i in 0..9 {
                let mut it = ClipboardItem::default();
                it.item_type = if i % 3 == 0 { "Code" } else { "Text" }.to_string();
                it.content = format!(
                    "条目 #{i} — 极简顶部停靠多列精准测高回归验证，确保多行中文与 English 文本不截断、不重叠。"
                );
                it.summary = format!("条目 #{i}");
                it.sha256 = format!("v522_audit_hash_{i}");
                let _ = db.insert_item(&mut it);
            }

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.window_mode = "Sidebar".to_string();
            mgr.settings.dock_edge = "Top".to_string();
            mgr.settings.window_opacity = 0.72;
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let mut gfx = GfxContext::new().unwrap();

            let mock_update = UpdateReleaseInfo {
                tag_name: "v5.2.3".to_string(),
                version: "5.2.3".to_string(),
                title: "CopyBox v5.2.3 性能优化".to_string(),
                published_date: "2026-12-28".to_string(),
                html_url: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.3".to_string(),
                asset_hint: Some("CopyBox-v5.2.3-Windows-x64-Portable.zip".to_string()),
                download_url: Some("https://github.com/1Than499/CopyBox/releases/download/v5.2.3/CopyBox-v5.2.3-Windows-x64-Portable.zip".to_string()),
                asset_name: Some("CopyBox-v5.2.3-Windows-x64-Portable.zip".to_string()),
                asset_size: 2_500_000,
                asset_sha256: None,
                summary_lines: vec![
                    UpdateSummaryLine {
                        kind: UpdateLineKind::Heading,
                        text: "核心稳定性与性能".to_string(),
                    },
                    UpdateSummaryLine {
                        kind: UpdateLineKind::Bullet,
                        text: "修复鼠标快唤极速松手竞态与 32 位 PE Manifest 嵌入。".to_string(),
                    },
                    UpdateSummaryLine {
                        kind: UpdateLineKind::Bullet,
                        text: "新增多列网格行高缓存与更新摘要单次 DirectWrite 测高缓存。".to_string(),
                    },
                ],
            };
            st.available_update = Some(mock_update);
            st.overlay = ActiveOverlay::UpdateAvailable;

            // 2. Ultra-short Top-Docked Sidebar (960 x 220 DIP, 140% font scale) UpdateAvailable modal
            st.settings_mgr.settings.font_size_percent = 140;
            gfx.set_font_size_percent(140);
            gfx.render_offscreen_png(
                960,
                220,
                1.0,
                &out_dir.join("v522_topdock_220_update_modal.png"),
                |c| render_centered(c, &mut st, 960.0, 220.0, None),
            )
            .unwrap();
            assert!(
                st.update_modal_body_h >= 36.0 && st.update_modal_body_h < 200.0,
                "update_modal_body_h out of range: {}",
                st.update_modal_body_h
            );
            assert_eq!(st.update_modal_line_heights.len(), 3);
            let skip_r = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SkipAvailableUpdate)
                .expect("SkipAvailableUpdate hit zone")
                .rect;
            let later_r = st
                .hit_zones
                .iter()
                .rev()
                .find(|z| z.action == UiAction::OverlayCancel && z.rect.w < 160.0 && z.rect.h < 40.0 && z.rect.y > 100.0)
                .expect("Later button hit zone")
                .rect;
            let dl_r = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::OpenUpdateDownloadUrl)
                .expect("OpenUpdateDownloadUrl hit zone")
                .rect;
            let inst_r = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::StartSelfUpdate)
                .expect("StartSelfUpdate hit zone")
                .rect;
            for r in [skip_r, later_r, dl_r, inst_r] {
                assert!(
                    r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 960.0 && r.y + r.h <= 220.0,
                    "button out of 960x220 bounds: {r:?}"
                );
            }
            assert!(!rects_overlap(skip_r, later_r), "skip & later overlap: {skip_r:?} vs {later_r:?}");
            assert!(!rects_overlap(later_r, dl_r), "later & dl overlap: {later_r:?} vs {dl_r:?}");
            assert!(!rects_overlap(skip_r, dl_r), "skip & dl overlap: {skip_r:?} vs {dl_r:?}");
            assert!(!rects_overlap(dl_r, inst_r), "dl & inst overlap: {dl_r:?} vs {inst_r:?}");
            assert!(!rects_overlap(later_r, inst_r), "later & inst overlap: {later_r:?} vs {inst_r:?}");
            assert!(!rects_overlap(skip_r, inst_r), "skip & inst overlap: {skip_r:?} vs {inst_r:?}");

            // 3. Ultra-narrow 240px Sidebar (140% font scale) -> auto 2-row button stack with zero overlap!
            st.settings_mgr.settings.dock_edge = "Right".to_string();
            gfx.render_offscreen_png(
                240,
                380,
                1.0,
                &out_dir.join("v522_narrow_240_update_modal.png"),
                |c| render_sidebar(c, &mut st, 240.0, 380.0, None),
            )
            .unwrap();
            let n_skip = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SkipAvailableUpdate)
                .expect("narrow skip")
                .rect;
            let n_later = st
                .hit_zones
                .iter()
                .rev()
                .find(|z| z.action == UiAction::OverlayCancel && z.rect.w < 140.0 && z.rect.h < 40.0 && z.rect.y > 180.0)
                .expect("narrow later")
                .rect;
            let n_dl = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::OpenUpdateDownloadUrl)
                .expect("narrow dl")
                .rect;
            let n_inst = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::StartSelfUpdate)
                .expect("narrow inst")
                .rect;
            for r in [n_skip, n_later, n_dl, n_inst] {
                assert!(
                    r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= 240.0 && r.y + r.h <= 380.0,
                    "narrow button out of bounds: {r:?}"
                );
            }
            assert!(!rects_overlap(n_skip, n_later));
            assert!(!rects_overlap(n_later, n_dl));
            assert!(!rects_overlap(n_skip, n_dl));
            assert!(!rects_overlap(n_dl, n_inst));
            assert!(!rects_overlap(n_later, n_inst));
            assert!(!rects_overlap(n_skip, n_inst));

            // 4. Minimal Top-Docked 3-column cached grid + lazy exact row measurement
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.font_size_percent = 100;
            gfx.set_font_size_percent(100);
            st.settings_mgr.settings.dock_edge = "Top".to_string();
            st.settings_mgr.settings.minimal_ui_mode = true;
            gfx.render_offscreen_png(
                1080,
                260,
                1.0,
                &out_dir.join("v522_minimal_topdock_grid.png"),
                |c| render_minimal(c, &mut st, 1080.0, 260.0, None),
            )
            .unwrap();
            let expected_rows = (st.cards.len() + 2) / 3;
            assert_eq!(st.minimal_grid_cols, 3);
            assert_eq!(st.minimal_grid_row_heights.len(), expected_rows);
            assert_eq!(st.minimal_grid_row_offsets.len(), expected_rows);
            assert!(
                st.minimal_row_measured.first().copied().unwrap_or(false),
                "visible top-dock minimal grid rows must trigger exact DirectWrite refinement"
            );

            if let Ok(preview_dir) = std::env::var("COPYBOX_SAVE_V522_AUDIT_PREVIEW") {
                let dst = std::path::PathBuf::from(preview_dir);
                let _ = std::fs::create_dir_all(&dst);
                for f in [
                    "v522_topdock_220_update_modal.png",
                    "v522_narrow_240_update_modal.png",
                    "v522_minimal_topdock_grid.png",
                ] {
                    let _ = std::fs::copy(out_dir.join(f), dst.join(f));
                }
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_centered_show_in_taskbar_settings_ui_search_and_header_minimize_btn() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use std::sync::Arc;
        use copybox_core::database::DatabaseService;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::ClipboardGuard;
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::{GfxContext, RectF};
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, SidebarView, UiAction};

        let rects_overlap = |a: RectF, b: RectF| -> bool {
            a.x + 0.5 < b.x + b.w
                && a.x + a.w > b.x + 0.5
                && a.y + 0.5 < b.y + b.h
                && a.y + a.h > b.y + 0.5
        };

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_centered_tb_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();
            let out_dir = tmp_dir.join("renders");
            std::fs::create_dir_all(&out_dir).unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.window_mode = "Centered".to_string();
            mgr.settings.centered_show_in_taskbar = true;
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().unwrap();

            // 1. Default Centered mode (centered_show_in_taskbar = true): Minimize button present in header
            gfx.render_offscreen_png(
                860,
                560,
                1.0,
                &out_dir.join("centered_tb_on.png"),
                |c| render_centered(c, &mut st, 860.0, 560.0, None),
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::MinimizeWindow),
                "Centered mode with taskbar enabled should show Minimize button"
            );

            // 2. Centered Settings drawer shows ToggleCenteredShowInTaskbar control clearly
            st.overlay = ActiveOverlay::CenteredSettings;
            gfx.render_offscreen_png(
                860,
                560,
                1.25,
                &out_dir.join("centered_tb_settings.png"),
                |c| render_centered(c, &mut st, 860.0, 560.0, None),
            )
            .unwrap();
            let tb_toggle = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::ToggleCenteredShowInTaskbar)
                .expect("ToggleCenteredShowInTaskbar must be visible in Centered Settings")
                .rect;
            assert!(tb_toggle.w >= 120.0 && tb_toggle.h >= 24.0);

            // 3. Turn OFF centered_show_in_taskbar: Minimize button disappears & remaining 6 header controls stay clean
            st.overlay = ActiveOverlay::None;
            st.settings_mgr.settings.centered_show_in_taskbar = false;
            gfx.render_offscreen_png(
                860,
                560,
                1.25,
                &out_dir.join("centered_tb_off_header.png"),
                |c| render_centered(c, &mut st, 860.0, 560.0, None),
            )
            .unwrap();
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::MinimizeWindow),
                "Centered mode with taskbar disabled must hide Minimize button"
            );
            let hdr_actions = [
                UiAction::ToggleMinimalUiMode,
                UiAction::ToggleLanOverlay,
                UiAction::QuickToggleTheme,
                UiAction::TogglePinWindow,
                UiAction::OpenSettings,
                UiAction::CloseWindow,
            ];
            let hdr_rects: Vec<RectF> = hdr_actions
                .iter()
                .map(|a| {
                    st.hit_zones
                        .iter()
                        .find(|z| &z.action == a)
                        .unwrap_or_else(|| panic!("missing header action {a:?}"))
                        .rect
                })
                .collect();
            for i in 0..hdr_rects.len() {
                assert!(hdr_rects[i].x >= 0.0 && hdr_rects[i].x + hdr_rects[i].w <= 860.0);
                for j in (i + 1)..hdr_rects.len() {
                    assert!(
                        !rects_overlap(hdr_rects[i], hdr_rects[j]),
                        "header buttons overlap: {:?} vs {:?}",
                        hdr_rects[i],
                        hdr_rects[j]
                    );
                }
            }

            // 4. In Sidebar mode: hidden by default, instantly discoverable via Settings Search ("任务栏")
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.clear();
            gfx.render_offscreen_png(
                360,
                540,
                1.0,
                &out_dir.join("sidebar_no_tb_toggle.png"),
                |c| render_sidebar(c, &mut st, 360.0, 540.0, None),
            )
            .unwrap();
            assert!(
                !st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleCenteredShowInTaskbar),
                "Sidebar settings without search should not clutter with Centered-only toggle"
            );
            st.settings_search_input.set_text("任务栏");
            gfx.render_offscreen_png(
                360,
                540,
                1.0,
                &out_dir.join("sidebar_search_tb_toggle.png"),
                |c| render_sidebar(c, &mut st, 360.0, 540.0, None),
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleCenteredShowInTaskbar),
                "Searching '任务栏' in Settings must reveal ToggleCenteredShowInTaskbar"
            );

            if let Ok(preview_dir) = std::env::var("COPYBOX_SAVE_CENTERED_TB_PREVIEW") {
                let dst = std::path::PathBuf::from(preview_dir);
                let _ = std::fs::create_dir_all(&dst);
                for f in ["centered_tb_settings.png", "centered_tb_off_header.png"] {
                    let _ = std::fs::copy(out_dir.join(f), dst.join(f));
                }
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_issue42_snippet_sensitive_mask_card_search_modal_and_toggle() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join(format!(
                "copybox_issue42_ui_{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(&tmp_dir).unwrap();

            let mut settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            settings_mgr.settings.link_clipboard_and_snippets_search = true;
            settings_mgr.settings.auto_mask_sensitive_data = false;
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());

            let mut sn = copybox_core::models::SnippetItem {
                title: "生产令牌".to_string(),
                content: "super-secret-value-9988".to_string(),
                folder: "运维".to_string(),
                is_sensitive: true,
                ..Default::default()
            };
            let sid = db.insert_snippet(&mut sn).unwrap();

            // Untitled sensitive snippet must never expose plaintext via display_title()
            let mut sn_untitled = copybox_core::models::SnippetItem {
                title: "".to_string(),
                content: "my-private-token-7766".to_string(),
                folder: "运维".to_string(),
                is_sensitive: true,
                ..Default::default()
            };
            let _sid2 = db.insert_snippet(&mut sn_untitled).unwrap();

            let mut st = AppState::new(settings_mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().expect("GfxContext::new");
            let out_dir = std::env::temp_dir().join("copybox_issue42_previews");
            let _ = std::fs::create_dir_all(&out_dir);

            // 1. Snippets view card hover exposes SnippetToggleMask eye button (Sidebar & Centered)
            st.sidebar_view = SidebarView::Snippets;
            st.refresh_snippets();
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            gfx.render_offscreen_png(
                360,
                600,
                1.0,
                &out_dir.join("snippets_sensitive_sidebar.png"),
                |c| render_sidebar(c, &mut st, 360.0, 600.0, Some((180.0, 180.0))),
            )
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| matches!(z.action, crate::state::UiAction::SnippetToggleMask(_))),
                "Hovered sensitive snippet card must expose SnippetToggleMask eye button"
            );

            // Verify revealed_snippet_masks is isolated from revealed_masks
            st.revealed_masks.insert(sid);
            assert!(!st.revealed_snippet_masks.contains(&sid));
            st.revealed_snippet_masks.insert(sid);
            assert!(st.revealed_snippet_masks.contains(&sid));
            st.revealed_snippet_masks.clear();

            // 2. Linked snippet search strip exposes eye button ABOVE row activate hit
            st.sidebar_view = SidebarView::Clipboard;
            st.search_input.set_text("生产令牌");
            st.refresh_cards();
            assert_eq!(st.linked_snippet_hits.len(), 1);
            gfx.render_offscreen_png(
                360,
                600,
                1.0,
                &out_dir.join("linked_snippets_sensitive.png"),
                |c| render_sidebar(c, &mut st, 360.0, 600.0, None),
            )
            .unwrap();
            let eye_zone = st
                .hit_zones
                .iter()
                .find(|z| z.action == crate::state::UiAction::SnippetToggleMask(sid))
                .expect("linked snippet strip must include SnippetToggleMask hit zone")
                .rect;
            let hit_on_eye = st
                .hit_test(eye_zone.x + eye_zone.w * 0.5, eye_zone.y + eye_zone.h * 0.5)
                .map(|(_, z)| z.action.clone());
            assert_eq!(
                hit_on_eye,
                Some(crate::state::UiAction::SnippetToggleMask(sid)),
                "Clicking eye icon on linked snippet strip MUST toggle mask rather than activate/paste"
            );

            // 3. EditSnippet modal exposes EditSnippetToggleSensitive on both wide & narrow (320 DIP)
            st.overlay = crate::state::ActiveOverlay::EditSnippet;
            st.edit_snippet_title.set_text("生产令牌");
            st.edit_snippet_is_sensitive = true;
            for (fname, w, h) in [
                ("edit_snippet_sensitive_320.png", 320u32, 560u32),
                ("edit_snippet_sensitive_wide.png", 860u32, 560u32),
            ] {
                st.settings_mgr.settings.window_mode =
                    if w <= 400 { "Sidebar" } else { "Centered" }.to_string();
                gfx.render_offscreen_png(w, h, 1.0, &out_dir.join(fname), |c| {
                    if w <= 400 {
                        render_sidebar(c, &mut st, w as f32, h as f32, None);
                    } else {
                        render_centered(c, &mut st, w as f32, h as f32, None);
                    }
                })
                .unwrap();
                assert!(
                    st.hit_zones
                        .iter()
                        .any(|z| z.action == crate::state::UiAction::EditSnippetToggleSensitive),
                    "EditSnippet modal ({w}x{h}) must expose EditSnippetToggleSensitive toggle"
                );
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_issue41_middle_autoscroll_anchor_renders_cleanly() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::{LayeredSurface, ThumbCache};
        use crate::state::{MiddleAutoScrollDir, MiddleAutoScrollVisual, MiddleScrollAxis};
        use crate::widgets::draw_middle_autoscroll_anchor;

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_issue41_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            for i in 1..=16 {
                let mut it = ClipboardItem {
                    item_type: "Text".to_string(),
                    content: format!("第 {i} 条历史剪贴板内容，用于验证中键自动滚动锚点渲染效果"),
                    summary: format!("第 {i} 条历史剪贴板内容"),
                    sha256: format!("i41_{i}"),
                    ..Default::default()
                };
                db.insert_item(&mut it).unwrap();
            }

            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.system_is_light_theme = true;

            let gfx = GfxContext::new().expect("D2D/DWrite/WIC init");
            let mut thumbs = ThumbCache::new();
            let mut surf = LayeredSurface::new(&gfx, 360, 620).unwrap();
            let save_previews = std::env::var("COPYBOX_SAVE_ISSUE41_PREVIEWS").ok().as_deref() == Some("1");
            let out_dir = std::env::temp_dir().join("copybox_issue41_previews");
            if save_previews {
                let _ = std::fs::create_dir_all(&out_dir);
            }

            // 1. Vertical hold-drag downward state
            st.middle_autoscroll_visual = Some(MiddleAutoScrollVisual {
                anchor_x_dip: 180.0,
                anchor_y_dip: 310.0,
                axis: MiddleScrollAxis::Vertical,
                dir: MiddleAutoScrollDir::Positive,
                locked: false,
            });
            surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                render_sidebar(c, &mut st, 360.0, 620.0, None);
                draw_middle_autoscroll_anchor(c, &st, 360.0, 620.0);
            })
            .unwrap();
            if save_previews {
                gfx.render_offscreen_png(
                    360,
                    620,
                    1.0,
                    &out_dir.join("autoscroll_vertical_down.png"),
                    |c| {
                        render_sidebar(c, &mut st, 360.0, 620.0, None);
                        draw_middle_autoscroll_anchor(c, &st, 360.0, 620.0);
                    },
                )
                .unwrap();
            }

            // 2. Horizontal pills locked state (dark theme)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.system_is_light_theme = false;
            st.middle_autoscroll_visual = Some(MiddleAutoScrollVisual {
                anchor_x_dip: 150.0,
                anchor_y_dip: 92.0,
                axis: MiddleScrollAxis::Horizontal,
                dir: MiddleAutoScrollDir::Positive,
                locked: true,
            });
            surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                render_sidebar(c, &mut st, 360.0, 620.0, None);
                draw_middle_autoscroll_anchor(c, &st, 360.0, 620.0);
            })
            .unwrap();
            if save_previews {
                gfx.render_offscreen_png(
                    360,
                    620,
                    1.0,
                    &out_dir.join("autoscroll_horizontal_locked_dark.png"),
                    |c| {
                        render_sidebar(c, &mut st, 360.0, 620.0, None);
                        draw_middle_autoscroll_anchor(c, &st, 360.0, 620.0);
                    },
                )
                .unwrap();
            }

            // 3. Edge clamping sanity (anchor near top-left corner must not panic or clip off-canvas)
            st.middle_autoscroll_visual = Some(MiddleAutoScrollVisual {
                anchor_x_dip: 4.0,
                anchor_y_dip: 4.0,
                axis: MiddleScrollAxis::Vertical,
                dir: MiddleAutoScrollDir::Negative,
                locked: true,
            });
            surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                render_sidebar(c, &mut st, 360.0, 620.0, None);
                draw_middle_autoscroll_anchor(c, &st, 360.0, 620.0);
            })
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_minimal_first_click_with_open_search_preserves_card_hit_zone() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use crate::gfx::{LayeredSurface, ThumbCache};
        use crate::minimal_view::render_minimal;
        use crate::state::{FocusedField, UiAction};

        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_first_click_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            for i in 1..=10 {
                let mut it = ClipboardItem {
                    item_type: "Text".to_string(),
                    content: format!("第 {i} 条测试卡片内容，验证极简模式展开搜索时首击不跳移"),
                    summary: format!("第 {i} 条测试卡片"),
                    sha256: format!("fc_{i}"),
                    ..Default::default()
                };
                db.insert_item(&mut it).unwrap();
            }

            let settings_mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let guard = Arc::new(ClipboardGuard::new());
            let mut st = AppState::new(settings_mgr, db.clone(), guard);
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.auto_focus_search_on_open = true;
            st.minimal_search_open = true;
            st.focused = FocusedField::Search;

            let gfx = GfxContext::new().expect("D2D/DWrite/WIC init");
            let mut thumbs = ThumbCache::new();
            let mut surf = LayeredSurface::new(&gfx, 340, 620).unwrap();

            // Frame 1: window opened with empty Minimal search bar expanded & focused
            surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                render_minimal(c, &mut st, 340.0, 620.0, None);
            })
            .unwrap();

            for target_ci in [0usize, 2usize] {
                st.focused = FocusedField::Search;
                st.minimal_search_open = true;
                surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_minimal(c, &mut st, 340.0, 620.0, None);
                })
                .unwrap();
                let r1 = st
                    .card_rects
                    .iter()
                    .find(|(i, _)| *i == target_ci)
                    .map(|(_, r)| *r)
                    .expect("target card must be visible in frame 1");
                let cx = r1.x + r1.w * 0.5;
                let cy = r1.y + r1.h * 0.5;
                assert_eq!(
                    st.hit_test(cx, cy).map(|(_, z)| z.action.clone()),
                    Some(UiAction::SelectCard(target_ci))
                );

                // Simulate WM_LBUTTONDOWN on card using exit_search_focus_keep_layout semantics
                st.selected_index = target_ci;
                st.focused = FocusedField::None;
                assert!(
                    st.minimal_search_open,
                    "minimal_search_open must stay true across mouse-down -> mouse-up"
                );

                // Frame 2: repaint between WM_LBUTTONDOWN and WM_LBUTTONUP
                surf.render_only(&gfx, &mut thumbs, 1.0, |c| {
                    render_minimal(c, &mut st, 340.0, 620.0, Some((cx, cy)));
                })
                .unwrap();
                let r2 = st
                    .card_rects
                    .iter()
                    .find(|(i, _)| *i == target_ci)
                    .map(|(_, r)| *r)
                    .expect("target card must remain visible in frame 2");
                assert!(
                    (r2.y - r1.y).abs() < 0.01,
                    "card {target_ci} Y shifted from {} to {} across mouse-down!",
                    r1.y,
                    r2.y
                );
                assert_eq!(
                    st.hit_test(cx, cy).map(|(_, z)| z.action.clone()),
                    Some(UiAction::SelectCard(target_ci)),
                    "WM_LBUTTONUP hit_test must still resolve to SelectCard({target_ci})"
                );
            }

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v523_snippet_visual_cache_and_version_sync() {
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(copybox_core::APP_VERSION, "5.2.5");
        assert_eq!(copybox_core::APP_DISPLAY_VERSION, "5.2.5");

        let tmp_dir = std::env::temp_dir()
            .join(format!("copybox_ui_v523_cache_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp_dir);
        let _ = std::fs::create_dir_all(&tmp_dir);
        let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
        let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
        mgr.settings.auto_mask_sensitive_data = true;
        let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));

        let secret = "api_key = sk-1234567890abcdefghijklmnop";
        let (s1, c1) = st.get_or_build_snippet_visual(101, secret, false, true);
        assert!(s1.is_some());
        assert_eq!(c1, secret.chars().count());
        assert_eq!(st.snippet_visual_cache.len(), 1);

        // Cache hit keeps size unchanged and returns same char count
        let (s2, c2) = st.get_or_build_snippet_visual(101, "ignored_cached", false, true);
        assert_eq!(s2.is_some(), s1.is_some());
        assert_eq!(c2, c1);
        assert_eq!(st.snippet_visual_cache.len(), 1);

        // Toggling auto_mask_sensitive_data selects a distinct cache key without stale results
        st.settings_mgr.settings.auto_mask_sensitive_data = false;
        let (s3, _) = st.get_or_build_snippet_visual(101, secret, false, true);
        assert!(s3.is_none());
        assert_eq!(st.snippet_visual_cache.len(), 2);

        // Refresh and light idle reclaim both clear the cache
        st.refresh_snippets();
        assert!(st.snippet_visual_cache.is_empty());

        let _ = st.get_or_build_snippet_visual(102, secret, true, true);
        assert_eq!(st.snippet_visual_cache.len(), 1);
        st.reclaim_light_idle_caches();
        assert!(st.snippet_visual_cache.is_empty());

        drop(st);
        drop(db);
        let _ = std::fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn test_webdav_settings_card_and_modal_render_hit_zones() {
        use crate::state::{ActiveOverlay, FocusedField, SidebarView, UiAction};
        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_webdav_test_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().expect("GfxContext::new");

            let rects_overlap = |a: crate::gfx::RectF, b: crate::gfx::RectF| -> bool {
                a.x < b.x + b.w - 0.5
                    && a.x + a.w > b.x + 0.5
                    && a.y < b.y + b.h - 0.5
                    && a.y + a.h > b.y + 0.5
            };

            // 1. Settings search "webdav" shows unconfigured WebDAV card with OpenWebDavModal
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("webdav");
            gfx.render_offscreen_png(360, 680, 1.0, &tmp_dir.join("wd_card_off.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 680.0, None);
            })
            .unwrap();
            assert!(st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::OpenWebDavModal));
            assert!(!st
                .hit_zones
                .iter()
                .any(|z| z.action == UiAction::WebDavSyncNow));

            // 2. Configured WebDAV card shows both Configure and Sync Now buttons without overlap
            st.settings_mgr.settings.webdav_enabled = true;
            st.settings_mgr.settings.webdav_url =
                "https://dav.jianguoyun.com/dav/CopyBox".to_string();
            st.settings_mgr.settings.webdav_last_sync_at = "2026-12-30 18:00".to_string();
            gfx.render_offscreen_png(360, 680, 1.0, &tmp_dir.join("wd_card_on.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 680.0, None);
            })
            .unwrap();
            let cfg_r = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::OpenWebDavModal)
                .expect("OpenWebDavModal hit zone")
                .rect;
            let sync_r = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::WebDavSyncNow)
                .expect("WebDavSyncNow hit zone")
                .rect;
            assert!(!rects_overlap(cfg_r, sync_r));

            // 3. Modal render in narrow (360x680), wide (860x580), and ultra-narrow (290x520) viewports
            st.overlay = crate::state::ActiveOverlay::WebDavSync;
            st.webdav_url_input.set_text("http://nas.local:5005/dav");
            st.webdav_user_input.set_text("alice");
            st.webdav_pass_input.set_text("TopSecretPwd");
            st.webdav_e2e_input.set_text("E2eSecretKey");
            st.webdav_tag_filter_input.set_text("办公");
            st.webdav_has_saved_pass = true;
            st.webdav_has_saved_e2e = false;
            st.webdav_status_msg = "Connected!".to_string();
            st.webdav_status_is_err = false;
            st.focused = FocusedField::WebDavPass;

            for (w, h, wide, tag) in [
                (360u32, 680u32, false, "narrow"),
                (860u32, 580u32, true, "wide"),
                (290u32, 520u32, false, "tiny"),
            ] {
                st.webdav_modal_scroll_y = 0.0;
                gfx.render_offscreen_png(w, h, 1.0, &tmp_dir.join(format!("wd_modal_{tag}.png")), |c| {
                    if wide {
                        render_centered(c, &mut st, w as f32, h as f32, None);
                    } else {
                        render_sidebar(c, &mut st, w as f32, h as f32, None);
                    }
                })
                .unwrap();

                let r_clear = st
                    .hit_zones
                    .iter()
                    .find(|z| z.action == UiAction::WebDavClearConfig)
                    .unwrap_or_else(|| panic!("{tag}: missing WebDavClearConfig"))
                    .rect;
                let r_save = st
                    .hit_zones
                    .iter()
                    .find(|z| z.action == UiAction::WebDavSaveConfig)
                    .unwrap_or_else(|| panic!("{tag}: missing WebDavSaveConfig"))
                    .rect;
                let r_sync = st
                    .hit_zones
                    .iter()
                    .find(|z| z.action == UiAction::WebDavSyncNow)
                    .unwrap_or_else(|| panic!("{tag}: missing WebDavSyncNow"))
                    .rect;
                assert!(!rects_overlap(r_clear, r_save), "{tag}: clear overlaps save");
                assert!(!rects_overlap(r_clear, r_sync), "{tag}: clear overlaps sync");
                assert!(!rects_overlap(r_save, r_sync), "{tag}: save overlaps sync");
                for r in [r_clear, r_save, r_sync] {
                    assert!(
                        r.x >= 0.0 && r.y >= 0.0 && r.x + r.w <= w as f32 && r.y + r.h <= h as f32,
                        "{tag}: footer button out of bounds: {r:?}"
                    );
                }

                let mut seen_fields = std::collections::HashSet::new();
                let mut seen_actions = std::collections::HashSet::new();
                for z in &st.hit_zones {
                    if let UiAction::FocusField(f) = z.action {
                        seen_fields.insert(f);
                    }
                    seen_actions.insert(std::mem::discriminant(&z.action));
                }
                if st.webdav_modal_max_scroll > 0.5 {
                    st.webdav_modal_scroll_y = st.webdav_modal_max_scroll;
                    gfx.render_offscreen_png(
                        w,
                        h,
                        1.0,
                        &tmp_dir.join(format!("wd_modal_{tag}_bot.png")),
                        |c| {
                            if wide {
                                render_centered(c, &mut st, w as f32, h as f32, None);
                            } else {
                                render_sidebar(c, &mut st, w as f32, h as f32, None);
                            }
                        },
                    )
                    .unwrap();
                    for z in &st.hit_zones {
                        if let UiAction::FocusField(f) = z.action {
                            seen_fields.insert(f);
                        }
                        seen_actions.insert(std::mem::discriminant(&z.action));
                    }
                }
                for req_f in [
                    FocusedField::WebDavUrl,
                    FocusedField::WebDavUser,
                    FocusedField::WebDavPass,
                    FocusedField::WebDavE2ePass,
                    FocusedField::WebDavTagFilter,
                ] {
                    assert!(seen_fields.contains(&req_f), "{tag}: missing field {req_f:?}");
                }
                for req_a in [
                    UiAction::ToggleWebDavSyncSnippets,
                    UiAction::ToggleWebDavSyncTags,
                    UiAction::ToggleWebDavSyncSettings,
                    UiAction::ToggleWebDavSyncPinned,
                    UiAction::ToggleWebDavSyncAllHistory,
                    UiAction::ToggleWebDavSyncImages,
                    UiAction::ToggleWebDavAutoSyncStartup,
                    UiAction::WebDavTestConnection,
                    UiAction::WebDavPush,
                    UiAction::WebDavPull,
                    UiAction::OverlayCancel,
                ] {
                    assert!(
                        seen_actions.contains(&std::mem::discriminant(&req_a)),
                        "{tag}: missing action {req_a:?}"
                    );
                }
            }

            // Issue #45 & #44: Move-to-top toggle in settings + promote_item_sort_order_to_top + new hotkeys
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.set_text("粘贴后");
            gfx.render_offscreen_png(360, 680, 1.0, &tmp_dir.join("move_top_set.png"), |c| {
                render_sidebar(c, &mut st, 360.0, 680.0, None);
            })
            .unwrap();
            assert!(
                st.hit_zones
                    .iter()
                    .any(|z| z.action == UiAction::ToggleMoveToTopAfterPaste),
                "missing ToggleMoveToTopAfterPaste in Settings"
            );
            let mut it1 = copybox_core::models::ClipboardItem {
                item_type: "Text".to_string(),
                content: "first_old".to_string(),
                sha256: "mt_1".to_string(),
                ..Default::default()
            };
            let mut it2 = copybox_core::models::ClipboardItem {
                item_type: "Text".to_string(),
                content: "second_new".to_string(),
                sha256: "mt_2".to_string(),
                ..Default::default()
            };
            let mut it_pin = copybox_core::models::ClipboardItem {
                item_type: "Text".to_string(),
                content: "pinned_stay_top".to_string(),
                is_pinned: true,
                sha256: "mt_pin".to_string(),
                ..Default::default()
            };
            db.insert_item(&mut it1).unwrap();
            db.insert_item(&mut it2).unwrap();
            db.insert_item(&mut it_pin).unwrap();
            assert!(db.promote_item_sort_order_to_top(it1.id).unwrap());
            assert!(
                !db.promote_item_sort_order_to_top(it1.id).unwrap(),
                "promoting an item already at top of its pin group must be a zero-write no-op"
            );
            let ordered = db.get_recent_items("", "all", 10).unwrap();
            assert_eq!(ordered[0].sha256, "mt_pin", "pinned card must remain #1");
            assert_eq!(ordered[1].sha256, "mt_1", "promoted card must move to top of unpinned list");
            assert_eq!(ordered[2].sha256, "mt_2");
            assert!(copybox_core::hotkeys::HotkeyAction::ALL_GLOBAL
                .contains(&copybox_core::hotkeys::HotkeyAction::TogglePasteFormatMode));
            assert!(copybox_core::hotkeys::HotkeyAction::ALL_GLOBAL
                .contains(&copybox_core::hotkeys::HotkeyAction::QuickFavoriteLatest));

            // Ensure reset_to_default_view clears typed secrets
            st.reset_to_default_view();
            assert!(st.webdav_pass_input.text.is_empty());
            assert!(st.webdav_e2e_input.text.is_empty());

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_self_update_modal_states_progress_error_and_fallback() {
        use crate::state::{ActiveOverlay, SelfUpdateUiState, SidebarView, UiAction};
        use copybox_core::updater::{UpdateLineKind, UpdateReleaseInfo, UpdateSummaryLine};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_selfupd_test_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().expect("GfxContext::new");

            let with_dl = UpdateReleaseInfo {
                tag_name: "v5.3.0".to_string(),
                version: "5.3.0".to_string(),
                title: "CopyBox v5.3.0".to_string(),
                published_date: "2026-12-30".to_string(),
                html_url: "https://github.com/1Than499/CopyBox/releases/tag/v5.3.0".to_string(),
                asset_hint: Some("CopyBox-v5.3.0-Windows-x64-Portable.zip (2.4 MB)".to_string()),
                download_url: Some("https://github.com/1Than499/CopyBox/releases/download/v5.3.0/CopyBox-v5.3.0-Windows-x64-Portable.zip".to_string()),
                asset_name: Some("CopyBox-v5.3.0-Windows-x64-Portable.zip".to_string()),
                asset_size: 2_500_000,
                asset_sha256: Some("a".repeat(64)),
                summary_lines: vec![UpdateSummaryLine {
                    kind: UpdateLineKind::Bullet,
                    text: "新增原地自动更新能力，保留 GitHub 手动下载".to_string(),
                }],
            };

            // 1. Idle with direct URL -> 4 buttons (StartSelfUpdate + OpenUpdateDownloadUrl + Skip + Later)
            st.available_update = Some(with_dl.clone());
            st.self_update_state = SelfUpdateUiState::Idle;
            st.overlay = ActiveOverlay::UpdateAvailable;
            gfx.render_offscreen_png(540, 480, 1.0, &tmp_dir.join("upd_idle4.png"), |c| {
                render_centered(c, &mut st, 540.0, 480.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::StartSelfUpdate));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateDownloadUrl));

            // 2. Downloading progress -> CancelSelfUpdate + OpenUpdateDownloadUrl
            st.self_update_state = SelfUpdateUiState::Downloading {
                downloaded: 1_250_000,
                total: 2_500_000,
            };
            gfx.render_offscreen_png(420, 460, 1.0, &tmp_dir.join("upd_dl.png"), |c| {
                render_centered(c, &mut st, 420.0, 460.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::CancelSelfUpdate));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateDownloadUrl));
            assert!(!st.hit_zones.iter().any(|z| z.action == UiAction::StartSelfUpdate));

            // 3. Banner in Downloading state renders cleanly
            st.overlay = ActiveOverlay::None;
            st.sidebar_view = SidebarView::Clipboard;
            gfx.render_offscreen_png(380, 520, 1.0, &tmp_dir.join("upd_banner_dl.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 520.0, None);
            })
            .unwrap();
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateOverlay));

            // 4. Error state keeps Retry (StartSelfUpdate) + GitHub Download (including tight 960x220 & 240x380@140%)
            let long_err = "当前目录无写入权限（如 Program Files），且多行错误信息在矮顶栏与极窄侧边栏中必须被安全裁剪，绝不能覆盖或挤出底部按钮区域！";
            st.overlay = ActiveOverlay::UpdateAvailable;
            st.self_update_state = SelfUpdateUiState::Error(long_err.to_string());
            let rects_overlap = |a: crate::gfx::RectF, b: crate::gfx::RectF| -> bool {
                a.x < b.x + b.w - 0.5
                    && a.x + a.w > b.x + 0.5
                    && a.y < b.y + b.h - 0.5
                    && a.y + a.h > b.y + 0.5
            };
            for (vw, vh, font_pct, wide, fname) in [
                (420u32, 460u32, 100i32, true, "upd_err.png"),
                (960u32, 220u32, 100i32, true, "upd_err_960x220.png"),
                (240u32, 380u32, 140i32, false, "upd_err_240x380.png"),
            ] {
                let mut gfx_v = GfxContext::new().expect("GfxContext::new");
                gfx_v.set_font_size_percent(font_pct);
                st.settings_mgr.settings.font_size_percent = font_pct;
                gfx_v
                    .render_offscreen_png(vw, vh, 1.0, &tmp_dir.join(fname), |c| {
                        if wide {
                            render_centered(c, &mut st, vw as f32, vh as f32, None);
                        } else {
                            render_sidebar(c, &mut st, vw as f32, vh as f32, None);
                        }
                    })
                    .unwrap();
                let r_skip = st.hit_zones.iter().find(|z| z.action == UiAction::SkipAvailableUpdate).unwrap().rect;
                let r_later = st.hit_zones.iter().rev().find(|z| z.action == UiAction::OverlayCancel && z.rect.w < 160.0 && z.rect.h < 40.0 && z.rect.y > 100.0).unwrap().rect;
                let r_gh = st.hit_zones.iter().find(|z| z.action == UiAction::OpenUpdateDownloadUrl).unwrap().rect;
                let r_inst = st.hit_zones.iter().find(|z| z.action == UiAction::StartSelfUpdate).unwrap().rect;
                let btns = [r_skip, r_later, r_gh, r_inst];
                for (i, a) in btns.iter().enumerate() {
                    assert!(
                        a.x >= 0.0 && a.y >= 0.0 && a.x + a.w <= vw as f32 && a.y + a.h <= vh as f32,
                        "{fname}: button {i} out of bounds: {a:?}"
                    );
                    for (j, b) in btns.iter().enumerate().skip(i + 1) {
                        assert!(!rects_overlap(*a, *b), "{fname}: button {i} overlaps {j}: {a:?} vs {b:?}");
                    }
                }
            }
            st.settings_mgr.settings.font_size_percent = 100;

            // 5. Fallback when download_url is None -> legacy 3 buttons (no StartSelfUpdate)
            let mut no_dl = with_dl;
            no_dl.download_url = None;
            st.available_update = Some(no_dl);
            st.self_update_state = SelfUpdateUiState::Idle;
            gfx.render_offscreen_png(420, 460, 1.0, &tmp_dir.join("upd_nodl.png"), |c| {
                render_centered(c, &mut st, 420.0, 460.0, None);
            })
            .unwrap();
            assert!(!st.hit_zones.iter().any(|z| z.action == UiAction::StartSelfUpdate));
            assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OpenUpdateDownloadUrl));

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_qr_code_menu_and_lan_share_modal_for_image_and_files() {
        use crate::context_menu::build_card_context_menu;
        use crate::popup_menu::PopupMenuEntry;
        use crate::state::{ActiveOverlay, UiAction};
        use copybox_core::i18n::tr;
        use copybox_core::models::ClipboardItem;
        use copybox_core::qrcode::encode_to_matrix;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_qr_lan_test_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mgr = SettingsManager::load_with_root(tmp_dir.clone());
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let gfx = GfxContext::new().expect("GfxContext::new");

            let qr_lbl = tr("zh-CN", "MenuShowQrCode");
            for itype in ["Text", "Image", "File"] {
                let it = ClipboardItem {
                    id: 1,
                    item_type: itype.to_string(),
                    content: "demo".to_string(),
                    ..Default::default()
                };
                let entries = build_card_context_menu("zh-CN", &it, &[], false, false, false);
                assert!(
                    entries.iter().any(|e| matches!(e, PopupMenuEntry::Item(pi) if pi.label == qr_lbl)),
                    "card context menu for {itype} must include MenuShowQrCode"
                );
            }

            // Render LAN image share QR modal and LAN file share QR modal
            st.overlay = ActiveOverlay::CardQrCode;
            st.qr_is_lan_share = true;
            let rects_overlap = |a: crate::gfx::RectF, b: crate::gfx::RectF| -> bool {
                a.x < b.x + b.w - 0.5
                    && a.x + a.w > b.x + 0.5
                    && a.y < b.y + b.h - 0.5
                    && a.y + a.h > b.y + 0.5
            };
            for (is_file, preview, fname) in [
                (false, "截图.png · 1.2 MB", "qr_lan_img.png"),
                (true, "共 3 个文件 · 42.5 MB", "qr_lan_files.png"),
            ] {
                st.qr_is_file_share = is_file;
                st.qr_preview_label = preview.to_string();
                st.qr_text = "http://192.168.1.20:28580/s/0123456789abcdef0123456789abcdef".to_string();
                st.qr_matrix = Some(encode_to_matrix(&st.qr_text));
                gfx.render_offscreen_png(360, 480, 1.0, &tmp_dir.join(fname), |c| {
                    render_sidebar(c, &mut st, 360.0, 480.0, None);
                })
                .unwrap();
                assert!(st.hit_zones.iter().any(|z| z.action == UiAction::QrCopyContent));
                assert!(st.hit_zones.iter().any(|z| z.action == UiAction::OverlayCancel));
            }

            // Viewport stress matrix: regular sidebar, short top-dock (960x220), narrow sidebar @140%
            st.qr_is_file_share = true;
            st.qr_preview_label = "共 3 个文件 · 42.5 MB".to_string();
            st.qr_text = "http://192.168.1.20:28580/s/0123456789abcdef0123456789abcdef".to_string();
            st.qr_matrix = Some(encode_to_matrix(&st.qr_text));
            for (vw, vh, font_pct, wide, fname) in [
                (360u32, 480u32, 100i32, false, "qr_360x480.png"),
                (960u32, 220u32, 100i32, true, "qr_960x220.png"),
                (240u32, 380u32, 140i32, false, "qr_240x380.png"),
            ] {
                let mut gfx_v = GfxContext::new().expect("GfxContext::new");
                gfx_v.set_font_size_percent(font_pct);
                st.settings_mgr.settings.font_size_percent = font_pct;
                gfx_v
                    .render_offscreen_png(vw, vh, 1.0, &tmp_dir.join(fname), |c| {
                        if wide {
                            render_centered(c, &mut st, vw as f32, vh as f32, None);
                        } else {
                            render_sidebar(c, &mut st, vw as f32, vh as f32, None);
                        }
                    })
                    .unwrap();
                let copy_r = st
                    .hit_zones
                    .iter()
                    .find(|z| z.action == UiAction::QrCopyContent)
                    .expect("QrCopyContent button")
                    .rect;
                let done_r = st
                    .hit_zones
                    .iter()
                    .rev()
                    .find(|z| {
                        z.action == UiAction::OverlayCancel
                            && z.rect.h >= 24.0
                            && z.rect.h <= 36.0
                            && z.rect.w >= 60.0
                            && z.rect.w < vw as f32 - 40.0
                            && z.rect.y >= 120.0
                    })
                    .expect("bottom OverlayCancel button")
                    .rect;
                let close_r = st
                    .hit_zones
                    .iter()
                    .find(|z| z.action == UiAction::OverlayCancel && z.rect.w <= 26.0 && z.rect.h <= 26.0)
                    .expect("top-right close icon button")
                    .rect;
                for (label, r) in [("copy", copy_r), ("done", done_r), ("close", close_r)] {
                    assert!(
                        r.x >= 0.0
                            && r.y >= 0.0
                            && r.x + r.w <= vw as f32 + 0.5
                            && r.y + r.h <= vh as f32 + 0.5,
                        "{fname}: {label} button out of bounds: {r:?}"
                    );
                }
                assert!(
                    !rects_overlap(copy_r, done_r),
                    "{fname}: copy overlaps done: {copy_r:?} vs {done_r:?}"
                );
                assert!(
                    !rects_overlap(close_r, copy_r) && !rects_overlap(close_r, done_r),
                    "{fname}: close overlaps footer button: {close_r:?} vs {copy_r:?} / {done_r:?}"
                );
                assert!(
                    copy_r.y >= 120.0 && done_r.y >= 120.0,
                    "{fname}: footer buttons too high: {copy_r:?} / {done_r:?}"
                );
            }
            st.settings_mgr.settings.font_size_percent = 100;

            st.reset_to_default_view();
            assert!(!st.qr_is_lan_share);
            assert!(!st.qr_is_file_share);
            assert!(st.qr_preview_label.is_empty());

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    fn test_v525_custom_font_and_tabbed_settings_help_tooltips() {
        use crate::state::{SidebarView, UiAction};
        use copybox_core::auto_rules::AutoRuleItem;

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir()
                .join(format!("copybox_ui_v525_settings_{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&tmp_dir);
            let _ = std::fs::create_dir_all(&tmp_dir);
            let out_dir = std::path::PathBuf::from(
                r"C:\Users\47389\.gemini\antigravity\brain\fdaf0f82-362f-4ae4-960d-adbc6b2562f5\scratch\settings_redesign",
            );
            let _ = std::fs::create_dir_all(&out_dir);

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.custom_auto_rules.push(AutoRuleItem {
                name: "工作链接清洗".to_string(),
                enabled: true,
                match_process: "chrome, msedge".to_string(),
                match_keyword: "utm_".to_string(),
                action_tag: "链接".to_string(),
                action_clean_url: true,
                ..Default::default()
            });
            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            let mut gfx = GfxContext::new().expect("GfxContext::new");

            // Test custom primary + fallback font chain and clean reset to system default
            gfx.set_font_families("Microsoft YaHei UI", "Segoe UI Symbol");
            assert_eq!(gfx.custom_font_family, "Microsoft YaHei UI");
            assert_eq!(gfx.fallback_font_family, "Segoe UI Symbol");
            gfx.set_font_families("", "");
            assert_eq!(gfx.custom_font_family, "");
            assert_eq!(gfx.fallback_font_family, "");

            let rects_overlap = |a: crate::gfx::RectF, b: crate::gfx::RectF| -> bool {
                a.x < b.x + b.w - 0.5
                    && a.x + a.w > b.x + 0.5
                    && a.y < b.y + b.h - 0.5
                    && a.y + a.h > b.y + 0.5
            };

            st.sidebar_view = SidebarView::Settings;
            st.settings_scroll_y = 0.0;

            // Verify all 6 independent tabs render without overlapping tab buttons
            for tab_idx in 0..6usize {
                st.settings_active_tab = tab_idx;
                st.settings_scroll_y = 0.0;
                let snap_path = tmp_dir.join(format!("tab_{tab_idx}.png"));
                gfx.render_offscreen_png(380, 720, 1.5, &snap_path, |c| {
                    render_sidebar(c, &mut st, 380.0, 720.0, None);
                })
                .unwrap();
                let mut tab_rects = Vec::new();
                for i in 0..6usize {
                    let r = st
                        .hit_zones
                        .iter()
                        .find(|z| z.action == UiAction::JumpSettingsSection(i))
                        .unwrap_or_else(|| panic!("tab {tab_idx}: missing JumpSettingsSection({i})"))
                        .rect;
                    tab_rects.push(r);
                }
                for i in 0..6 {
                    for j in (i + 1)..6 {
                        assert!(
                            !rects_overlap(tab_rects[i], tab_rects[j]),
                            "tab {tab_idx}: tab buttons {i} and {j} overlap: {:?} vs {:?}",
                            tab_rects[i],
                            tab_rects[j]
                        );
                    }
                }
            }

            // Capture 1: Tab 0 General (Dark)
            st.settings_active_tab = 0;
            st.settings_scroll_y = 0.0;
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            gfx.render_offscreen_png(380, 720, 1.5, &out_dir.join("tab0_general_dark.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 720.0, None);
            })
            .unwrap();

            // Capture 2: Tab 1 Appearance + hover `?` tooltip on FontFamilyTip (Dark)
            st.settings_active_tab = 1;
            st.settings_scroll_y = 0.0;
            st.settings_mgr.settings.custom_font_family = "Microsoft YaHei UI".to_string();
            st.custom_font_input.set_text("Microsoft YaHei UI");
            st.settings_mgr.settings.fallback_font_family = "Segoe UI Symbol".to_string();
            st.fallback_font_input.set_text("Segoe UI Symbol");
            gfx.set_font_families("Microsoft YaHei UI", "Segoe UI Symbol");
            gfx.render_offscreen_png(380, 720, 1.5, &tmp_dir.join("tab1_probe.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 720.0, None);
            })
            .unwrap();
            let tip_rect = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SettingsHelpTip("FontFamilyTip"))
                .expect("Missing FontFamilyTip `?` help badge on Tab 1")
                .rect;
            let resolved_tip =
                crate::widgets::tooltip_for_action(&st, &UiAction::SettingsHelpTip("FontFamilyTip"), tip_rect)
                    .expect("SettingsHelpTip must resolve localized tooltip");
            assert_ne!(resolved_tip, "FontFamilyTip", "Tooltip must be translated text, not raw i18n key");
            let hover_pt = Some((tip_rect.x + tip_rect.w * 0.5, tip_rect.y + tip_rect.h * 0.5));
            gfx.render_offscreen_png(
                380,
                720,
                1.5,
                &out_dir.join("tab1_appearance_font_tooltip_dark.png"),
                |c| {
                    render_sidebar(c, &mut st, 380.0, 720.0, hover_pt);
                },
            )
            .unwrap();

            // Capture 3: Tab 1 Appearance (Light)
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            gfx.render_offscreen_png(380, 720, 1.5, &out_dir.join("tab1_appearance_light.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 720.0, None);
            })
            .unwrap();

            // Capture 4: Tab 3 Rules (Dark)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_active_tab = 3;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(380, 720, 1.5, &out_dir.join("tab3_rules_dark.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 720.0, None);
            })
            .unwrap();

            // Capture 5: Tab 4 Storage (Dark)
            st.settings_active_tab = 4;
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(380, 720, 1.5, &out_dir.join("tab4_storage_dark.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 720.0, None);
            })
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }

    #[test]
    #[ignore]
    fn generate_v525_readme_screenshots() {
        use std::path::PathBuf;
        use std::sync::Arc;

        use copybox_core::database::DatabaseService;
        use copybox_core::models::{
            ClipboardItem, CustomCategoryDef, DoubleTapWakeMode, FileOutputMode, RichFormatPayload,
            SnippetItem, UiScaleMode, RICH_FORMAT_NAME_HTML,
        };
        use copybox_core::qrcode::encode_to_matrix;
        use copybox_core::settings::SettingsManager;
        use copybox_win::clipboard::{encode_bgra_to_png, ClipboardGuard};
        use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED};

        use crate::centered_view::render_centered;
        use crate::gfx::GfxContext;
        use crate::minimal_view::render_minimal;
        use crate::sidebar_view::render_sidebar;
        use crate::state::{ActiveOverlay, AppState, FocusedField, SidebarView, UiAction};

        let _mem_guard = TEST_MEM_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        {
            let tmp_dir = std::env::temp_dir().join("CopyBox_v525_Docs");
            let _ = std::fs::remove_dir_all(&tmp_dir);
            std::fs::create_dir_all(tmp_dir.join("images")).unwrap();

            for proc_name in [
                "msedge.exe",
                "explorer.exe",
                "notepad.exe",
                "powershell.exe",
                "cmd.exe",
                "mspaint.exe",
            ] {
                let _ = copybox_win::app_icon::ensure_app_icon_cached_sync(&tmp_dir, proc_name);
            }

            // Generate a sleek transparent-rounded PNG preview image (320x192)
            let (iw, ih) = (320u32, 192u32);
            let mut bgra = vec![0u8; (iw * ih * 4) as usize];
            let rad = 24.0f32;
            for y in 0..ih {
                for x in 0..iw {
                    let i = ((y * iw + x) * 4) as usize;
                    let fx = x as f32;
                    let fy = y as f32;
                    let dx = if fx < rad {
                        rad - fx
                    } else if fx > (iw as f32 - 1.0 - rad) {
                        fx - (iw as f32 - 1.0 - rad)
                    } else {
                        0.0
                    };
                    let dy = if fy < rad {
                        rad - fy
                    } else if fy > (ih as f32 - 1.0 - rad) {
                        fy - (ih as f32 - 1.0 - rad)
                    } else {
                        0.0
                    };
                    let dist = (dx * dx + dy * dy).sqrt();
                    if dist > rad {
                        continue;
                    }
                    let alpha = ((rad - dist).clamp(0.0, 1.0) * 255.0) as u8;
                    let u = fx / iw as f32;
                    let v = fy / ih as f32;
                    let in_hdr = y < 38;
                    let in_chip = (22..154).contains(&x) && (56..136).contains(&y);
                    let in_chip2 = (168..298).contains(&x) && (56..136).contains(&y);
                    let (r, g, b) = if in_hdr {
                        (18u8, 30u8, 52u8)
                    } else if in_chip {
                        (
                            (16.0 + u * 45.0) as u8,
                            (165.0 + v * 45.0) as u8,
                            (135.0 + u * 60.0) as u8,
                        )
                    } else if in_chip2 {
                        (
                            (38.0 + u * 40.0) as u8,
                            (128.0 + v * 50.0) as u8,
                            (230.0 - v * 35.0) as u8,
                        )
                    } else {
                        (
                            (14.0 + v * 16.0) as u8,
                            (22.0 + v * 18.0) as u8,
                            (38.0 + u * 24.0) as u8,
                        )
                    };
                    bgra[i] = b;
                    bgra[i + 1] = g;
                    bgra[i + 2] = r;
                    bgra[i + 3] = alpha;
                }
            }
            let demo_img = tmp_dir.join("images").join("v525_rounded_alpha_demo.png");
            let png_bytes = encode_bgra_to_png(iw, ih, &bgra).expect("encode rounded alpha png");
            std::fs::write(&demo_img, &png_bytes).unwrap();

            let sample_pdf = tmp_dir.join("CopyBox_v5.2.5_Release_Guide.pdf");
            std::fs::write(&sample_pdf, b"%PDF-1.7 CopyBox v5.2.5").unwrap();

            let db = Arc::new(DatabaseService::open(&tmp_dir).unwrap());
            let _ = db.clear_all();
            let _ = db.add_custom_tag("开发", "💻");
            let _ = db.add_custom_tag("办公", "📁");
            let _ = db.add_custom_tag("财务", "🧾");

            let burn_exp = (chrono::Local::now() + chrono::Duration::minutes(5))
                .to_rfc3339_opts(chrono::SecondsFormat::AutoSi, false);

            let cards: Vec<(ClipboardItem, Option<&str>)> = vec![
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "CopyBox v5.2.5 发布：自定义主/备用字体、全新统一 6 标签设置与 ? 智能提示、WebDAV 全面开放同步、0%~100% 透明与侧边栏收回时长自定义！".to_string(),
                        summary: "CopyBox v5.2.5 核心更新亮点".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        is_pinned: true,
                        custom_tag: "办公".to_string(),
                        char_count: 82,
                        sha256: "shot_v525_1".to_string(),
                        ..Default::default()
                    },
                    Some("<b>CopyBox v5.2.5</b>：自定义字体 + <i>6 标签设置</i> + WebDAV 全量同步！"),
                ),
                (
                    ClipboardItem {
                        item_type: "File".to_string(),
                        content: sample_pdf.to_string_lossy().into_owned(),
                        summary: "[文件] CopyBox_v5.2.5_Release_Guide.pdf".to_string(),
                        source_app: "Explorer".to_string(),
                        source_process: "explorer.exe".to_string(),
                        custom_tag: "办公".to_string(),
                        sha256: "shot_v525_2".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Image".to_string(),
                        content: "images\\v525_rounded_alpha_demo.png".to_string(),
                        full_image_path: demo_img.to_string_lossy().into_owned(),
                        summary: "[透明圆角 PNG] 320 × 192 px · 可扫码直传手机".to_string(),
                        source_app: "Paint".to_string(),
                        source_process: "mspaint.exe".to_string(),
                        sha256: "shot_v525_3".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Code".to_string(),
                        content: "let client = WinHttpClient::connect(&parsed)?;\n// 1x PROPFIND Depth: 1 + zero-recompress batch\n// 0%~100% alpha (canvas >= 1 anti click-through)".to_string(),
                        summary: "[代码] WebDAV 单连接复用与透明守卫".to_string(),
                        source_app: "PowerShell".to_string(),
                        source_process: "powershell.exe".to_string(),
                        custom_tag: "开发".to_string(),
                        char_count: 142,
                        sha256: "shot_v525_4".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Link".to_string(),
                        content: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.5".to_string(),
                        summary: "https://github.com/1Than499/CopyBox/releases/tag/v5.2.5".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        char_count: 55,
                        sha256: "shot_v525_5".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "OPENAI_API_KEY=sk-proj-9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d".to_string(),
                        summary: "OPENAI_API_KEY=sk-proj-9a8b...".to_string(),
                        source_app: "CMD".to_string(),
                        source_process: "cmd.exe".to_string(),
                        expires_at: burn_exp.clone(),
                        char_count: 55,
                        sha256: "shot_v525_6".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "报销发票清单：2026 Q4 差旅与云服务账单已核对归档，税号 91110105MA00ABC123。".to_string(),
                        summary: "报销发票清单：2026 Q4 账单明细".to_string(),
                        source_app: "Microsoft Edge".to_string(),
                        source_process: "msedge.exe".to_string(),
                        custom_tag: "财务".to_string(),
                        char_count: 43,
                        sha256: "shot_v525_7".to_string(),
                        ..Default::default()
                    },
                    Some("<p>报销<strong>发票</strong>清单：2026 Q4 账单已归档。</p>"),
                ),
                (
                    ClipboardItem {
                        item_type: "Text".to_string(),
                        content: "SQL 模板：SELECT id, summary FROM ClipboardItems ORDER BY SortOrder DESC LIMIT 50;".to_string(),
                        summary: "SQL 查询模板".to_string(),
                        source_app: "Notepad".to_string(),
                        source_process: "notepad.exe".to_string(),
                        char_count: 82,
                        sha256: "shot_v525_8".to_string(),
                        ..Default::default()
                    },
                    None,
                ),
            ];

            for (mut it, rich_html) in cards.into_iter().rev() {
                let id = db.insert_item(&mut it).unwrap();
                if !it.expires_at.is_empty() {
                    let _ = db.set_item_expires_at(id, &it.expires_at);
                }
                if let Some(html) = rich_html {
                    let _ = db.save_item_rich_formats(
                        id,
                        &[RichFormatPayload {
                            format_name: RICH_FORMAT_NAME_HTML.to_string(),
                            raw_bytes: html.as_bytes().to_vec(),
                        }],
                    );
                }
            }

            let snippets = [
                SnippetItem {
                    title: "生产数据库只读口令".to_string(),
                    content: "DB_PASS=DemoMask_2026!@#OnlyForPreview".to_string(),
                    folder: "开发".to_string(),
                    shortcut_alias: "dbro".to_string(),
                    is_pinned: true,
                    is_sensitive: true,
                    use_count: 19,
                    ..Default::default()
                },
                SnippetItem {
                    title: "公司发票抬头与税号".to_string(),
                    content: "公司名称：北京示例科技有限公司\n税号：91110105MA00ABC123".to_string(),
                    folder: "财务".to_string(),
                    shortcut_alias: "fp".to_string(),
                    is_pinned: true,
                    use_count: 42,
                    ..Default::default()
                },
                SnippetItem {
                    title: "日报模板（自动填日期+光标落位）".to_string(),
                    content: "【{{date}} 工作日报】\n1. 今日完成：{{cursor}}\n2. 明日计划：".to_string(),
                    folder: "办公".to_string(),
                    shortcut_alias: "daily".to_string(),
                    use_count: 35,
                    ..Default::default()
                },
            ];
            for mut sn in snippets {
                let _ = db.insert_snippet(&mut sn);
            }

            let assets_dir = PathBuf::from(r"D:\bank\assets");
            let _ = std::fs::create_dir_all(&assets_dir);
            let mut gfx = GfxContext::new().unwrap();

            let mut mgr = SettingsManager::load_with_root(tmp_dir.clone());
            mgr.settings.theme_mode = "Dark".to_string();
            mgr.settings.window_mode = "Centered".to_string();
            mgr.settings.window_opacity = 1.0;
            mgr.settings.language = "zh-CN".to_string();
            mgr.settings.auto_mask_sensitive_data = true;
            mgr.settings.enable_text_expander = true;
            mgr.settings.card_source_display_mode = "Icon".to_string();
            mgr.settings.minimal_show_source_icon = true;
            mgr.settings.link_clipboard_and_snippets_search = true;
            mgr.settings.sidebar_edge_delay_ms = 100;
            mgr.settings.sidebar_hide_delay_ms = 150;
            mgr.settings.move_to_top_after_paste = true;
            mgr.settings.double_tap_wake_mode = DoubleTapWakeMode::DoubleV.as_str().to_string();
            mgr.settings.set_scale_mode(UiScaleMode::UiAndText);
            mgr.settings.webdav_enabled = true;
            mgr.settings.webdav_url = "https://dav.jianguoyun.com/dav/CopyBox/".to_string();
            mgr.settings.webdav_username = "demo@copybox.local".to_string();
            mgr.settings.webdav_sync_snippets = true;
            mgr.settings.webdav_sync_tags = true;
            mgr.settings.webdav_sync_settings = true;
            mgr.settings.webdav_sync_pinned_items = true;
            mgr.settings.webdav_sync_all_history = true;
            mgr.settings.webdav_sync_images = true;
            mgr.settings.webdav_auto_sync_on_startup = true;
            mgr.settings.webdav_last_sync_at = "2026-12-31 19:20".to_string();
            mgr.settings.search_toolbar_buttons = vec![
                "density".to_string(),
                "multi_select".to_string(),
                "external_batch".to_string(),
                "scratchpad".to_string(),
                "rich_mode".to_string(),
                "source_display".to_string(),
            ];
            let inv_key = mgr
                .settings
                .upsert_custom_category(CustomCategoryDef {
                    id: "c_inv525".to_string(),
                    name: "发票".to_string(),
                    base_type: "text".to_string(),
                    match_keywords: "发票,税号".to_string(),
                    ..Default::default()
                })
                .unwrap();
            mgr.settings.visible_categories = vec![
                inv_key,
                "text".to_string(),
                "link".to_string(),
                "image".to_string(),
                "file".to_string(),
                "code".to_string(),
            ];
            mgr.settings.minimal_rail_categories =
                copybox_core::models::default_minimal_rail_categories();

            let mut st = AppState::new(mgr, db.clone(), Arc::new(ClipboardGuard::new()));
            st.reload_all();
            st.memory_text = "0.05 MB".to_string();
            if let Some(f1) = st.cards.iter().find(|c| c.is_file()) {
                st.file_card_modes.insert(f1.id, FileOutputMode::File);
            }

            // 1. Centered Wide Dark (v525_wide_dark.png)
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v525_wide_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 2. Minimal Stream Mode Dark (v525_minimal_dark.png)
            st.settings_mgr.settings.minimal_ui_mode = true;
            st.settings_mgr.settings.window_mode = "Cursor".to_string();
            st.minimal_search_open = false;
            st.invalidate_minimal_layout();
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v525_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();
            st.list_scroll_y = (st.list_max_scroll).min(170.0).max(120.0);
            gfx.render_offscreen_png(
                380,
                620,
                1.5,
                &assets_dir.join("v525_minimal_dark.png"),
                |c| render_minimal(c, &mut st, 380.0, 620.0, None),
            )
            .unwrap();

            // 3. Unified 6-tab Settings Tab 1 Appearance: custom/fallback fonts + 0%~100% opacity + smart-flipping `?` tooltip
            st.settings_mgr.settings.minimal_ui_mode = false;
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.sidebar_view = SidebarView::Settings;
            st.settings_search_input.clear();
            st.settings_active_tab = 1;
            st.settings_scroll_y = 0.0;
            st.settings_mgr.settings.custom_font_family = "Microsoft YaHei UI".to_string();
            st.custom_font_input.set_text("Microsoft YaHei UI");
            st.settings_mgr.settings.fallback_font_family = "Segoe UI Symbol".to_string();
            st.fallback_font_input.set_text("Segoe UI Symbol");
            gfx.set_font_families("Microsoft YaHei UI", "Segoe UI Symbol");
            gfx.render_offscreen_png(380, 720, 1.5, &tmp_dir.join("v525_tab1_probe.png"), |c| {
                render_sidebar(c, &mut st, 380.0, 720.0, None);
            })
            .unwrap();
            let tip_rect = st
                .hit_zones
                .iter()
                .find(|z| z.action == UiAction::SettingsHelpTip("FontFamilyTip"))
                .expect("Missing FontFamilyTip `?` help badge")
                .rect;
            let hover_pt = Some((tip_rect.x + tip_rect.w * 0.5, tip_rect.y + tip_rect.h * 0.5));
            gfx.render_offscreen_png(
                380,
                720,
                1.5,
                &assets_dir.join("v525_settings_tabs_font_dark.png"),
                |c| render_sidebar(c, &mut st, 380.0, 720.0, hover_pt),
            )
            .unwrap();

            // Reset fonts back to system default for remaining renders
            st.settings_mgr.settings.custom_font_family.clear();
            st.custom_font_input.clear();
            st.settings_mgr.settings.fallback_font_family.clear();
            st.fallback_font_input.clear();
            gfx.set_font_families("", "");

            // 4. WebDAV Full Sync Modal Dark (v525_webdav_sync_dark.png)
            st.sidebar_view = SidebarView::Clipboard;
            st.settings_mgr.settings.window_mode = "Centered".to_string();
            st.list_scroll_y = 0.0;
            st.overlay = ActiveOverlay::WebDavSync;
            st.focused = FocusedField::None;
            st.webdav_url_input
                .set_text("https://dav.jianguoyun.com/dav/CopyBox/");
            st.webdav_user_input.set_text("demo@copybox.local");
            st.webdav_pass_input.clear();
            st.webdav_e2e_input.clear();
            st.webdav_tag_filter_input.set_text("");
            st.webdav_has_saved_pass = true;
            st.webdav_has_saved_e2e = true;
            st.webdav_status_msg = "✓ 双向同步成功 · 历史/图片/富文本已对齐 · AES-256-GCM".to_string();
            st.webdav_status_is_err = false;
            st.webdav_modal_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v525_webdav_sync_dark.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 5. Centered Light Settings Drawer showing Tab 0 General (v5.2.5 badge + 6-tab bar + modes/hotkeys)
            st.refresh_storage_usage();
            st.settings_mgr.settings.storage_directory = r"D:\Portable\CopyBox".to_string();
            st.settings_mgr.settings.theme_mode = "Light".to_string();
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.overlay = ActiveOverlay::CenteredSettings;
            st.settings_active_tab = 0;
            st.settings_search_input.clear();
            st.settings_scroll_y = 0.0;
            gfx.render_offscreen_png(
                860,
                580,
                1.5,
                &assets_dir.join("v525_settings_general_light.png"),
                |c| render_centered(c, &mut st, 860.0, 580.0, None),
            )
            .unwrap();

            // 6. LAN Quick-Share QR Modal for Files Dark (v525_qr_lan_share_dark.png)
            st.settings_mgr.settings.theme_mode = "Dark".to_string();
            st.settings_mgr.settings.window_mode = "Sidebar".to_string();
            st.overlay = ActiveOverlay::CardQrCode;
            st.qr_is_lan_share = true;
            st.qr_is_file_share = true;
            st.qr_preview_label = "共 3 个文件 · 42.5 MB".to_string();
            st.qr_text = "http://192.168.1.20:28580/s/8f3c9d1a7e2b4065a1c8e9f034b72d51".to_string();
            st.qr_matrix = Some(encode_to_matrix(&st.qr_text));
            st.qr_truncated = false;
            gfx.render_offscreen_png(
                380,
                580,
                1.5,
                &assets_dir.join("v525_qr_lan_share_dark.png"),
                |c| render_sidebar(c, &mut st, 380.0, 580.0, None),
            )
            .unwrap();

            drop(st);
            drop(db);
            let _ = std::fs::remove_dir_all(&tmp_dir);
        }
        unsafe {
            CoUninitialize();
        }
    }
}
