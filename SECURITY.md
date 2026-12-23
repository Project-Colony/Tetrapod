# Security Policy

Tetrapod listens on port 53317 for every device of the local network, and
writes what they send once the user accepts. In scope: writing outside the
chosen folder or over an existing file, receiving without the user's agreement,
passing for a known device, sending to another device than the chosen one,
filling the disk or the memory, a received name that runs or hides something,
and reading the private key in `identity.json` from another account.

The network core in `crates/tetrapod-localsend` is LocalSend's. A flaw that is
also in LocalSend 1.19.1 is better reported
[there](https://github.com/localsend/localsend/security/advisories/new) too.

## Supported versions

There is no release yet: report against the `main` branch. Once releases
exist, only the **latest release** receives security fixes. The fix for a
vulnerability is the next release, not a patch to an older one.

## Reporting a vulnerability

Please report vulnerabilities **privately** via
[GitHub Security Advisories](https://github.com/Project-Colony/Tetrapod/security/advisories/new)
("Report a vulnerability"). Do not open a public issue for exploitable bugs.

Include the version (`tetrapod --version`) or the commit, the platform, and the
steps or the file that reproduce it. The report stays private until a fix is
out.
