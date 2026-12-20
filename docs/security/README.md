# Proposed TLS and WebRTC security model

Protect desktop content, input events, credentials and network metadata. Assume an attacker can
observe traffic, replay signaling messages or substitute a peer through compromised signaling.

- Require HTTPS or WSS with TLS 1.3 for signaling. Verify hostname and certificate chain.
  Reject invalid certificates and plaintext fallback. Disable early data for session changes.
- Authenticate both devices. Bind the expected DTLS fingerprint to the paired identity and fresh
  session through an independently authenticated exchange. Reject mismatches and expired or reused
  invitations. The pairing mechanism needs review before implementation.
- Use WebRTC DTLS-SRTP for media and SCTP over DTLS for data channels. Reject unprotected media.
  Use maintained libraries and short-lived TURN credentials. Evaluate relay-only mode for IP privacy.
- Require visible host consent for viewing and separate revocable control permission.
  Recheck permissions on each input event. End access immediately on revocation.
- Store credentials in OS secret stores. Exclude SDP, ICE candidates, tokens, frames and keystrokes
  from diagnostics. Test with synthetic devices and data.

Review against [WebRTC Security Architecture](https://www.rfc-editor.org/rfc/rfc8827.html)
and [TLS recommendations](https://www.rfc-editor.org/rfc/rfc9325.html).
