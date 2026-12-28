/// Opaque platform-neutral native window handle (Win32 `HWND`, X11 `Window`, Wayland `0`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct NativeWindowHandle(pub u64);

impl NativeWindowHandle {
    pub const NONE: Self = Self(0);

    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0
    }

    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScreenPoint {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    #[inline]
    pub const fn width(self) -> i32 {
        self.right - self.left
    }

    #[inline]
    pub const fn height(self) -> i32 {
        self.bottom - self.top
    }

    #[inline]
    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MonitorBounds {
    pub monitor_rect: ScreenRect,
    pub work_rect: ScreenRect,
    pub dpi_scale: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UipiMismatch {
    None,
    /// CopyBox is Medium and target is High (Admin) — OS blocks drop/input upward.
    TargetHigher,
    /// CopyBox is High (Admin) and target is Medium/Low — OS blocks COM callback across MIC.
    SelfHigher,
}
