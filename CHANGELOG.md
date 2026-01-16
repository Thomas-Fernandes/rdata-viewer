# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
