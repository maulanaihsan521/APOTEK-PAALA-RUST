use axum::http::{HeaderValue, header};
use axum::response::{IntoResponse, Response};
use serde_json::Value;

pub fn safe_name(name: &str) -> String {
    let mapped: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    mapped.trim_matches('_').to_string()
}

fn timestamp() -> String {
    chrono::Utc::now()
        .naive_utc()
        .format("%Y%m%d_%H%M")
        .to_string()
}

pub fn value_to_csv_string(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::Bool(b) => {
            if *b {
                "True".to_string()
            } else {
                "False".to_string()
            }
        }
        Value::Number(n) => n.to_string(),
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn csv_escape(s: &str) -> String {
    if s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

pub fn attachment(filename: &str) -> HeaderValue {
    HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

pub fn csv_response(headers: &[String], rows: &[Vec<Value>], filename: &str) -> Response {
    let mut out = String::from("\u{feff}");
    out.push_str(
        &headers
            .iter()
            .map(|h| csv_escape(h))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in rows {
        let cells: Vec<String> = row
            .iter()
            .map(|v| csv_escape(&value_to_csv_string(v)))
            .collect();
        out.push_str(&cells.join(","));
        out.push('\n');
    }
    let name = format!("{}_{}.csv", safe_name(filename), timestamp());
    let mut resp = axum::body::Body::from(out.into_bytes()).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    resp.headers_mut()
        .insert(header::CONTENT_DISPOSITION, attachment(&name));
    resp
}

fn meta_text(meta: &[(String, String)]) -> String {
    meta.iter()
        .map(|(k, v)| format!("{k}: {v}"))
        .collect::<Vec<_>>()
        .join("  |  ")
}

pub fn excel_response(
    headers: &[String],
    rows: &[Vec<Value>],
    filename: &str,
    title: &str,
    meta: &[(String, String)],
) -> Response {
    use rust_xlsxwriter::{Format, Workbook, Worksheet, XlsxAlign, XlsxBorder, XlsxColor};
    let mut workbook = Workbook::new();
    let sheet: &mut Worksheet = workbook.add_worksheet();
    let _ = sheet.set_name("Laporan");
    let total_cols = headers.len().max(1) as u16;
    let last_col = total_cols - 1;
    let title_fmt = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(15)
        .set_bold()
        .set_font_color(XlsxColor::RGB(0x087F6B))
        .set_align(XlsxAlign::VerticalCenter);
    let _ = sheet.write_string(0, 0, &format!("Apotek Pahala - {title}"), &title_fmt);
    let _ = sheet.set_row_height(0, 28.0);
    let sub_fmt = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(9)
        .set_font_color(XlsxColor::RGB(0x718096));
    let _ = sheet.write_string(
        1,
        0,
        &format!("Pharmacy Intelligence | {}", meta_text(meta)),
        &sub_fmt,
    );
    let gen_fmt = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(8)
        .set_italic()
        .set_font_color(XlsxColor::RGB(0x718096));
    let now_local = chrono::Utc::now().naive_utc();
    let _ = sheet.write_string(
        2,
        0,
        &format!(
            "Dibuat {} - Versi 1.0.0",
            now_local.format("%d %B %Y %H:%M")
        ),
        &gen_fmt,
    );
    let header_fmt = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(9)
        .set_bold()
        .set_font_color(XlsxColor::RGB(0xFFFFFF))
        .set_background_color(XlsxColor::RGB(0x087F6B))
        .set_text_wrap()
        .set_align(XlsxAlign::VerticalCenter)
        .set_border_bottom(XlsxBorder::Thin);
    for (i, h) in headers.iter().enumerate() {
        let _ = sheet.write_string(4, i as u16, h, &header_fmt);
    }
    let _ = sheet.set_row_height(4, 26.0);
    let cell_fmt = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(9)
        .set_font_color(XlsxColor::RGB(0x18343D))
        .set_border_bottom(XlsxBorder::Thin);
    let alt_fmt = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(9)
        .set_font_color(XlsxColor::RGB(0x18343D))
        .set_border_bottom(XlsxBorder::Thin)
        .set_background_color(XlsxColor::RGB(0xF5F8FA));
    for (r, row) in rows.iter().enumerate() {
        let excel_row = (5 + r) as u32;
        let fmt = if excel_row % 2 == 0 {
            &alt_fmt
        } else {
            &cell_fmt
        };
        for (c, v) in row.iter().enumerate() {
            let col = c as u16;
            match v {
                Value::Number(n) => {
                    if let Some(f) = n.as_f64() {
                        let _ = sheet.write_number(excel_row, col, f, fmt);
                    }
                }
                Value::Bool(b) => {
                    let _ = sheet.write_boolean(excel_row, col, *b, fmt);
                }
                Value::String(s) => {
                    let _ = sheet.write_string(excel_row, col, s, fmt);
                }
                Value::Null => {
                    let _ = sheet.write_blank(excel_row, col, fmt);
                }
                other => {
                    let _ = sheet.write_string(excel_row, col, &other.to_string(), fmt);
                }
            }
        }
    }
    for (i, h) in headers.iter().enumerate() {
        let mut widest = h.chars().count();
        for row in rows.iter().take(200) {
            if let Some(v) = row.get(i) {
                let s = match v {
                    Value::Bool(b) => if *b { "True" } else { "False" }.to_string(),
                    Value::Null => "None".to_string(),
                    other => value_to_csv_string(other),
                };
                widest = widest.max(s.chars().count());
            }
        }
        let width = ((widest + 2).max(12)).min(42) as f64;
        let _ = sheet.set_column_width(i as u16, width);
    }
    let _ = last_col;
    let info: &mut Worksheet = workbook.add_worksheet();
    let _ = info.set_name("Informasi");
    let info_title = Format::new()
        .set_font_name("Segoe UI")
        .set_font_size(13)
        .set_bold()
        .set_font_color(XlsxColor::RGB(0x087F6B));
    let _ = info.write_string(0, 0, "Informasi Dokumen", &info_title);
    let bold = Format::new().set_font_name("Segoe UI").set_bold();
    let plain = Format::new().set_font_name("Segoe UI");
    let info_rows: [(&str, String); 6] = [
        ("Nama aplikasi", "Apotek Pahala".to_string()),
        ("Subjudul", "Pharmacy Intelligence".to_string()),
        ("Jenis laporan", title.to_string()),
        ("Dibuat", now_local.format("%d %B %Y %H:%M").to_string()),
        ("Versi aplikasi", "1.0.0".to_string()),
        ("Catatan data", "Permintaan historis berasal dari transaksi penjualan harian aktual Apotek Pahala (kasir), diagregasi per pekan Senin untuk pemodelan. Stok awal berasal dari opname terakhir.".to_string()),
    ];
    for (idx, (k, v)) in info_rows.iter().enumerate() {
        let r = (idx + 2) as u32;
        let _ = info.write_string(r, 0, k, &bold);
        let _ = info.write_string(r, 1, v, &plain);
    }
    let _ = info.set_column_width(0, 22.0);
    let _ = info.set_column_width(1, 80.0);
    let bytes = workbook.save_to_buffer().unwrap_or_default();
    let name = format!("{}_{}.xlsx", safe_name(filename), timestamp());
    let mut resp = axum::body::Body::from(bytes).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    );
    resp.headers_mut()
        .insert(header::CONTENT_DISPOSITION, attachment(&name));
    resp
}

fn pdf_escape(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars() {
        let cp = ch as u32;
        if cp > 255 {
            out.push('?');
        } else if ch == '(' || ch == ')' || ch == '\\' {
            out.push('\\');
            out.push(ch);
        } else if !(32..127).contains(&cp) {
            out.push_str(&format!("\\{:03o}", cp));
        } else {
            out.push(ch);
        }
    }
    out
}

fn wrap_text(text: &str, max_chars: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if cur.chars().count() + word.chars().count() + 1 > max_chars && !cur.is_empty() {
            lines.push(cur.clone());
            cur.clear();
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn truncate(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        s.chars().take(max_chars).collect()
    }
}

pub fn pdf_response(
    title: &str,
    meta: &[(String, String)],
    summary: &[(String, String)],
    table_headers: &[String],
    table_rows: &[Vec<Value>],
    filename: &str,
    chart: &[(String, f64)],
    notes: Option<&str>,
    landscape: bool,
) -> Response {
    let (page_w, page_h): (f64, f64) = if landscape {
        (841.89, 595.27)
    } else {
        (595.27, 841.89)
    };
    let margin = 45.35_f64;
    let text_w = page_w - 2.0 * margin;
    let primary = "0.031 0.498 0.420";
    let secondary = "0.043 0.373 0.322";
    let muted = "0.443 0.502 0.588";
    let text_col = "0.094 0.204 0.239";
    let accent = "0.125 0.710 0.541";
    let mut pages_ops: Vec<String> = Vec::new();
    let mut ops = String::new();
    let mut y = page_h - 39.7;
    let mut page_no = 1usize;
    let footer = |ops: &mut String, page_no: usize| {
        ops.push_str(&format!("BT /F1 7.5 Tf {muted} rg {:.2} 25.5 Td (Apotek Pahala - Pharmacy Intelligence  |  Data aktual Apotek Pahala) Tj ET\n", margin));
        ops.push_str(&format!(
            "BT /F1 7.5 Tf {muted} rg {:.2} 25.5 Td (Halaman {page_no}) Tj ET\n",
            page_w - margin - 52.0
        ));
    };
    ops.push_str(&format!(
        "BT /F2 17 Tf {secondary} rg {margin:.2} {y:.2} Td (Apotek Pahala) Tj ET\n"
    ));
    y -= 13.0;
    ops.push_str(&format!(
        "BT /F1 8 Tf {muted} rg {margin:.2} {y:.2} Td (Pharmacy Intelligence) Tj ET\n"
    ));
    y -= 11.0;
    ops.push_str(&format!("BT /F1 8 Tf {muted} rg {margin:.2} {y:.2} Td (Solusi Analitik untuk Persediaan Obat yang Lebih Tepat) Tj ET\n"));
    y -= 8.0;
    ops.push_str(&format!(
        "{primary} rg {margin:.2} {y:.2} {:.2} 1 re f\n",
        text_w
    ));
    y -= 22.0;
    for line in wrap_text(title, 62) {
        ops.push_str(&format!(
            "BT /F2 19 Tf {primary} rg {margin:.2} {y:.2} Td ({}) Tj ET\n",
            pdf_escape(&line)
        ));
        y -= 24.0;
    }
    let periode = meta
        .iter()
        .find(|(k, _)| k == "Periode")
        .map(|(_, v)| v.clone());
    let mut meta_line = String::new();
    if let Some(p) = &periode {
        meta_line = format!("Periode: {p}");
        let extra: Vec<String> = meta
            .iter()
            .filter(|(k, _)| k != "Periode")
            .map(|(k, v)| format!("{k}: {v}"))
            .collect();
        if !extra.is_empty() {
            meta_line.push_str(&format!("  |  {}", extra.join("  |  ")));
        }
    }
    if !meta_line.is_empty() {
        for line in wrap_text(&meta_line, 105) {
            ops.push_str(&format!(
                "BT /F1 8 Tf {muted} rg {margin:.2} {y:.2} Td ({}) Tj ET\n",
                pdf_escape(&line)
            ));
            y -= 11.0;
        }
    }
    let dibuat = chrono::Utc::now()
        .naive_utc()
        .format("Dibuat: %d %B %Y %H:%M  |  Versi aplikasi 1.0.0")
        .to_string();
    ops.push_str(&format!(
        "BT /F1 8 Tf {muted} rg {margin:.2} {y:.2} Td ({}) Tj ET\n",
        pdf_escape(&dibuat)
    ));
    y -= 18.0;
    if !summary.is_empty() {
        for (k, v) in summary {
            ops.push_str(&format!(
                "0.961 0.980 0.984 rg {margin:.2} {:.2} {:.2} 18 re f\n",
                y - 4.0,
                text_w
            ));
            ops.push_str(&format!(
                "0.882 1 w 0.886 0.914 0.933 RG {margin:.2} {:.2} {:.2} 18 re S\n",
                y - 4.0,
                text_w
            ));
            ops.push_str(&format!(
                "BT /F2 9 Tf {text_col} rg {:.2} {:.2} Td ({}) Tj ET\n",
                margin + 4.0,
                y,
                pdf_escape(k)
            ));
            ops.push_str(&format!(
                "BT /F1 9 Tf {text_col} rg {:.2} {:.2} Td ({}) Tj ET\n",
                margin + 170.0,
                y,
                pdf_escape(&truncate(v, 72))
            ));
            y -= 18.0;
        }
        y -= 10.0;
    }
    if !chart.is_empty() && chart.iter().any(|c| c.1 > 0.0) {
        let chart_h = 110.0_f64;
        let base_y = y - chart_h;
        let max_v = chart.iter().map(|c| c.1).fold(0.0f64, f64::max).max(1.0);
        let slot = text_w / chart.len().max(1) as f64;
        let bar_w = (slot * 0.7).max(4.0);
        ops.push_str(&format!(
            "0.882 1 w 0.886 0.914 0.933 RG {margin:.2} {base_y:.2} m {margin:.2} {y:.2} l S\n"
        ));
        for (i, (label, val)) in chart.iter().enumerate() {
            let h = (val / max_v) * (chart_h - 16.0);
            let x = margin + i as f64 * slot + (slot - bar_w) / 2.0;
            ops.push_str(&format!(
                "{accent} rg {x:.2} {base_y:.2} {bar_w:.2} {h:.2} re f\n"
            ));
            ops.push_str(&format!(
                "BT /F1 7 Tf {muted} rg {:.2} {:.2} Td ({}) Tj ET\n",
                x,
                base_y - 10.0,
                pdf_escape(&truncate(label, 10))
            ));
        }
        y = base_y - 22.0;
    }
    let ncols = table_headers.len().max(1);
    let col_w = text_w / ncols as f64;
    let max_chars = (col_w / 4.1).max(6.0) as usize;
    let draw_header = |ops: &mut String, y: &mut f64| {
        ops.push_str(&format!(
            "{primary} rg {margin:.2} {:.2} {text_w:.2} 16 re f\n",
            *y - 4.0
        ));
        for (i, h) in table_headers.iter().enumerate() {
            let x = margin + i as f64 * col_w + 4.0;
            ops.push_str(&format!(
                "BT /F2 7.5 Tf 1 1 1 rg {x:.2} {:.2} Td ({}) Tj ET\n",
                *y,
                pdf_escape(&truncate(h, max_chars))
            ));
        }
        *y -= 20.0;
    };
    if !table_headers.is_empty() {
        draw_header(&mut ops, &mut y);
        for (ri, row) in table_rows.iter().enumerate() {
            if y < 60.0 {
                footer(&mut ops, page_no);
                pages_ops.push(std::mem::take(&mut ops));
                page_no += 1;
                y = page_h - 39.7;
                draw_header(&mut ops, &mut y);
            }
            if ri % 2 == 1 {
                ops.push_str(&format!(
                    "0.976 0.984 0.988 rg {margin:.2} {:.2} {text_w:.2} 14 re f\n",
                    y - 4.0
                ));
            }
            for i in 0..ncols {
                let cell = row
                    .get(i)
                    .map(|v| value_to_csv_string(v))
                    .unwrap_or_default();
                let x = margin + i as f64 * col_w + 4.0;
                ops.push_str(&format!(
                    "BT /F1 7.5 Tf {text_col} rg {x:.2} {y:.2} Td ({}) Tj ET\n",
                    pdf_escape(&truncate(&cell, max_chars))
                ));
            }
            y -= 14.0;
        }
    }
    if let Some(note) = notes {
        if !note.is_empty() {
            y -= 8.0;
            let lines = wrap_text(note, 100);
            let box_h = (lines.len() as f64) * 11.0 + 12.0;
            if y - box_h < 45.0 {
                footer(&mut ops, page_no);
                pages_ops.push(std::mem::take(&mut ops));
                page_no += 1;
                y = page_h - 39.7;
            }
            ops.push_str(&format!(
                "0.937 0.976 0.961 rg {margin:.2} {:.2} {text_w:.2} {box_h:.2} re f\n",
                y - box_h + 10.0
            ));
            ops.push_str(&format!(
                "0.5 w 0.749 0.910 0.847 RG {margin:.2} {:.2} {text_w:.2} {box_h:.2} re S\n",
                y - box_h + 10.0
            ));
            y -= 4.0;
            for line in &lines {
                ops.push_str(&format!(
                    "BT /F1 8 Tf {muted} rg {:.2} {:.2} Td ({}) Tj ET\n",
                    margin + 6.0,
                    y,
                    pdf_escape(line)
                ));
                y -= 11.0;
            }
        }
    }
    footer(&mut ops, page_no);
    pages_ops.push(ops);
    let n_pages = pages_ops.len();
    let mut objects: Vec<Vec<u8>> = Vec::new();
    let kids: Vec<String> = (0..n_pages).map(|i| format!("{} 0 R", 5 + i * 2)).collect();
    objects.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    objects.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            n_pages
        )
        .into_bytes(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    objects.push(
        b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica-Bold /Encoding /WinAnsiEncoding >>"
            .to_vec(),
    );
    for (i, content) in pages_ops.iter().enumerate() {
        let page_obj = 5 + i * 2;
        let content_obj = page_obj + 1;
        objects.push(
            format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_w:.2} {page_h:.2}] /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> /Contents {content_obj} 0 R >>")
                .into_bytes(),
        );
        let mut stream = Vec::new();
        stream.extend_from_slice(b"<< /Length ");
        stream.extend_from_slice(content.len().to_string().as_bytes());
        stream.extend_from_slice(b" >>\nstream\n");
        stream.extend_from_slice(content.as_bytes());
        stream.extend_from_slice(b"\nendstream");
        objects.push(stream);
    }
    let info_obj = objects.len() + 1;
    objects.push(
        format!(
            "<< /Title ({}) /Author (Apotek Pahala) /Subject ({}) >>",
            pdf_escape(&format!("Apotek Pahala - {title}")),
            pdf_escape(title)
        )
        .into_bytes(),
    );
    let mut pdf: Vec<u8> = Vec::new();
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let mut offsets: Vec<usize> = Vec::new();
    for (i, obj) in objects.iter().enumerate() {
        offsets.push(pdf.len());
        pdf.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        pdf.extend_from_slice(obj);
        pdf.extend_from_slice(b"\nendobj\n");
    }
    let xref_pos = pdf.len();
    pdf.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
    pdf.extend_from_slice(b"0000000000 65535 f \n");
    for off in &offsets {
        pdf.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info {} 0 R >>\nstartxref\n{}\n%%EOF\n",
            objects.len() + 1,
            info_obj,
            xref_pos
        )
        .as_bytes(),
    );
    let _ = page_no;
    let name = format!("{}_{}.pdf", safe_name(filename), timestamp());
    let mut resp = axum::body::Body::from(pdf).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/pdf"),
    );
    resp.headers_mut()
        .insert(header::CONTENT_DISPOSITION, attachment(&name));
    resp
}

pub(crate) fn csv_escape_pub(s: &str) -> String {
    csv_escape(s)
}
