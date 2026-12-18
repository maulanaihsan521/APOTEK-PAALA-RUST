# Research: reports & files (initial notes, 2026-12-17)
Sources: https://docs.rs/printpdf , https://docs.rs/rust_xlsxwriter , https://docs.rs/calamine
- ReportLab PDF bytes cannot be reproduced by Rust writers; ADR-006 content-equivalence applies.
- XLSX: rust_xlsxwriter writes; calamine reads xlsx/xls. Legacy .xls import is read-only via calamine where supported.
- ZIP reading: zip crate; DBF: hand-parse dBase III like the original reader (already partially ported: parse_qty gate-passed, bench 3.2x).
Traps: fonts/utf8 in PDFs; openpyxl styling from user uploads is not preserved by calamine reads (values only needed by importer).
Fit: partial (by ADR-006).
