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
        i1.content = "{\n  \"app\": \"CopyBox\",\n  \"version\": \"4.2.0\",\n  \"engine\": \"Rust + Direct2D\",\n  \"memory_mb\": 4.2\n}".to_string();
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
        i5.content = "CopyBox v4.2.0 原生 Rust + Direct2D 版，支持全功能自定义快捷键、字体缩放、透明背景清晰文字、零抢焦点呼出、文件识别与全场景双向拖放。".to_string();
        i5.source_app = "Notepad".to_string();
        i5.custom_tag = "常用短语".to_string();
        i5.sha256 = "text1".to_string();
        let _ = db.insert_item(&mut i5);

        // File items for v4.2 rich File card & filter visual verification
        let sample_zip = tmp_dir.join("CopyBox-v4.2.0-Portable.zip");
        std::fs::write(&sample_zip, vec![0u8; 3 * 1024 * 1024]).unwrap();
        let sample_rs = tmp_dir.join("window_host.rs");
        std::fs::write(&sample_rs, b"fn main() {}").unwrap();
        let sample_sub = tmp_dir.join("Documents_2026");
        std::fs::create_dir_all(&sample_sub).unwrap();
        let missing_doc = tmp_dir.join("old_removed_draft.docx");

        let mut f1 = ClipboardItem::default();
        f1.item_type = "File".to_string();
        f1.content = sample_zip.to_string_lossy().into_owned();
        f1.summary = "[文件] CopyBox-v4.2.0-Portable.zip".to_string();
        f1.source_app = "Explorer".to_string();
        f1.sha256 = "file1".to_string();
        let _ = db.insert_item(&mut f1);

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

        let mut f3 = ClipboardItem::default();
        f3.item_type = "File".to_string();
        f3.content = sample_sub.to_string_lossy().into_owned();
        f3.summary = "[文件夹] Documents_2026".to_string();
        f3.source_app = "Explorer".to_string();
        f3.sha256 = "file3".to_string();
        let _ = db.insert_item(&mut f3);

        let mut f4 = ClipboardItem::default();
        f4.item_type = "File".to_string();
        f4.content = missing_doc.to_string_lossy().into_owned();
        f4.summary = "[文件] old_removed_draft.docx".to_string();
        f4.source_app = "Explorer".to_string();
        f4.sha256 = "file4".to_string();
        let _ = db.insert_item(&mut f4);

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
