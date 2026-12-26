# AUREX Brand Identity Guide

**Name:** AUREX (permanent, all-caps in wordmark)  
**Tagline:** *Beyond Downloading.*

## Mark Construction
- **Symbol:** Architectural geometric **A** with two beveled metallic pillars meeting at a flat apex, paired with a floating precision chevron crossbar that encodes downward transfer velocity without cliché arrows.
- **Wordmark:** Custom geometric vector letterforms (pure `<path>` outlines, zero `<text>` dependencies).
- **No-glow discipline:** No SVG filters, drop shadows, or decorative blurs.

## Palette Tokens
| Role | Hex | Usage |
|---|---|---|
| Canvas | `#07090D` | Deep charcoal/black application backdrop |
| Sidebar | `#0A0D14` | Primary navigation rail |
| Surface 1 | `#0F141E` | Cards, panels, tables |
| Surface 2 | `#151C2A` | Elevated controls, inputs, modals |
| Hairline Border | `#1E2738` | 1px subtle dividers |
| Silver Highlight | `#F2F6FA` | Primary chrome highlight |
| Silver Midtone | `#C3CDD9` | Primary metallic surface |
| Steel Shadow | `#64748B` | Faceted shadow plane |
| Accent Cyan-Teal | `#22A3B8` | Primary interactive accent / active state |
| Accent Sky | `#38BDF8` | Telemetry / throughput curve |
| Completed | `#10B981` | Completed transfers |
| Queued | `#818CF8` | Queued items |
| Paused | `#D97706` | Paused transfers |
| Failed | `#EF4444` | Failed transfers |

## Clear Space & Minimum Sizes
- **Clear space:** Maintain at least `0.5 × H` (half symbol height) on all sides.
- **Symbol minimum:** `16 × 16 px` (use `aurex-icon.ico` on Windows).
- **Horizontal lockup minimum:** `120 px` width on screen.

## Approved Variants
- `aurex-symbol.svg` — Standalone metallic silver symbol
- `aurex-logo-primary.svg` — Transparent horizontal lockup for dark surfaces
- `aurex-logo-dark.svg` — Dark card lockup (`#07090D`)
- `aurex-logo-light.svg` — Light card lockup (`#F8FAFC`)
- `aurex-logo-mono-white.svg` / `aurex-logo-mono-black.svg` — Single-color print & UI marks
- `aurex-symbol-mono-white.svg` / `aurex-symbol-mono-black.svg` — Single-color symbols
- `aurex-icon.ico` & `aurex-icon-256.png` — Multi-resolution Windows app icon
