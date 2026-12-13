# Security policy

## Reporting a problem

Please **don't open a public issue** for a security problem. Report it privately instead: on this repository's
**Security** tab, choose **Report a vulnerability** (GitHub's private reporting). Only the maintainer sees it.

Include what you found, how to reproduce it, and which version you used. Open Stomp is maintained by one person, so
replies can take a few days, but every report is read. Once it's fixed, the fix is released and the report can be made
public, crediting you if you'd like.

## What counts

- The updater installing something that isn't a signed Open Stomp Manager release.
- A firmware, effect, NAM, IR or backup file that the app installs or sends to the pedal without checking it as it
  should (a firmware file that gets past the safety check, an effect whose SHA-256 doesn't match the library's).
- A file that makes the app run code, or read or write files it shouldn't.

Not sure whether something counts? Report it privately anyway.

## Supported versions

Fixes go into the newest release, and into the newest beta when there is one. Please check that the problem is still
there in the newest version before reporting it.
