# How people use R data files

Measured on 31 December 2026, to decide what to build first.

## What the files contain

241 real R data files, one per public GitHub repository, read without R. They hold 265 objects:

| Object | Share |
|---|---|
| Data frames, including tibbles, data.tables and `sf` | 48% |
| Lists | 17% |
| Vectors | 13% |
| Matrices | 7% |
| Everything else: Seurat, sparse matrices, spatial data, models, networks | 15% |

- **Half of the objects are not data frames.** 0.1.1 cannot show most of them.
- **A third of the files use bzip2 or xz**, not gzip.
- 23% of data frames have factors, 12% have row names, 6% have dates.
- One column in five carries `haven` labels, which come from survey software.
- A typical data frame is small: 312 rows by 8 columns. One in ten has more than 27,000 rows.

## How big they are

| Source | Median | Large files |
|---|---|---|
| GitHub, 338 repositories | 0.04 MB | 10% above 15 MB |
| Zenodo, 100 of the most viewed records, largest R file of each | 113 MB | 26% above 1 GB |

Files kept next to code are tiny. Files shared as research data are huge.

## Who they are

- **Everyday analysts.** The most downloaded packages are the tidyverse: `ggplot2` 1.8 million downloads a month, `dplyr` 1.4, `tibble` 1.3, then `shiny` 0.8, `data.table` 0.7, `lme4` 0.5, `haven` 0.4, `sf` 0.3.
- **Biologists.** About half of the Zenodo records above. `Seurat` has only 56,000 downloads a month, but its files are among the most shared and the hardest to open.
- **Ecology and environment.** About a quarter of the same records.
- **VS Code users.** The R extension has 3.6 million installs there. This viewer has about 1,000.

## What this changes

1. Lists, vectors and matrices are part of 1.0, not extras.
2. All compressions from the first release of the engine.
3. Show the structure first and load large vectors on demand. Most shared files cannot simply be loaded whole.
4. Everyday tables come before Seurat. Seurat comes first among dedicated views.
5. Some `.rds` files are not R files (AWS or Microsoft reports). Say so instead of failing.

## Limits

Public files only: companies, hospitals and pharma do not publish theirs. The GitHub sample favours small files, as files above 8 MB were measured but not opened. The Zenodo topics were sorted by keywords. We found no recent, reliable survey of R users by industry.
