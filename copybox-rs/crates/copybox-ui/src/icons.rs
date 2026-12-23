use copybox_core::theme::Rgba;

use crate::gfx::{Canvas, RectF};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IconKind {
    Clipboard,
    Grid,
    Search,
    Phone,
    Pin,
    Settings,
    Close,
    Minimize,
    Back,
    Plus,
    Copy,
    Trash,
    Tag,
    Ocr,
    PinScreen,
    Link,
    Eye,
    More,
    Sun,
    Moon,
    Note,
    Wifi,
    Bluetooth,
    Scissors,
    Mic,
    Volume,
    Play,
    Pause,
    Prev,
    Next,
    CheckSquare,
    LayersPlus,
    FileDoc,
    Folder,
    FolderOpen,
    LayoutSwitch,
    Edit,
    DensityComfortable,
    DensityCompact,
    CompactList,
    Star,
    Broom,
    QrCode,
    Lock,
    Check,
    ChevronRight,
    ArrowUp,
    ArrowDown,
    Power,
    Shield,
    Globe,
    BellOff,
    Sparkles,
    AppWindow,
    Code,
    Image,
    MoreVertical,
    MinimalMode,
    ExpandView,
}

/// Crisp 16x16 monochrome linear icons matching DesignSystem.xaml (zero font glyph fallback issues)
pub fn draw_icon(c: &Canvas<'_>, icon: IconKind, r: RectF, color: Rgba) {
    let s = r.w.min(r.h) / 16.0;
    let ox = r.x + (r.w - 16.0 * s) * 0.5;
    let oy = r.y + (r.h - 16.0 * s) * 0.5;
    let st = (1.35 * s).max(1.1);

    let p = |x: f32, y: f32| (ox + x * s, oy + y * s);
    let line = |x1: f32, y1: f32, x2: f32, y2: f32| {
        let (ax, ay) = p(x1, y1);
        let (bx, by) = p(x2, y2);
        c.draw_line(ax, ay, bx, by, st, color);
    };
    let rect_s = |x: f32, y: f32, w: f32, h: f32, rad: f32| {
        c.stroke_rounded(RectF::new(ox + x * s, oy + y * s, w * s, h * s), rad * s, st, color);
    };

    match icon {
        IconKind::Clipboard => {
            rect_s(5.2, 2.2, 5.6, 2.2, 0.8);
            rect_s(3.4, 3.6, 9.2, 10.2, 1.4);
        }
        IconKind::Grid => {
            rect_s(2.4, 2.4, 4.5, 4.5, 1.0);
            rect_s(9.1, 2.4, 4.5, 4.5, 1.0);
            rect_s(2.4, 9.1, 4.5, 4.5, 1.0);
            rect_s(9.1, 9.1, 4.5, 4.5, 1.0);
        }
        IconKind::Search => {
            let (cx, cy) = p(7.0, 7.0);
            c.stroke_circle(cx, cy, 4.3 * s, st, color);
            line(10.3, 10.3, 13.7, 13.7);
        }
        IconKind::Phone => {
            rect_s(4.6, 1.8, 6.8, 12.4, 1.3);
            line(7.0, 12.2, 9.0, 12.2);
        }
        IconKind::Pin => {
            line(5.5, 2.5, 10.5, 2.5);
            line(6.2, 2.5, 5.4, 8.2);
            line(9.8, 2.5, 10.6, 8.2);
            line(4.2, 8.4, 11.8, 8.4);
            line(8.0, 8.4, 8.0, 14.0);
        }
        IconKind::Settings => {
            // Unmistakable Settings sliders/preferences icon (3 horizontal rails + offset circular knobs)
            // Completely distinct from Sun/Theme toggle!
            line(2.2, 4.2, 4.4, 4.2);
            line(8.2, 4.2, 13.8, 4.2);
            let (c1x, c1y) = p(6.3, 4.2);
            c.stroke_circle(c1x, c1y, 1.7 * s, st, color);

            line(2.2, 8.0, 8.4, 8.0);
            line(12.2, 8.0, 13.8, 8.0);
            let (c2x, c2y) = p(10.3, 8.0);
            c.stroke_circle(c2x, c2y, 1.7 * s, st, color);

            line(2.2, 11.8, 4.4, 11.8);
            line(8.2, 11.8, 13.8, 11.8);
            let (c3x, c3y) = p(6.3, 11.8);
            c.stroke_circle(c3x, c3y, 1.7 * s, st, color);
        }
        IconKind::Close => {
            line(4.0, 4.0, 12.0, 12.0);
            line(12.0, 4.0, 4.0, 12.0);
        }
        IconKind::Minimize => {
            line(3.4, 8.0, 12.6, 8.0);
        }
        IconKind::Back => {
            line(10.2, 3.4, 5.4, 8.0);
            line(5.4, 8.0, 10.2, 12.6);
        }
        IconKind::Plus => {
            line(8.0, 3.2, 8.0, 12.8);
            line(3.2, 8.0, 12.8, 8.0);
        }
        IconKind::Copy => {
            rect_s(5.2, 5.2, 7.8, 7.8, 1.2);
            line(3.0, 10.8, 3.0, 3.0);
            line(3.0, 3.0, 10.8, 3.0);
        }
        IconKind::Trash => {
            line(3.0, 4.5, 13.0, 4.5);
            rect_s(6.0, 2.4, 4.0, 2.0, 0.5);
            rect_s(4.6, 4.6, 6.8, 8.8, 1.0);
        }
        IconKind::Tag => {
            line(2.8, 7.8, 2.8, 3.0);
            line(2.8, 3.0, 7.6, 3.0);
            line(7.6, 3.0, 13.4, 8.8);
            line(13.4, 8.8, 8.6, 13.6);
            line(8.6, 13.6, 2.8, 7.8);
            let (cx, cy) = p(5.6, 5.6);
            c.fill_circle(cx, cy, 0.95 * s, color);
        }
        IconKind::Ocr => {
            line(2.8, 5.5, 2.8, 2.8);
            line(2.8, 2.8, 5.5, 2.8);
            line(10.5, 2.8, 13.2, 2.8);
            line(13.2, 2.8, 13.2, 5.5);
            line(13.2, 10.5, 13.2, 13.2);
            line(13.2, 13.2, 10.5, 13.2);
            line(5.5, 13.2, 2.8, 13.2);
            line(2.8, 13.2, 2.8, 10.5);
            line(5.2, 7.0, 10.8, 7.0);
            line(5.2, 9.6, 9.2, 9.6);
        }
        IconKind::PinScreen => {
            rect_s(2.4, 2.8, 11.2, 8.4, 1.2);
            line(8.0, 11.2, 8.0, 13.6);
            line(5.6, 13.6, 10.4, 13.6);
        }
        IconKind::Link => {
            line(6.2, 9.8, 9.8, 6.2);
            rect_s(2.4, 7.6, 5.6, 5.6, 2.4);
            rect_s(8.0, 2.8, 5.6, 5.6, 2.4);
        }
        IconKind::Eye => {
            let (cx, cy) = p(8.0, 8.0);
            c.stroke_circle(cx, cy, 2.1 * s, st, color);
            line(2.0, 8.0, 5.2, 4.8);
            line(5.2, 4.8, 10.8, 4.8);
            line(10.8, 4.8, 14.0, 8.0);
            line(14.0, 8.0, 10.8, 11.2);
            line(10.8, 11.2, 5.2, 11.2);
            line(5.2, 11.2, 2.0, 8.0);
        }
        IconKind::More => {
            let (c1x, c1y) = p(3.8, 8.0);
            let (c2x, c2y) = p(8.0, 8.0);
            let (c3x, c3y) = p(12.2, 8.0);
            c.fill_circle(c1x, c1y, 1.15 * s, color);
            c.fill_circle(c2x, c2y, 1.15 * s, color);
            c.fill_circle(c3x, c3y, 1.15 * s, color);
        }
        IconKind::Sun => {
            let (cx, cy) = p(8.0, 8.0);
            c.stroke_circle(cx, cy, 2.9 * s, st, color);
            line(8.0, 1.6, 8.0, 3.2);
            line(8.0, 12.8, 8.0, 14.4);
            line(1.6, 8.0, 3.2, 8.0);
            line(12.8, 8.0, 14.4, 8.0);
            line(3.4, 3.4, 4.5, 4.5);
            line(11.5, 11.5, 12.6, 12.6);
            line(12.6, 3.4, 11.5, 4.5);
            line(4.5, 11.5, 3.4, 12.6);
        }
        IconKind::Moon => {
            // Crisp crescent moon polygon outline
            let pts = [
                (11.8, 10.6),
                (9.6, 12.6),
                (6.4, 12.6),
                (4.0, 10.2),
                (3.6, 7.0),
                (5.2, 4.0),
                (8.0, 2.8),
                (6.8, 5.4),
                (7.2, 8.2),
                (9.4, 10.2),
                (11.8, 10.6),
            ];
            for w in pts.windows(2) {
                line(w[0].0, w[0].1, w[1].0, w[1].1);
            }
        }
        IconKind::Note => {
            line(11.0, 2.6, 13.4, 5.0);
            line(13.4, 5.0, 5.4, 13.0);
            line(5.4, 13.0, 3.0, 13.0);
            line(3.0, 13.0, 3.0, 10.6);
            line(3.0, 10.6, 11.0, 2.6);
        }
        IconKind::Wifi => {
            line(2.4, 6.2, 8.0, 3.8);
            line(8.0, 3.8, 13.6, 6.2);
            line(4.6, 9.0, 8.0, 7.2);
            line(8.0, 7.2, 11.4, 9.0);
            let (cx, cy) = p(8.0, 12.0);
            c.fill_circle(cx, cy, 1.2 * s, color);
        }
        IconKind::Bluetooth => {
            line(8.0, 2.2, 8.0, 13.8);
            line(8.0, 2.2, 11.8, 5.4);
            line(11.8, 5.4, 4.5, 10.8);
            line(4.5, 5.2, 11.8, 10.6);
            line(11.8, 10.6, 8.0, 13.8);
        }
        IconKind::Scissors => {
            let (c1x, c1y) = p(4.5, 11.5);
            let (c2x, c2y) = p(4.5, 4.5);
            c.stroke_circle(c1x, c1y, 1.8 * s, st, color);
            c.stroke_circle(c2x, c2y, 1.8 * s, st, color);
            line(6.0, 5.6, 13.2, 11.2);
            line(6.0, 10.4, 13.2, 4.8);
        }
        IconKind::Mic => {
            rect_s(5.8, 2.0, 4.4, 6.8, 2.2);
            line(4.0, 7.8, 4.0, 9.2);
            line(12.0, 7.8, 12.0, 9.2);
            line(4.0, 9.2, 8.0, 11.4);
            line(12.0, 9.2, 8.0, 11.4);
            line(8.0, 11.4, 8.0, 13.8);
            line(5.8, 13.8, 10.2, 13.8);
        }
        IconKind::Volume => {
            line(3.0, 6.2, 5.6, 6.2);
            line(5.6, 6.2, 9.2, 3.2);
            line(9.2, 3.2, 9.2, 12.8);
            line(9.2, 12.8, 5.6, 9.8);
            line(5.6, 9.8, 3.0, 9.8);
            line(3.0, 9.8, 3.0, 6.2);
            line(11.6, 5.6, 12.8, 8.0);
            line(12.8, 8.0, 11.6, 10.4);
        }
        IconKind::Play => {
            line(5.2, 3.4, 12.6, 8.0);
            line(12.6, 8.0, 5.2, 12.6);
            line(5.2, 12.6, 5.2, 3.4);
        }
        IconKind::Pause => {
            line(5.4, 3.6, 5.4, 12.4);
            line(10.6, 3.6, 10.6, 12.4);
        }
        IconKind::Prev => {
            line(4.0, 4.0, 4.0, 12.0);
            line(12.0, 4.0, 6.0, 8.0);
            line(6.0, 8.0, 12.0, 12.0);
            line(12.0, 12.0, 12.0, 4.0);
        }
        IconKind::Next => {
            line(12.0, 4.0, 12.0, 12.0);
            line(4.0, 4.0, 10.0, 8.0);
            line(10.0, 8.0, 4.0, 12.0);
            line(4.0, 12.0, 4.0, 4.0);
        }
        IconKind::CheckSquare => {
            rect_s(2.6, 2.6, 10.8, 10.8, 2.2);
            line(5.2, 8.2, 7.2, 10.4);
            line(7.2, 10.4, 11.2, 5.8);
        }
        IconKind::LayersPlus => {
            // Back stack corner + front card + top-right '+' badge (external batch accumulate)
            rect_s(2.4, 5.8, 7.6, 7.6, 1.4);
            line(5.0, 3.6, 8.4, 3.6);
            line(12.2, 8.4, 12.2, 11.0);
            line(11.8, 2.2, 11.8, 6.4);
            line(9.7, 4.3, 13.9, 4.3);
        }
        IconKind::FileDoc => {
            // Clean document page with folded top-right dog-ear + 2 subtle content lines
            line(3.6, 2.2, 9.4, 2.2);
            line(9.4, 2.2, 12.6, 5.4);
            line(12.6, 5.4, 12.6, 13.8);
            line(12.6, 13.8, 3.6, 13.8);
            line(3.6, 13.8, 3.6, 2.2);
            line(9.2, 2.4, 9.2, 5.6);
            line(9.2, 5.6, 12.4, 5.6);
            line(5.6, 8.4, 10.6, 8.4);
            line(5.6, 11.0, 9.2, 11.0);
        }
        IconKind::Folder => {
            // Classic Windows folder outline with top-left tab
            line(2.2, 4.2, 2.2, 13.0);
            line(2.2, 13.0, 13.8, 13.0);
            line(13.8, 13.0, 13.8, 5.4);
            line(13.8, 5.4, 7.6, 5.4);
            line(7.6, 5.4, 6.2, 3.6);
            line(6.2, 3.6, 2.8, 3.6);
            line(2.8, 3.6, 2.2, 4.2);
        }
        IconKind::FolderOpen => {
            // Open folder silhouette for "Show in Explorer"
            line(2.0, 4.2, 2.0, 12.6);
            line(2.0, 4.2, 2.6, 3.6);
            line(2.6, 3.6, 6.0, 3.6);
            line(6.0, 3.6, 7.4, 5.2);
            line(7.4, 5.2, 12.6, 5.2);
            line(12.6, 5.2, 12.6, 7.2);
            line(2.0, 12.6, 12.6, 12.6);
            line(12.6, 12.6, 14.2, 7.4);
            line(14.2, 7.4, 4.4, 7.4);
            line(4.4, 7.4, 2.0, 12.6);
        }
        IconKind::LayoutSwitch => {
            // Split-layout frame representing Compact <-> Wide quick toggle
            rect_s(2.2, 2.8, 11.6, 10.4, 1.8);
            line(6.6, 2.8, 6.6, 13.2);
            line(8.6, 6.2, 11.8, 6.2);
            line(8.6, 9.8, 11.8, 9.8);
        }
        IconKind::Edit => {
            // Crisp square-with-pencil inline edit icon
            line(8.8, 3.0, 3.4, 3.0);
            line(3.4, 3.0, 2.6, 3.8);
            line(2.6, 3.8, 2.6, 12.6);
            line(2.6, 12.6, 3.4, 13.4);
            line(3.4, 13.4, 12.2, 13.4);
            line(12.2, 13.4, 13.0, 12.6);
            line(13.0, 12.6, 13.0, 7.2);
            line(11.6, 2.4, 13.6, 4.4);
            line(13.6, 4.4, 7.8, 10.2);
            line(7.8, 10.2, 5.6, 10.4);
            line(5.6, 10.4, 5.8, 8.2);
            line(5.8, 8.2, 11.6, 2.4);
        }
        IconKind::DensityComfortable => {
            // 2 generous stacked card outlines for Comfortable density
            rect_s(2.4, 2.4, 11.2, 4.7, 1.5);
            rect_s(2.4, 8.9, 11.2, 4.7, 1.5);
        }
        IconKind::DensityCompact => {
            // 3 sleek dense card strips for Compact density
            rect_s(2.4, 2.2, 11.2, 2.9, 1.1);
            rect_s(2.4, 6.55, 11.2, 2.9, 1.1);
            rect_s(2.4, 10.9, 11.2, 2.9, 1.1);
        }
        IconKind::CompactList => {
            // Crisp 3-row high-density horizontal strip list icon
            let (d1x, d1y) = p(3.0, 4.0);
            let (d2x, d2y) = p(3.0, 8.0);
            let (d3x, d3y) = p(3.0, 12.0);
            c.fill_circle(d1x, d1y, 1.05 * s, color);
            c.fill_circle(d2x, d2y, 1.05 * s, color);
            c.fill_circle(d3x, d3y, 1.05 * s, color);
            line(5.8, 4.0, 13.6, 4.0);
            line(5.8, 8.0, 13.6, 8.0);
            line(5.8, 12.0, 13.6, 12.0);
        }
        IconKind::Star => {
            // Crisp 5-point star outline for the v5.0.0 Snippets & Favorites tab
            let pts = [
                (8.0f32, 2.2f32),
                (9.8, 5.9),
                (13.8, 6.4),
                (10.9, 9.2),
                (11.6, 13.2),
                (8.0, 11.3),
                (4.4, 13.2),
                (5.1, 9.2),
                (2.2, 6.4),
                (6.2, 5.9),
            ];
            for i in 0..pts.len() {
                let (x1, y1) = pts[i];
                let (x2, y2) = pts[(i + 1) % pts.len()];
                line(x1, y1, x2, y2);
            }
        }
        IconKind::Broom => {
            // Crisp diagonal sweeper/clear icon for Clear System Clipboard
            line(10.6, 2.4, 7.2, 7.0);
            line(4.4, 7.0, 10.6, 7.0);
            line(4.4, 7.0, 2.8, 12.8);
            line(10.6, 7.0, 12.4, 12.8);
            line(2.8, 12.8, 12.4, 12.8);
            line(6.2, 9.4, 5.6, 12.8);
            line(9.0, 9.4, 9.6, 12.8);
        }
        IconKind::QrCode => {
            rect_s(2.2, 2.2, 4.6, 4.6, 0.7);
            rect_s(9.2, 2.2, 4.6, 4.6, 0.7);
            rect_s(2.2, 9.2, 4.6, 4.6, 0.7);
            line(9.4, 9.4, 11.4, 9.4);
            line(13.6, 9.4, 13.6, 13.6);
            line(9.4, 11.6, 11.8, 11.6);
            line(11.4, 13.6, 13.6, 13.6);
        }
        IconKind::Lock => {
            rect_s(3.2, 7.2, 9.6, 6.4, 1.4);
            line(5.2, 7.2, 5.2, 4.8);
            line(10.8, 7.2, 10.8, 4.8);
            line(5.2, 4.8, 6.4, 3.2);
            line(10.8, 4.8, 9.6, 3.2);
            line(6.4, 3.2, 9.6, 3.2);
        }
        IconKind::Check => {
            line(3.2, 8.4, 6.6, 11.8);
            line(6.6, 11.8, 12.8, 4.4);
        }
        IconKind::ChevronRight => {
            line(6.0, 3.8, 10.4, 8.0);
            line(10.4, 8.0, 6.0, 12.2);
        }
        IconKind::ArrowUp => {
            line(8.0, 3.2, 8.0, 12.8);
            line(4.4, 6.8, 8.0, 3.2);
            line(11.6, 6.8, 8.0, 3.2);
        }
        IconKind::ArrowDown => {
            line(8.0, 3.2, 8.0, 12.8);
            line(4.4, 9.2, 8.0, 12.8);
            line(11.6, 9.2, 8.0, 12.8);
        }
        IconKind::Power => {
            line(8.0, 2.2, 8.0, 7.6);
            // Open power arc (~280 deg) made of crisp symmetric segments
            let pts = [
                (11.2, 4.2),
                (13.0, 6.6),
                (13.0, 9.8),
                (11.0, 12.4),
                (8.0, 13.4),
                (5.0, 12.4),
                (3.0, 9.8),
                (3.0, 6.6),
                (4.8, 4.2),
            ];
            for w in pts.windows(2) {
                line(w[0].0, w[0].1, w[1].0, w[1].1);
            }
        }
        IconKind::Shield => {
            line(8.0, 2.2, 13.0, 4.2);
            line(13.0, 4.2, 12.4, 9.2);
            line(12.4, 9.2, 8.0, 13.6);
            line(8.0, 13.6, 3.6, 9.2);
            line(3.6, 9.2, 3.0, 4.2);
            line(3.0, 4.2, 8.0, 2.2);
            line(5.8, 8.0, 7.4, 9.6);
            line(7.4, 9.6, 10.4, 6.2);
        }
        IconKind::Globe => {
            let (cx, cy) = p(8.0, 8.0);
            c.stroke_circle(cx, cy, 5.4 * s, st, color);
            line(2.8, 8.0, 13.2, 8.0);
            line(8.0, 2.6, 8.0, 13.4);
            line(5.6, 3.2, 5.6, 12.8);
            line(10.4, 3.2, 10.4, 12.8);
        }
        IconKind::BellOff => {
            line(8.0, 2.2, 8.0, 3.4);
            line(5.2, 4.4, 8.0, 3.4);
            line(8.0, 3.4, 10.8, 4.4);
            line(10.8, 4.4, 11.6, 10.0);
            line(4.4, 10.0, 5.2, 4.4);
            line(3.2, 11.4, 12.8, 11.4);
            line(6.8, 13.2, 9.2, 13.2);
            line(2.6, 2.8, 13.4, 13.2);
        }
        IconKind::Sparkles => {
            // Crisp 4-point primary star + small accent star
            line(7.2, 2.4, 8.4, 6.6);
            line(8.4, 6.6, 12.6, 7.8);
            line(12.6, 7.8, 8.4, 9.0);
            line(8.4, 9.0, 7.2, 13.2);
            line(7.2, 13.2, 6.0, 9.0);
            line(6.0, 9.0, 1.8, 7.8);
            line(1.8, 7.8, 6.0, 6.6);
            line(6.0, 6.6, 7.2, 2.4);
            line(12.2, 2.4, 12.2, 5.0);
            line(10.9, 3.7, 13.5, 3.7);
        }
        IconKind::AppWindow => {
            rect_s(2.4, 3.0, 11.2, 10.0, 1.8);
            line(2.6, 6.0, 13.4, 6.0);
            let (d1x, d1y) = p(4.4, 4.5);
            let (d2x, d2y) = p(6.2, 4.5);
            c.fill_circle(d1x, d1y, 0.7 * s, color);
            c.fill_circle(d2x, d2y, 0.7 * s, color);
        }
        IconKind::Code => {
            line(5.8, 4.6, 2.6, 8.0);
            line(2.6, 8.0, 5.8, 11.4);
            line(10.2, 4.6, 13.4, 8.0);
            line(13.4, 8.0, 10.2, 11.4);
            line(8.8, 3.4, 7.2, 12.6);
        }
        IconKind::Image => {
            rect_s(2.4, 3.0, 11.2, 10.0, 1.8);
            let (sx, sy) = p(5.6, 6.2);
            c.fill_circle(sx, sy, 1.05 * s, color);
            line(3.2, 11.6, 6.8, 8.2);
            line(6.8, 8.2, 9.2, 10.4);
            line(8.4, 9.6, 10.8, 7.4);
            line(10.8, 7.4, 13.0, 11.6);
        }
        IconKind::MoreVertical => {
            for dy in [4.2, 8.0, 11.8] {
                let (cx, cy) = p(8.0, dy);
                c.fill_circle(cx, cy, 1.15 * s, color);
            }
        }
        IconKind::MinimalMode => {
            // Left slim rail + clean horizontal feed rows
            rect_s(2.2, 2.6, 11.6, 10.8, 1.8);
            line(5.6, 2.8, 5.6, 13.2);
            line(7.6, 5.8, 11.8, 5.8);
            line(7.6, 8.2, 11.8, 8.2);
            line(7.6, 10.6, 10.6, 10.6);
        }
        IconKind::ExpandView => {
            // Return to full expanded UI (left rail expanding right with outward chevron)
            rect_s(2.2, 2.6, 11.6, 10.8, 1.8);
            line(6.2, 2.8, 6.2, 13.2);
            line(8.6, 6.0, 11.0, 8.0);
            line(11.0, 8.0, 8.6, 10.0);
        }
    }
}
