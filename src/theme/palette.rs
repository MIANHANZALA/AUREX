use iced::Color;

// Exact approved palette from design/aurex-prototype.html
pub const BG_VOID: Color = Color::from_rgb(0.039, 0.051, 0.078); // #0A0D14 (sidebar/topbar)
pub const BG_CANVAS: Color = Color::from_rgb(0.027, 0.035, 0.051); // #07090D
pub const BG_SURFACE_1: Color = Color::from_rgb(0.059, 0.078, 0.118); // #0F141E
pub const BG_SURFACE_2: Color = Color::from_rgb(0.082, 0.110, 0.165); // #151C2A
pub const BG_SURFACE_3: Color = Color::from_rgb(0.106, 0.141, 0.212); // #1B2436
pub const BG_HOVER: Color = Color::from_rgb(0.078, 0.106, 0.157); // #141B28

// Hairline borders
pub const BORDER: Color = Color::from_rgb(0.118, 0.153, 0.220); // #1E2738
pub const BORDER_STRONG: Color = Color::from_rgb(0.173, 0.220, 0.310); // #2C384F
#[allow(dead_code)]
pub const BORDER_SUBTLE: Color = Color::from_rgba(1.0, 1.0, 1.0, 0.05);

// Typography neutrals
pub const TEXT_PRIMARY: Color = Color::from_rgb(0.910, 0.929, 0.961); // #E8EDF5
pub const TEXT_SECONDARY: Color = Color::from_rgb(0.580, 0.639, 0.722); // #94A3B8
pub const TEXT_MUTED: Color = Color::from_rgb(0.392, 0.455, 0.545); // #64748B

// Metallic silver brand tones
pub const SILVER_HI: Color = Color::from_rgb(0.949, 0.965, 0.980); // #F2F6FA
pub const SILVER_MID: Color = Color::from_rgb(0.765, 0.804, 0.851); // #C3CDD9
#[allow(dead_code)]
pub const SILVER_LO: Color = Color::from_rgb(0.482, 0.533, 0.596); // #7B8898

// Restrained teal / sky accents from approved HTML
pub const ACCENT: Color = Color::from_rgb(0.133, 0.639, 0.722); // #22A3B8
pub const ACCENT_HOVER: Color = Color::from_rgb(0.169, 0.753, 0.847); // #2BC0D8
pub const ACCENT_CYAN: Color = Color::from_rgb(0.220, 0.741, 0.973); // #38BDF8
pub const ACCENT_TEAL: Color = Color::from_rgb(0.133, 0.639, 0.722); // #22A3B8
pub const ACCENT_TEXT_ON: Color = Color::from_rgb(0.020, 0.055, 0.086); // #050E16
pub const ACCENT_SOFT: Color = Color::from_rgba(0.133, 0.639, 0.722, 0.14);
pub const ACCENT_SOFT_BORDER: Color = Color::from_rgba(0.133, 0.639, 0.722, 0.34);

// Semantic status colors
pub const STATUS_DONE: Color = Color::from_rgb(0.063, 0.725, 0.506); // #10B981
pub const STATUS_DONE_TEXT: Color = Color::from_rgb(0.204, 0.827, 0.600); // #34D399
pub const STATUS_DONE_SOFT: Color = Color::from_rgba(0.063, 0.725, 0.506, 0.14);

pub const STATUS_QUEUED: Color = Color::from_rgb(0.506, 0.549, 0.973); // #818CF8
pub const STATUS_QUEUED_TEXT: Color = Color::from_rgb(0.647, 0.706, 0.988); // #A5B4FC
pub const STATUS_QUEUED_SOFT: Color = Color::from_rgba(0.506, 0.549, 0.973, 0.14);

pub const STATUS_PAUSED: Color = Color::from_rgb(0.851, 0.467, 0.024); // #D97706
pub const STATUS_PAUSED_TEXT: Color = Color::from_rgb(0.984, 0.749, 0.141); // #FBBF24
pub const STATUS_PAUSED_SOFT: Color = Color::from_rgba(0.851, 0.467, 0.024, 0.15);

pub const STATUS_FAILED: Color = Color::from_rgb(0.937, 0.267, 0.267); // #EF4444
pub const STATUS_FAILED_TEXT: Color = Color::from_rgb(0.984, 0.443, 0.522); // #FB7185
pub const STATUS_FAILED_SOFT: Color = Color::from_rgba(0.937, 0.267, 0.267, 0.14);

pub fn with_alpha(c: Color, a: f32) -> Color {
    Color {
        a: a.clamp(0.0, 1.0),
        ..c
    }
}

pub fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
}
