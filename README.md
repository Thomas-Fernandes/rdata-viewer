<p align="center">
  <img src="icon.png" alt="RData Viewer" width="128" height="128">
</p>

# RData Viewer

Open R data files (`.rds`, `.RData`, `.rda`) as interactive tables in VS Code. No R installation required, and your data never leaves your machine.

![A data frame opened in VS Code, with row names, dates and factor labels](docs/images/viewer.png)

## Features

- **View RDS files**: Open `.rds` files containing R data frames
- **View RData files**: Open `.RData` and `.rda` files with multiple objects and switch between them
- **Values as R prints them**: Factor labels, dates, date-times with their time zone, row names, 64-bit integers
- **Interactive grid**: Powered by [Perspective.js](https://perspective.finos.org/) - sort, filter, and explore your data
- **No R installation required**: Uses [webR](https://webr.r-wasm.org/) (WebAssembly) to read R data files
- **Theme support**: Glassmorphism UI that adapts to your VS Code theme

## Usage

1. Open any `.rds`, `.RData` or `.rda` file
2. The data will load automatically in an interactive grid

**If you have the R extension installed**, VS Code may open RData files as text first. In that case:
- Click the **table icon** in the editor title bar, or
- Right-click the file in Explorer → **Open with RData Viewer**

## Supported Data Types

- Data frames (displayed as interactive grid)
- Tibbles, data.tables and other data frame subclasses
- Matrices, contingency tables, and lists of equal-length columns

For `.RData` and `.rda` files with multiple objects, use the dropdown in the toolbar to switch between them.

## Limitations

- Only the first 100,000 rows are shown
- Vectors, models and lists that do not form a table cannot be displayed yet
- `NA`, `NaN` and infinite numbers all appear as `-`
- Columns of a type defined by a package may show what is stored instead of what the package prints, such as the codes of `haven` labels
- Opening a file may take a few seconds while webR initializes

## Requirements

- VS Code 1.85.0 or higher
- Internet connection, to download webR and Perspective.js (the viewer code only: your files are read locally)

## License

MIT
