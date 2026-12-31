# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1](https://github.com/Thomas-Fernandes/rdata-viewer/compare/v0.1.0...v0.1.1) (2026-12-31)


### Bug Fixes

* never show values that are not in the file ([e75f475](https://github.com/Thomas-Fernandes/rdata-viewer/commit/e75f4758d4c9ee50fc1db41105e863cfa5ffe811))
* show R values instead of internal codes ([8de8ec8](https://github.com/Thomas-Fernandes/rdata-viewer/commit/8de8ec81faf5130fd296f2b8f02b9f0f96119552))

### 0.1.1 in detail

#### Fixed

- No more "There are multiple default editors available" warning when opening a file
- Factors show their labels instead of their internal integer codes
- `Date` and `POSIXct` columns show dates instead of numbers of days or seconds
- Durations, versions, Roman, hexadecimal and octal numbers show what R prints
- `integer64` columns show their actual values, exact over their whole range
- Numbers are no longer rounded to 2 decimals (`0.0004` was shown as `0.00`)
- Row names are displayed
- Column names are kept as they are (`a b` was shown as `a.b` in lists), and a column named `2024` is no longer moved first
- Matrix and data frame columns are split into one column each
- Contingency tables keep their layout
- A list inside a list stays one column, and lists of uneven lengths are refused instead of repeating values
- A column that cannot be read says so, and the others stay visible
- Data frames without rows open as an empty table
- Switching to an object that cannot be displayed no longer leaves the previous object's data on screen, and the error goes away when switching back

#### Added

- Support for `.rda` files

#### Changed

- webR is pinned to 0.6.1 instead of following the latest release

## [0.1.0] - 2026-01-16

### Added

- Initial release
- View `.rds` files containing R data frames
- View `.RData` files with support for multiple objects
- Interactive data grid powered by Perspective.js
- Object selector dropdown for `.RData` files with multiple objects
- Glassmorphism UI theme that adapts to VS Code themes
- "Open with RData Viewer" command and editor title button
- Right-click context menu option in file explorer
- Support for case-insensitive file extensions (`.rds`, `.RDS`, `.RData`, `.RDATA`, etc.)
- Row limiting (100,000 max) for large files
- Automatic conversion of matrices and lists to data frames
