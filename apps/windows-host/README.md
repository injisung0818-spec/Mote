# Windows host

Rust adapters will own capture, NVENC resources and Windows input APIs. Enforce host consent
before dispatch and release held keys when a session ends.
