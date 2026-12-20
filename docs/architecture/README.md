# Proposed session architecture

1. Pair the devices and authenticate signaling. Negotiate protocol version and video capabilities.
2. Establish WebRTC connectivity and verify peer identity. Keep capture disabled until host approval.
3. Send captured frames through NVENC to a video track. Decode on macOS and present the latest frame.
   Bound queues and discard stale frames before encoding when the pipeline falls behind.
4. Enable the return data channel for input only after a separate control grant.
   Validate each event against current session state on Windows.
5. On disconnect, revoke control, release held input and stop capture. Reconnect with fresh authorization.

Signaling deployment, NAT traversal services and library choices remain open.
Record decisions in the [decision log](../decisions/README.md).
