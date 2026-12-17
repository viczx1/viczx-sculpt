# Security policy

viczx-sculpt reads scripts and 3D files (GLB, OBJ, STL, STEP, PNG, JPEG) that may come from untrusted sources, for
example when an AI agent or the optional HTTP server runs other people's scripts. Bugs that let a script or file
crash the process, use unbounded memory or time, or read or write files outside the allowed folders are security
issues.

## Reporting

Please report privately through GitHub: **Security → Report a vulnerability** on
https://github.com/viczx1/viczx-sculpt (private vulnerability reporting). Include the script or file that triggers
the problem, the command you ran, and the version (`viczx-sculpt --version`).

Please don't open a public issue for a security problem. You'll get a reply within 7 days. Once a fix is released,
you'll be credited in the release notes unless you'd rather not be.

## Supported versions

Fixes go into the latest release. Older versions are not patched.
