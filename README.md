<p align="center">
  <img src="icon.png" alt="RData Viewer" width="128" height="128">
</p>

# RData Viewer

Open R data files (`.rds`, `.RData`, `.rda`) as tables in VS Code. No R needed, and your data never leaves your machine.

![A data frame opened in VS Code, with row names, dates and factor labels](docs/images/viewer.png)

- Values as R prints them: factor labels, dates, row names, 64-bit integers
- Sort and filter
- Several objects in one file: pick one in the toolbar

If a file opens as text, right-click it and choose **Open with RData Viewer**.

## Limits

- Data frames, matrices and lists of equal-length columns only, first 100,000 rows
- `NA`, `NaN` and infinite numbers all show as `-`
- Types defined by a package, such as `haven` labels, may show their stored codes
- Needs an internet connection to download [webR](https://webr.r-wasm.org/) and [Perspective](https://perspective.finos.org/), never to send your files

## License

[MIT](LICENSE)
