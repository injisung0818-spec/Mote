# Mote

[한국어](README.md) | **English**

**Your PC, Anywhere.**

## Project Overview

Mote aims to let you use your own Windows PC from a Mac with low interaction latency.
This repository contains design notes, development tooling and a [local Windows capture probe](apps/windows-host/README.md).
The probe reports primary display resolution, pixel format, FPS and frame acquisition time.
[Windows performance diagnostics](docs/testing/host-performance.md) distinguish unique WGC timestamps from encoding stages and compare the original and revised frame limiters. In the RTX 3050 Quick run, QHD output rose from 51.99 FPS with the original limiter to 58.38 FPS with the revised default.
FHD reached 58.13 FPS. Both resolutions exceeded 5 ms mean processing time. The optional wider tolerance is awaiting hardware tests.
In the [144 Hz, 8 ms Phase tests](docs/testing/nvenc-latency.md) on the RTX 3050, QHD rose from 48.14 to 59.91 FPS and FHD from 48.34 to 59.96 FPS. Mean processing times over 31 seconds each were 8.0082 and 6.1764 ms respectively. Phase remains opt-in. The 5 ms target and sustained validation are outstanding.
Tests on an NVIDIA GeForce RTX 3050 confirmed NVENC H.264 encoding, QHD file output and playback in VLC.
In the earlier #7 tests with a 60 FPS target, output averaged 46.80 FPS at FHD, 48.50 FPS at QHD and 50.53 FPS when saving QHD to disk.
Average input was below 60 FPS in all three runs. Mean time from GPU input preparation to output reception exceeded the 5 ms target in each run.
[Windows hardware tests](docs/testing/README.md) confirmed QHD frame reception and Ctrl+C shutdown. There is no client or host for remote sessions yet.

The [macOS prototype](apps/macos/README.md) supports synthetic patterns and local H.264 files.
Both synthetic H.264 and the original Windows NVENC QHD capture were hardware-decoded with VideoToolbox and rendered with Metal on Apple M5.
The [preferred architecture](docs/decisions/0003-videotoolbox.md) uses GPUI for controls and input and a separate Metal renderer for video.
An [embedded MTKView](docs/decisions/0004-integrated-metal.md) now shares one window with GPUI. See [integrated measurements](docs/testing/integrated-metal.md). Direct GPUI output and the standalone window remain available for comparison.
Both prior [30-minute MTKView runs](docs/testing/videotoolbox.md) averaged about 60 submissions per second.
One 108.435 ms delay on synthetic video requires further investigation.
Network playback and remote control are not implemented yet.

## Features

The following remote features are planned.

- View the Windows desktop in a native Mac window.
- Stream H.264 video using NVIDIA NVENC and WebRTC.
- Send keyboard and pointer input only with host authorization.

## Architecture

The Windows host would capture frames and encode them with NVENC. The macOS client
would decode and display the video. A separate WebRTC data channel would carry authorized
input back to the host. See the [session design](docs/architecture/README.md).

## Tech Stack

| Component | Current or planned technology |
| --- | --- |
| macOS client | Rust, GPUI 0.3.0, VideoToolbox, Metal and MTKView |
| Windows host | Rust, Windows Graphics Capture, D3D11 |
| Video | H.264 via NVIDIA NVENC |
| Transport | WebRTC |

## Project Structure

| Path | Responsibility |
| --- | --- |
| [apps/macos](apps/macos/README.md) | Client UI, playback and local input |
| [apps/windows-host](apps/windows-host/README.md) | Capture, encoding and host permissions |
| [crates/mote-core](crates/mote-core/README.md) | Platform-independent Rust session rules |
| [crates/mote-protocol](crates/mote-protocol/README.md) | Rust wire types and validation |
| [protocols](protocols/README.md) | Language-neutral contracts and fixtures |
| [docs/architecture](docs/architecture/README.md) | Components and data flow |
| [docs/decisions](docs/decisions/README.md) | Architecture decision records |
| [docs/development](docs/development/README.md) | Local setup |
| [docs/security](docs/security/README.md) | Threats and transport safeguards |
| [docs/testing](docs/testing/README.md) | Checks and measurement plans |
| [scripts](scripts/check.py) | Repository checks |
| [.github/ISSUE_TEMPLATE](.github/ISSUE_TEMPLATE) | Eight issue forms |
| [.github/workflows](.github/workflows/ci.yml) | Platform CI |

## Development Setup

Clone the repository and follow the [local validation guide](docs/development/README.md).
Open an issue before starting any work.

## Requirements

Repository checks use Git, Python 3.10+ and PyYAML. The primary development machine
is a MacBook Pro M5. On Apple Silicon with stable Rust and Xcode developer tools, run `cargo run --locked --release -p mote-client`. Building the probe requires Rust. Encoding requires Windows x64, an NVIDIA GPU with H.264 NVENC support and driver 531.61 or newer. Capture-only mode uses D3D11 on Windows 10 1903 or later and does not require NVENC. Minimum OS versions for the final product are undecided.

## Roadmap

1. Define pairing, permissions and a versioned session contract.
2. Analyze WGC delivery and FPS limiting, then reduce GPU processing time to target sustained 60 FPS at FHD and QHD. Validate 30 FPS mode and long-run stability, and expand automated tests.
3. Connect received video to the embedded Metal view in a view-only prototype and measure color reproduction and capture-to-display latency.
4. Add revocable input control and test disconnect recovery.

## Security

Read the [reporting policy](SECURITY.md) and [proposed security design](docs/security/README.md)
before sharing diagnostics.

## Contributing

Use Korean for documentation, comments, issues, PRs, commit descriptions and discussions.
Use English for identifiers, file and directory names, and API fields. Technical terms may stay in English.
Update both root READMEs together. Other documentation is in Korean.

Follow the [issue and review process](CONTRIBUTING.md) and [code of conduct](CODE_OF_CONDUCT.md).

## License

No license has been selected. MIT is under consideration.
