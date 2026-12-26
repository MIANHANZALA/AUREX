#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionAction {
    NotifyOnly,
    SleepSystem,
    ExitAurex,
    ShutDown,
}

impl CompletionAction {
    pub const ALL: [Self; 4] = [
        Self::NotifyOnly,
        Self::SleepSystem,
        Self::ExitAurex,
        Self::ShutDown,
    ];
}

impl std::fmt::Display for CompletionAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotifyOnly => write!(f, "Notify Only"),
            Self::SleepSystem => write!(f, "Sleep System"),
            Self::ExitAurex => write!(f, "Exit AUREX"),
            Self::ShutDown => write!(f, "Shut Down System"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SchedulerConfig {
    pub enabled: bool,
    pub start_time: String,
    pub stop_time: String,
    pub speed_cap_mbs: u32,
    pub nightly_uncapped: bool,
    pub auto_start_primary: bool,
    pub auto_retry_failed: bool,
    pub completion_action: CompletionAction,
}
