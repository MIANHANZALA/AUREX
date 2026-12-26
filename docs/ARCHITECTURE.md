# AUREX Architecture

```text
c:\AUREX
├── assets/brand/          # Original geometric AUREX SVG kit + Windows ICO
├── browser-extension/     # Separate Chromium MV3 TypeScript extension
├── src/
│   ├── theme/             # 8px spacing, obsidian palette, typography, widget styles
│   ├── components/        # Reusable Iced widgets, splash canvas, charts, rows
│   ├── screens/           # 9 approved screens
│   ├── models/            # UI/domain view models
│   ├── motion.rs          # Demand-driven 60 FPS animation engine
│   ├── security.rs        # URL validation, filename sanitization, SHA-256
│   ├── db.rs              # SQLite WAL persistence & schema versioning
│   ├── engine/            # Parallel HTTP/HTTPS Range download engine
│   ├── native_host.rs     # Native Messaging framing & validation
│   ├── video_backend.rs   # yt-dlp / ffmpeg detection & JSON/progress parsing
│   ├── bin/
│   │   └── aurex-native-host.rs
│   ├── lib.rs             # Backend library exports
│   ├── app.rs             # Iced Elm-architecture state & navigation
│   └── main.rs            # Desktop executable entrypoint
└── tests/
    └── engine_integration.rs  # Local TcpListener HTTP integration tests
```
