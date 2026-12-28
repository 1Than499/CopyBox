#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupHealth {
    /// Autostart is off in settings and nothing active targets this executable.
    Disabled,
    /// Healthy Task Scheduler logon trigger (`highest_available = true` supports Admin without UAC).
    TaskSchedulerOk { highest_available: bool },
    /// Healthy `HKCU\...\Run` entry (or XDG `.desktop` autostart entry on Linux) and enabled.
    RegistryRunOk,
    /// `Run` entry exists, but Windows Task Manager / optimizer marked `StartupApproved\Run` disabled!
    BlockedByStartupApproved,
    /// Executable has `RUNASADMIN` compat flag under UAC Split-Token while using Registry `Run`
    /// (or a `LeastPrivilege` task) — Windows Explorer silently skips it at logon!
    BlockedByRunAsAdmin,
    /// Registered path points to a different location or Scheduled Task is disabled.
    PathMismatchOrTaskDisabled,
    /// Settings expects autostart ON, but neither Registry nor Task Scheduler has an active entry
    /// (e.g. blocked by security software).
    NotRegistered,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupDiagnostics {
    pub health: StartupHealth,
    pub is_task_scheduler: bool,
    pub task_highest: bool,
    pub has_runasadmin_compat: bool,
    pub startup_approved_disabled: bool,
}

impl Default for StartupDiagnostics {
    fn default() -> Self {
        Self {
            health: StartupHealth::Disabled,
            is_task_scheduler: false,
            task_highest: false,
            has_runasadmin_compat: false,
            startup_approved_disabled: false,
        }
    }
}
