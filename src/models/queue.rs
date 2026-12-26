#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueState {
    Running,
    Scheduled,
    Paused,
    Idle,
}

impl QueueState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Scheduled => "Scheduled",
            Self::Paused => "Paused",
            Self::Idle => "Idle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueuePriority {
    High,
    Normal,
    Low,
}

impl QueuePriority {
    pub fn label(self) -> &'static str {
        match self {
            Self::High => "High",
            Self::Normal => "Normal",
            Self::Low => "Low",
        }
    }

    pub fn bump_up(self) -> Self {
        match self {
            Self::Low => Self::Normal,
            Self::Normal | Self::High => Self::High,
        }
    }
}

#[derive(Debug, Clone)]
pub struct QueueItem {
    pub id: u64,
    pub name: String,
    pub state: QueueState,
    pub active_count: u32,
    pub pending_count: u32,
    pub speed_limit: String,
    pub speed_limit_bps: Option<u64>,
    pub max_concurrent: u32,
    pub priority: QueuePriority,
}
