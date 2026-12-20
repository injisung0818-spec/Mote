# Security policy

Mote has no released or supported builds. Reports about design and tooling are welcome.

## Private disclosure

Use [GitHub private reporting](https://github.com/injisung0818-spec/Mote/security/advisories/new)
if available. Otherwise ask the maintainer for a private channel in a generic issue without
technical details. Share the affected revision, impact and a minimal sanitized reproduction
privately. Coordinate disclosure with the maintainer.

## Public contributions

Never commit or attach API keys, tokens, private keys, signing certificates, personal IP addresses,
network settings, local configuration, session descriptions, raw logs or screen recordings.
Use synthetic examples. Inspect staged changes and attachments manually.
If a secret leaks, revoke or rotate it immediately and notify the maintainer privately.
Removing the latest copy alone leaves history exposed.

See the [transport proposal](docs/security/README.md).
