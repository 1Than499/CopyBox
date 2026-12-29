use std::sync::mpsc;

use copybox_platform::traits::TrayBackend;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::StandardItem;
use ksni::{Icon, MenuItem, Tray};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    ToggleWindow,
    TogglePause,
    OpenSettings,
    Quit,
}

struct CopyBoxSniTray {
    tooltip: String,
    paused: bool,
    visible: bool,
    tx: mpsc::Sender<TrayEvent>,
}

/// Generates a crisp 32x32 ARGB32 (network byte order `[A, R, G, B]`) rounded CopyBox brand icon.
fn generate_brand_icon_argb32() -> Icon {
    const SIZE: i32 = 32;
    let mut data = Vec::with_capacity((SIZE * SIZE * 4) as usize);
    let r = 7.0f32;
    let half = SIZE as f32 * 0.5;
    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            // Signed distance to rounded box [2, 30] x [2, 30]
            let qx = (px - half).abs() - (14.0 - r);
            let qy = (py - half).abs() - (14.0 - r);
            let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
            let inside = qx.max(qy).min(0.0);
            let dist = outside + inside - r;
            let alpha = (0.5 - dist).clamp(0.0, 1.0);

            if alpha <= 0.001 {
                data.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }

            // Blue gradient backdrop (#2563EB -> #3B82F6)
            let t = (px + py) / (SIZE as f32 * 2.0);
            let mut cr = 37.0 + (59.0 - 37.0) * t;
            let mut cg = 99.0 + (130.0 - 99.0) * t;
            let mut cb = 235.0 + (246.0 - 235.0) * t;

            // Crisp white inner clipboard glyph
            let is_body = (9.0..=23.0).contains(&px)
                && (10.0..=24.0).contains(&py)
                && !((11.5..=20.5).contains(&px) && (13.0..=21.5).contains(&py));
            let is_clip = (12.5..=19.5).contains(&px) && (8.0..=11.0).contains(&py);
            let is_line1 = (13.0..=19.0).contains(&px) && (15.0..=16.5).contains(&py);
            let is_line2 = (13.0..=17.5).contains(&px) && (18.0..=19.5).contains(&py);
            if is_body || is_clip || is_line1 || is_line2 {
                cr = 255.0;
                cg = 255.0;
                cb = 255.0;
            }

            let a_u8 = (alpha * 255.0).round() as u8;
            data.extend_from_slice(&[a_u8, cr as u8, cg as u8, cb as u8]);
        }
    }
    Icon {
        width: SIZE,
        height: SIZE,
        data,
    }
}

impl Tray for CopyBoxSniTray {
    fn id(&self) -> String {
        "copybox".to_string()
    }

    fn title(&self) -> String {
        self.tooltip.clone()
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        vec![generate_brand_icon_argb32()]
    }

    fn status(&self) -> ksni::Status {
        if self.visible {
            ksni::Status::Active
        } else {
            ksni::Status::Passive
        }
    }

    fn activate(&mut self, _x: i32, _y: i32, _xdg_token: Option<String>) {
        let _ = self.tx.send(TrayEvent::ToggleWindow);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let pause_label = if self.paused {
            "恢复剪贴板监听"
        } else {
            "暂停剪贴板监听"
        };
        vec![
            StandardItem {
                label: "显示 / 隐藏 CopyBox".to_string(),
                activate: Box::new(|this: &mut Self, _token: Option<String>| {
                    let _ = this.tx.send(TrayEvent::ToggleWindow);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: pause_label.to_string(),
                activate: Box::new(|this: &mut Self, _token: Option<String>| {
                    this.paused = !this.paused;
                    let _ = this.tx.send(TrayEvent::TogglePause);
                }),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "设置".to_string(),
                activate: Box::new(|this: &mut Self, _token: Option<String>| {
                    let _ = this.tx.send(TrayEvent::OpenSettings);
                }),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "退出 CopyBox".to_string(),
                activate: Box::new(|this: &mut Self, _token: Option<String>| {
                    let _ = this.tx.send(TrayEvent::Quit);
                }),
                ..Default::default()
            }
            .into(),
        ]
    }
}

pub struct LinuxTray {
    handle: Option<Handle<CopyBoxSniTray>>,
    visible: bool,
}

impl LinuxTray {
    pub fn spawn(tooltip: &str) -> (Self, mpsc::Receiver<TrayEvent>) {
        let (tx, rx) = mpsc::channel();
        let tray = CopyBoxSniTray {
            tooltip: tooltip.to_string(),
            paused: false,
            visible: true,
            tx,
        };
        let handle = tray.spawn().ok();
        let visible = handle.is_some();
        (Self { handle, visible }, rx)
    }

    pub fn set_paused(&self, paused: bool) {
        if let Some(ref h) = self.handle {
            h.update(|t| {
                t.paused = paused;
            });
        }
    }
}

impl TrayBackend for LinuxTray {
    fn is_active(&self) -> bool {
        self.handle.is_some() && self.visible
    }

    fn update_tooltip(&self, tooltip: &str) {
        if let Some(ref h) = self.handle {
            let text = tooltip.to_string();
            h.update(|t| {
                t.tooltip = text;
            });
        }
    }

    fn set_visible(&mut self, visible: bool, tooltip: &str) {
        self.visible = visible;
        if let Some(ref h) = self.handle {
            let text = tooltip.to_string();
            h.update(|t| {
                t.visible = visible;
                t.tooltip = text;
            });
        }
    }
}
