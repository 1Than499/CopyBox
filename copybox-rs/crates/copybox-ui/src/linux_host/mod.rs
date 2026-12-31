use std::path::PathBuf;
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::Instant;

use copybox_core::database::DatabaseService;
use copybox_core::models::ClipboardItem;
use copybox_core::settings::SettingsManager;
use copybox_linux::single_instance::IpcCommand;
use copybox_linux::sys_ctrl::{detect_platform_capabilities, get_private_working_set_bytes};
use copybox_platform::clipboard::ClipboardGuard;

use crate::centered_view::render_centered;
use crate::controller::try_dispatch_pure_action;
use crate::gfx::GfxContext;
use crate::minimal_view::render_minimal;
use crate::sidebar_view::render_sidebar;
use crate::state::{AppState, SidebarView, UiAction};

pub mod driver;
pub mod overlays;
pub mod subwindows;
mod wayland_host;
mod x11_host;
mod x11_subwindows;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinuxBackendChoice {
    X11,
    Wayland,
}

fn select_backend() -> Result<LinuxBackendChoice, String> {
    if let Ok(forced) = std::env::var("COPYBOX_BACKEND") {
        let low = forced.trim().to_ascii_lowercase();
        if low == "wayland" {
            return Ok(LinuxBackendChoice::Wayland);
        }
        if low == "x11" {
            return Ok(LinuxBackendChoice::X11);
        }
    }
    let has_display = std::env::var("DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);
    let has_wayland = std::env::var("WAYLAND_DISPLAY")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);

    if has_display {
        Ok(LinuxBackendChoice::X11)
    } else if has_wayland {
        Ok(LinuxBackendChoice::Wayland)
    } else {
        Err("Neither DISPLAY nor WAYLAND_DISPLAY is set. Start an X11 or Wayland session (or pass --self-test for headless verification).".to_string())
    }
}

fn run_linux_self_test(settings_mgr: SettingsManager, db: Arc<DatabaseService>) -> Result<(), String> {
    let t0 = Instant::now();
    let caps = detect_platform_capabilities();

    let mut st_mgr = settings_mgr;
    st_mgr.settings.window_opacity = 1.0;

    // Seed transient preview samples in a temp DB when the provided DB is empty so headless
    // screenshots clearly showcase cards, code, color swatch, link, and text layouts.
    let tmp_db_dir = std::env::temp_dir().join(format!("copybox_linux_selftest_db_{}", std::process::id()));
    struct TmpDirGuard(std::path::PathBuf, bool);
    impl Drop for TmpDirGuard {
        fn drop(&mut self) {
            if self.1 {
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }
    }
    let use_temp_db = db.get_stats().total_count == 0;
    let _tmp_guard = TmpDirGuard(tmp_db_dir.clone(), use_temp_db);
    let test_db = if use_temp_db {
        let _ = std::fs::remove_dir_all(&tmp_db_dir);
        std::fs::create_dir_all(&tmp_db_dir).map_err(|e| format!("create tmp db dir: {e}"))?;
        let d = Arc::new(DatabaseService::open(&tmp_db_dir).map_err(|e| format!("open tmp db: {e}"))?);
        let mut samples = vec![
            (
                "Code",
                "fn main() {\n    println!(\"CopyBox Linux\");\n}",
                "VSCode",
                "lnx_code1",
                true,
            ),
            ("Text", "#3B82F6", "Figma", "lnx_color1", false),
            (
                "Link",
                "https://github.com/1Than499/CopyBox",
                "Firefox",
                "lnx_url1",
                false,
            ),
            (
                "Text",
                "CopyBox Linux 原生纯 Rust 自绘版 (tiny-skia + cosmic-text)。",
                "gedit",
                "lnx_text1",
                false,
            ),
        ];
        for (ty, content, app, hash, pinned) in samples.drain(..) {
            let mut it = ClipboardItem::default();
            it.item_type = ty.to_string();
            it.content = content.to_string();
            it.source_app = app.to_string();
            it.sha256 = hash.to_string();
            it.is_pinned = pinned;
            let _ = d.insert_item(&mut it);
        }
        d
    } else {
        db
    };

    let mut st = AppState::new(st_mgr, test_db, Arc::new(ClipboardGuard::new()));
    st.memory_text = copybox_linux::sys_ctrl::get_formatted_memory_usage();
    let mut gfx = GfxContext::new().map_err(|e| format!("GfxContext::new: {e}"))?;
    // Verify custom primary & fallback font switching and O(1) reset
    gfx.set_font_families("DejaVu Sans", "Noto Sans CJK SC");
    if gfx.custom_font_family != "DejaVu Sans" || gfx.fallback_font_family != "Noto Sans CJK SC" {
        return Err("Linux custom/fallback font state did not update".to_string());
    }
    gfx.set_font_families("", "");
    if !gfx.custom_font_family.is_empty() || !gfx.fallback_font_family.is_empty() {
        return Err("Linux custom/fallback font reset failed".to_string());
    }

    // Pure controller smoke check
    let ctrl_out = try_dispatch_pure_action(&mut st, &UiAction::ToggleMultiSelectMode);
    let ctrl_ok = ctrl_out.handled && st.multi_select_mode;
    let _ = try_dispatch_pure_action(&mut st, &UiAction::ClearMultiSelect);

    let out_dir: PathBuf = std::env::temp_dir().join("copybox_linux_selftest");
    std::fs::create_dir_all(&out_dir).map_err(|e| format!("create selftest out dir: {e}"))?;

    // Render Sidebar Dark & Light
    st.settings_mgr.settings.window_mode = "Sidebar".to_string();
    st.settings_mgr.settings.minimal_ui_mode = false;
    st.sidebar_view = SidebarView::Clipboard;
    st.settings_mgr.settings.theme_mode = "Dark".to_string();
    let sb_dark = out_dir.join("sidebar_dark.png");
    gfx.render_offscreen_png(360, 680, 1.0, &sb_dark, |c| {
        render_sidebar(c, &mut st, 360.0, 680.0, Some((180.0, 150.0)));
    })?;

    st.settings_mgr.settings.theme_mode = "Light".to_string();
    let sb_light = out_dir.join("sidebar_light.png");
    gfx.render_offscreen_png(360, 680, 1.0, &sb_light, |c| {
        render_sidebar(c, &mut st, 360.0, 680.0, None);
    })?;

    // Render Centered Dark & Light + verify 4 rounded corners have alpha == 0
    st.settings_mgr.settings.window_mode = "Centered".to_string();
    st.settings_mgr.settings.theme_mode = "Dark".to_string();
    let ct_dark = out_dir.join("centered_dark.png");
    gfx.render_offscreen_png(860, 560, 1.0, &ct_dark, |c| {
        render_centered(c, &mut st, 860.0, 560.0, Some((220.0, 160.0)));
    })?;
    let alphas = gfx.sample_offscreen_corner_alphas(860, 560, |c| {
        render_centered(c, &mut st, 860.0, 560.0, None);
    })?;
    if alphas[0..4] != [0, 0, 0, 0] || alphas[4] < 200 {
        return Err(format!("Centered R-corner alpha check failed: {alphas:?}"));
    }

    st.settings_mgr.settings.theme_mode = "Light".to_string();
    let ct_light = out_dir.join("centered_light.png");
    gfx.render_offscreen_png(860, 560, 1.0, &ct_light, |c| {
        render_centered(c, &mut st, 860.0, 560.0, None);
    })?;

    // Render Minimal Dark
    st.settings_mgr.settings.theme_mode = "Dark".to_string();
    st.settings_mgr.settings.minimal_ui_mode = true;
    let min_dark = out_dir.join("minimal_dark.png");
    gfx.render_offscreen_png(340, 600, 1.0, &min_dark, |c| {
        render_minimal(c, &mut st, 340.0, 600.0, None);
    })?;

    // Render Settings Dark (6-tab redesign: Tab 0, Tab 1 w/ tooltip, Tab 1 Light, Tab 4, Tab 5)
    st.settings_mgr.settings.minimal_ui_mode = false;
    st.settings_mgr.settings.window_mode = "Sidebar".to_string();
    st.settings_mgr.settings.language = "zh-CN".to_string();
    st.sidebar_view = SidebarView::Settings;
    st.settings_search_input.clear();
    st.settings_active_tab = 0;
    st.settings_scroll_y = 0.0;
    let set_dark = out_dir.join("settings_dark.png");
    let set_tab0 = out_dir.join("settings_tab0_general_dark.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_dark, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;
    let _ = std::fs::copy(&set_dark, &set_tab0);

    // Tab 1 Appearance + hover `?` tooltip on FontFamilyTip (Dark)
    st.settings_active_tab = 1;
    st.settings_scroll_y = 0.0;
    st.settings_mgr.settings.theme_mode = "Dark".to_string();
    st.settings_mgr.settings.custom_font_family = "DejaVu Sans".to_string();
    st.custom_font_input.set_text("DejaVu Sans");
    st.settings_mgr.settings.fallback_font_family = "Noto Sans CJK SC".to_string();
    st.fallback_font_input.set_text("Noto Sans CJK SC");
    gfx.set_font_families("DejaVu Sans", "Noto Sans CJK SC");
    let set_tab1_probe = out_dir.join("settings_tab1_probe.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_tab1_probe, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;
    let _ = std::fs::remove_file(&set_tab1_probe);
    let tip_rect = st
        .hit_zones
        .iter()
        .find(|z| z.action == UiAction::SettingsHelpTip("FontFamilyTip"))
        .ok_or_else(|| "Missing FontFamilyTip `?` badge on Tab 1".to_string())?
        .rect;
    let resolved_tip =
        crate::widgets::tooltip_for_action(&st, &UiAction::SettingsHelpTip("FontFamilyTip"), tip_rect)
            .ok_or_else(|| "SettingsHelpTip resolved to None".to_string())?;
    if resolved_tip == "FontFamilyTip" {
        return Err("SettingsHelpTip returned raw key instead of localized tooltip".to_string());
    }
    let tip_hover = Some((tip_rect.x + tip_rect.w * 0.5, tip_rect.y + tip_rect.h * 0.5));
    let set_tab1_tip = out_dir.join("settings_tab1_appearance_tooltip_dark.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_tab1_tip, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, tip_hover);
    })?;

    // Tab 1 Appearance (Light)
    st.settings_mgr.settings.theme_mode = "Light".to_string();
    let set_tab1_light = out_dir.join("settings_tab1_appearance_light.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_tab1_light, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;

    // Reset font families to default for remaining captures
    st.settings_mgr.settings.theme_mode = "Dark".to_string();
    st.settings_mgr.settings.custom_font_family.clear();
    st.custom_font_input.clear();
    st.settings_mgr.settings.fallback_font_family.clear();
    st.fallback_font_input.clear();
    gfx.set_font_families("", "");

    // Tab 4 Storage & WebDAV card (Dark)
    st.settings_active_tab = 4;
    st.settings_scroll_y = 0.0;
    let set_tab4 = out_dir.join("settings_tab4_storage_webdav_dark.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_tab4, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;
    st.settings_scroll_y = st.settings_max_scroll;
    gfx.render_offscreen_png(380, 720, 1.0, &set_tab4, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;

    // Tab 5 About & Linux Optional Components card (Dark)
    st.settings_active_tab = 5;
    st.settings_scroll_y = 0.0;
    let set_tab5 = out_dir.join("settings_tab5_about_linux_tools_dark.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_tab5, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;

    // Render Settings scrolled to Linux Optional Components card (search filter makes it top-most)
    st.settings_search_input.set_text("linux");
    st.settings_scroll_y = 0.0;
    let set_linux_tools = out_dir.join("settings_linux_tools_dark.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_linux_tools, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;
    st.settings_scroll_y = 900.0;
    let set_linux_tools_bottom = out_dir.join("settings_linux_tools_bottom_dark.png");
    gfx.render_offscreen_png(380, 720, 1.0, &set_linux_tools_bottom, |c| {
        render_sidebar(c, &mut st, 380.0, 720.0, None);
    })?;
    st.settings_scroll_y = 0.0;
    st.settings_active_tab = 0;
    st.settings_search_input.clear();

    // Render themed Card Context Menu atop dark sidebar
    st.sidebar_view = SidebarView::Clipboard;
    st.refresh_cards();
    let sample_item = st.cards.first().cloned().unwrap_or_default();
    let mut ctx_menu = overlays::build_card_context_menu(
        &sample_item,
        (110.0, 140.0),
        false,
        true,
        false,
        st.lang(),
    );
    let menu_dark = out_dir.join("menu_context_dark.png");
    gfx.render_offscreen_png(360, 680, 1.0, &menu_dark, |c| {
        render_sidebar(c, &mut st, 360.0, 680.0, None);
        let th = crate::widgets::ThemeRuntime::from_state(&st);
        ctx_menu.render(c, &th, 360.0, 680.0, Some((180.0, 220.0)));
    })?;

    // Render independent Pin-to-Screen code card window (transparent rounded corners)
    let mut code_sample = ClipboardItem::default();
    code_sample.id = 99;
    code_sample.item_type = "Code".to_string();
    code_sample.source_app = "VSCode".to_string();
    code_sample.content =
        "fn main() {\n    println!(\"CopyBox Linux Pin\");\n    let ok = true;\n}".to_string();
    let pin_spec = subwindows::PinCardSpec::from_item(
        &code_sample,
        &st.settings_mgr.storage_dir(),
        &st.settings_mgr.settings,
        false,
    )
    .expect("code card must be pinnable");
    let (pw_f, ph_f) = pin_spec.initial_dip_size();
    let (pw, ph) = (pw_f.round() as u32, ph_f.round() as u32);
    let mut pin_state = subwindows::PinWindowState::new(pin_spec);
    pin_state.hovered = true;
    let mut pin_surf = crate::gfx::SkiaSurface::new(pw, ph)?;
    let mut pin_thumbs = crate::gfx::ThumbCache::new();
    subwindows::render_pin_window(&mut pin_surf, &gfx, &mut pin_thumbs, &mut pin_state, pw, ph, 1.0);
    let pin_dark = out_dir.join("pin_card_dark.png");
    pin_surf.save_png(&pin_dark)?;

    // Render independent bottom Queue HUD capsule
    let hud_spec = subwindows::QueueHudSpec {
        tone: subwindows::HudTone::Paste,
        title: "顺序粘贴 · 2 / 5".to_string(),
        subtitle: "CopyBox Linux 独立悬浮 HUD 胶囊".to_string(),
    };
    let mut hud_surf = crate::gfx::SkiaSurface::new(370, 60)?;
    let mut hud_thumbs = crate::gfx::ThumbCache::new();
    subwindows::render_queue_hud(
        &mut hud_surf,
        &gfx,
        &mut hud_thumbs,
        &hud_spec,
        copybox_core::theme::get_spec("Dark"),
        370,
        60,
        1.0,
    );
    let hud_dark = out_dir.join("queue_hud_dark.png");
    hud_surf.save_png(&hud_dark)?;

    // Render Quick Actions Panel (Dark) with sample MPRIS media & audio/brightness values
    st.settings_mgr.settings.enable_legacy_system_actions = true;
    st.settings_mgr.settings.show_actions_module = true;
    st.sidebar_view = SidebarView::Actions;
    st.volume = 68;
    st.brightness = 75;
    st.media = copybox_platform::media::MediaInfo {
        has_media: true,
        title: "Midnight Code".to_string(),
        artist: "CopyBox Radio".to_string(),
        is_playing: true,
        source_app_id: "spotify".to_string(),
    };
    let actions_dark = out_dir.join("actions_dark.png");
    gfx.render_offscreen_png(360, 680, 1.0, &actions_dark, |c| {
        render_sidebar(c, &mut st, 360.0, 680.0, None);
    })?;

    for p in [
        &sb_dark,
        &sb_light,
        &ct_dark,
        &ct_light,
        &min_dark,
        &set_dark,
        &set_tab0,
        &set_tab1_tip,
        &set_tab1_light,
        &set_tab4,
        &set_tab5,
        &set_linux_tools,
        &set_linux_tools_bottom,
        &menu_dark,
        &pin_dark,
        &hud_dark,
        &actions_dark,
    ] {
        let len = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if len <= 2000 {
            return Err(format!("Rendered PNG {} is unexpectedly small ({len} bytes)", p.display()));
        }
    }

    if use_temp_db {
        drop(st);
        let _ = std::fs::remove_dir_all(&tmp_db_dir);
    }

    let rss_mb = get_private_working_set_bytes() as f64 / (1024.0 * 1024.0);
    let elapsed_ms = t0.elapsed().as_millis();
    let report = format!(
        "SELF_TEST_OK|platform=linux|display={:?}|elapsed_ms={elapsed_ms}|rss_mb={rss_mb:.2}|ctrl_ok={ctrl_ok}|corners_alpha={:?}|center_alpha={}|out_dir={}",
        caps.display_server,
        &alphas[0..4],
        alphas[4],
        out_dir.display()
    );
    let _ = std::fs::write(std::env::temp_dir().join("copybox_v4_selftest.txt"), &report);
    println!("{report}");
    Ok(())
}

pub fn run_app(
    settings_mgr: SettingsManager,
    db: Arc<DatabaseService>,
    self_test: bool,
    start_silent: bool,
    ipc_rx: Option<Receiver<IpcCommand>>,
) -> Result<(), String> {
    run_app_with_updated_from(settings_mgr, db, self_test, start_silent, ipc_rx, None)
}

pub fn run_app_with_updated_from(
    settings_mgr: SettingsManager,
    db: Arc<DatabaseService>,
    self_test: bool,
    start_silent: bool,
    ipc_rx: Option<Receiver<IpcCommand>>,
    updated_from: Option<String>,
) -> Result<(), String> {
    if self_test {
        return run_linux_self_test(settings_mgr, db);
    }

    match select_backend()? {
        LinuxBackendChoice::X11 => x11_host::run_x11_host_with_updated_from(
            settings_mgr,
            db,
            start_silent,
            ipc_rx,
            updated_from,
        ),
        LinuxBackendChoice::Wayland => wayland_host::run_wayland_host_with_updated_from(
            settings_mgr,
            db,
            start_silent,
            ipc_rx,
            updated_from,
        ),
    }
}
