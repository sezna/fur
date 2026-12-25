# Changelog

## 0.1.0 - 2026-12-25

The first release that is usable as a browser.

### Added

- Open a `gopher://` address given on the command line
- Text files are shown as documents
- Search items prompt for a query
- `quit` command; end of input also exits
- Request timeout and a limit on response size
- Latin-1 pages and selectors
- IPv6 addresses

### Changed

- Upgraded to tokio 1.x and removed the `mio` dependency
- Network and input errors are reported and leave you on the current page, instead of ending the program
- Menu lines that are not well formed are shown as plain text
- Control characters in server text are no longer sent to the terminal
- The license field is now the SPDX identifier `GPL-3.0-only` (the same license as before)

### Fixed

- Startup failure when connecting on current macOS
- Menu numbers that did not match the item opened
- Crashes on blank lines, short lines, invalid ports and out-of-range selections
- Requests now end in CRLF as the protocol requires
- Web links are no longer sent to the gopher server as selectors

## 0.0.1

Initial release.
