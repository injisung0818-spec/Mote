# Validation plan

Both CI runners check tracked Markdown paths, text formatting, issue forms and configuration.
Review workflow changes locally with `actionlint`. No application targets exist yet.

When targets land, add Xcode build and XCTest on macOS, and Cargo build and tests on Windows.
Run shared protocol fixtures on both. Cover invalid certificates, fingerprint substitution,
expired invitations, view-only input rejection and disconnect during a held key.

Use a dedicated NVENC-capable Windows machine for hardware tests with synthetic scenes.
Record resolution, frame rate, codec settings, loss and network delay. Measure median and p95
capture-to-display latency with synchronized clocks or an external camera. Report dropped frames
and sample count alongside latency. Establish a baseline before setting regression limits.
