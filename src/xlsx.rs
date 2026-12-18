// Pure-Rust, zero-dependency OOXML (.xlsx) generator for DedupPrint.
// Produces genuine Microsoft Excel workbooks with UTF-8 Arabic/English support,
// RTL sheet views, colors, borders, auto-sized columns, AutoFilter, and live formulas.

use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Minimal PKZIP (STORE method 0) + IEEE 802.3 CRC-32 writer
// ---------------------------------------------------------------------------
fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

struct ZipBuilder {
    buf: Vec<u8>,
    entries: Vec<(Vec<u8>, u32, u32, u32)>, // (name, crc, size, local_offset)
}

impl ZipBuilder {
    fn new() -> Self {
        Self { buf: Vec::with_capacity(32_768), entries: Vec::new() }
    }

    fn add_file(&mut self, name: &str, data: &[u8]) {
        let offset = self.buf.len() as u32;
        let name_b = name.as_bytes();
        let crc = crc32(data);
        let size = data.len() as u32;

        // Local file header
        self.buf.extend_from_slice(&0x0403_4B50u32.to_le_bytes());
        self.buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
        self.buf.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
        self.buf.extend_from_slice(&0u16.to_le_bytes()); // method: STORE
        self.buf.extend_from_slice(&0u16.to_le_bytes()); // mod time
        self.buf.extend_from_slice(&0x5821u16.to_le_bytes()); // mod date
        self.buf.extend_from_slice(&crc.to_le_bytes());
        self.buf.extend_from_slice(&size.to_le_bytes());
        self.buf.extend_from_slice(&size.to_le_bytes());
        self.buf.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes()); // extra len
        self.buf.extend_from_slice(name_b);
        self.buf.extend_from_slice(data);

        self.entries.push((name_b.to_vec(), crc, size, offset));
    }

    fn finish(mut self) -> Vec<u8> {
        let cd_offset = self.buf.len() as u32;
        for (name_b, crc, size, local_off) in &self.entries {
            self.buf.extend_from_slice(&0x0201_4B50u32.to_le_bytes());
            self.buf.extend_from_slice(&20u16.to_le_bytes()); // version made by
            self.buf.extend_from_slice(&20u16.to_le_bytes()); // version needed
            self.buf.extend_from_slice(&0x0800u16.to_le_bytes()); // UTF-8 flag
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // STORE
            self.buf.extend_from_slice(&0u16.to_le_bytes());
            self.buf.extend_from_slice(&0x5821u16.to_le_bytes());
            self.buf.extend_from_slice(&crc.to_le_bytes());
            self.buf.extend_from_slice(&size.to_le_bytes());
            self.buf.extend_from_slice(&size.to_le_bytes());
            self.buf.extend_from_slice(&(name_b.len() as u16).to_le_bytes());
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // extra
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // comment
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // disk start
            self.buf.extend_from_slice(&0u16.to_le_bytes()); // internal attr
            self.buf.extend_from_slice(&0u32.to_le_bytes()); // external attr
            self.buf.extend_from_slice(&local_off.to_le_bytes());
            self.buf.extend_from_slice(name_b);
        }
        let cd_size = (self.buf.len() as u32) - cd_offset;
        let count = self.entries.len() as u16;

        // End of central directory
        self.buf.extend_from_slice(&0x0605_4B50u32.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf.extend_from_slice(&count.to_le_bytes());
        self.buf.extend_from_slice(&count.to_le_bytes());
        self.buf.extend_from_slice(&cd_size.to_le_bytes());
        self.buf.extend_from_slice(&cd_offset.to_le_bytes());
        self.buf.extend_from_slice(&0u16.to_le_bytes());
        self.buf
    }
}

// ---------------------------------------------------------------------------
// XML Helpers
// ---------------------------------------------------------------------------
fn xml_esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(ch),
            c if (c as u32) < 0x20 => {} // strip invalid XML 1.0 control chars
            c => out.push(c),
        }
    }
    out
}

fn col_letter(col_idx: usize) -> String {
    let mut n = col_idx + 1;
    let mut s = String::new();
    while n > 0 {
        let rem = (n - 1) % 26;
        s.insert(0, (b'A' + rem as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

fn cell_str(col: usize, row: usize, style: u32, val: &str) -> String {
    let r = format!("{}{}", col_letter(col), row);
    format!("<c r=\"{}\" t=\"inlineStr\" s=\"{}\"><is><t xml:space=\"preserve\">{}</t></is></c>", r, style, xml_esc(val))
}

fn cell_num(col: usize, row: usize, style: u32, val: f64) -> String {
    let r = format!("{}{}", col_letter(col), row);
    if val.is_finite() {
        format!("<c r=\"{}\" s=\"{}\"><v>{:.4}</v></c>", r, style, val)
    } else {
        format!("<c r=\"{}\" s=\"{}\"><v>0</v></c>", r, style)
    }
}

fn cell_int(col: usize, row: usize, style: u32, val: u64) -> String {
    let r = format!("{}{}", col_letter(col), row);
    format!("<c r=\"{}\" s=\"{}\"><v>{}</v></c>", r, style, val)
}

fn cell_formula_int(col: usize, row: usize, style: u32, formula: &str, cached: usize) -> String {
    let r = format!("{}{}", col_letter(col), row);
    format!("<c r=\"{}\" s=\"{}\"><f>{}</f><v>{}</v></c>", r, style, xml_esc(formula), cached)
}

fn cell_dyn_array(col: usize, row: usize, style: u32, formula: &str) -> String {
    let r = format!("{}{}", col_letter(col), row);
    format!("<c r=\"{}\" s=\"{}\" cm=\"1\"><f t=\"array\" ref=\"{}\">{}</f></c>", r, style, r, xml_esc(formula))
}

fn metadata_xml() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<metadata xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:xda="http://schemas.microsoft.com/office/spreadsheetml/2017/dynamicarray"><metadataTypes count="1"><metadataType name="XLDAPR" minSupportedVersion="120000" copy="1" pasteAll="1" pasteValues="1" merge="1" splitFirst="1" rowColShift="1" clearFormats="1" clearComments="1" assign="1" coerce="1" cellMeta="1"/></metadataTypes><futureMetadata name="XLDAPR" count="1"><bk><extLst><ext uri="{bdbb8cdc-fa1e-496e-a857-3c3f30c029c3}"><xda:dynamicArrayProperties fDynamic="1" fCollapsed="0"/></ext></extLst></bk></futureMetadata><cellMetadata count="1"><bk><rc t="1" v="0"/></bk></cellMetadata></metadata>"#
}

// ---------------------------------------------------------------------------
// Shared OOXML Stylesheet (Executive Readable Palette)
// ---------------------------------------------------------------------------
fn styles_xml() -> &'static str {
r##"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <numFmts count="3">
    <numFmt numFmtId="164" formatCode="#,##0"/>
    <numFmt numFmtId="165" formatCode="#,##0.00"/>
    <numFmt numFmtId="166" formatCode="0.0&quot;%&quot;"/>
  </numFmts>
  <fonts count="9">
    <font><sz val="11"/><color rgb="FF1E293B"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><color rgb="FFFFFFFF"/><name val="Calibri"/></font>
    <font><b/><sz val="11.5"/><color rgb="FF0F172A"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><color rgb="FF166534"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><color rgb="FF075985"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><color rgb="FF991B1B"/><name val="Calibri"/></font>
    <font><b/><sz val="11"/><color rgb="FF92400E"/><name val="Calibri"/></font>
    <font><sz val="10.5"/><color rgb="FF334155"/><name val="Calibri"/></font>
    <font><b/><sz val="13"/><color rgb="FF1E3A5F"/><name val="Calibri"/></font>
  </fonts>
  <fills count="13">
    <fill><patternFill patternType="none"/></fill>
    <fill><patternFill patternType="gray125"/></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FF1E3A5F"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFDBEAFE"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFFFFFF"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF8FAFC"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFDCFCE7"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFE0F2FE"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFEE2E2"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFEF3C7"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFF1F5F9"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFFEF9C3"/></patternFill></fill>
    <fill><patternFill patternType="solid"><fgColor rgb="FFEFF6FF"/></patternFill></fill>
  </fills>
  <borders count="4">
    <border><left/><right/><top/><bottom/><diagonal/></border>
    <border>
      <left style="thin"><color rgb="FFCBD5E1"/></left>
      <right style="thin"><color rgb="FFCBD5E1"/></right>
      <top style="thin"><color rgb="FFCBD5E1"/></top>
      <bottom style="thin"><color rgb="FFCBD5E1"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left style="thin"><color rgb="FF94A3B8"/></left>
      <right style="thin"><color rgb="FF94A3B8"/></right>
      <top style="medium"><color rgb="FF1E3A5F"/></top>
      <bottom style="medium"><color rgb="FF1E3A5F"/></bottom>
      <diagonal/>
    </border>
    <border>
      <left style="medium"><color rgb="FF2563EB"/></left>
      <right style="medium"><color rgb="FF2563EB"/></right>
      <top style="medium"><color rgb="FF2563EB"/></top>
      <bottom style="medium"><color rgb="FF2563EB"/></bottom>
      <diagonal/>
    </border>
  </borders>
  <cellStyleXfs count="1">
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0"/>
  </cellStyleXfs>
  <cellXfs count="21">
    <!-- 0: Default -->
    <xf numFmtId="0" fontId="0" fillId="0" borderId="0" xfId="0"/>
    <!-- 1: Navy Header -->
    <xf numFmtId="0" fontId="1" fillId="2" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center" wrapText="1"/>
    </xf>
    <!-- 2: Grand Total Text -->
    <xf numFmtId="0" fontId="2" fillId="3" borderId="2" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center" wrapText="1"/>
    </xf>
    <!-- 3: Grand Total Money -->
    <xf numFmtId="165" fontId="2" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 4: Even Row Text (Center) -->
    <xf numFmtId="0" fontId="0" fillId="4" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center" wrapText="1"/>
    </xf>
    <!-- 5: Odd Zebra Row Text (Center) -->
    <xf numFmtId="0" fontId="0" fillId="5" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center" wrapText="1"/>
    </xf>
    <!-- 6: Even Row Money -->
    <xf numFmtId="165" fontId="0" fillId="4" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 7: Odd Row Money -->
    <xf numFmtId="165" fontId="0" fillId="5" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 8: Status Printed / Saved Highlight (Emerald) -->
    <xf numFmtId="0" fontId="3" fillId="6" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 9: Status Success / Source Badge (Sky) -->
    <xf numFmtId="0" fontId="4" fillId="7" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 10: Status Blocked (Amber) -->
    <xf numFmtId="0" fontId="6" fillId="9" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 11: Status Alert (Rose) -->
    <xf numFmtId="0" fontId="5" fillId="8" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 12: Status Info (Slate) -->
    <xf numFmtId="0" fontId="7" fillId="10" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 13: Search Input Box (Lemon + Blue Border) -->
    <xf numFmtId="0" fontId="2" fillId="11" borderId="3" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 14: Report Banner Title -->
    <xf numFmtId="0" fontId="8" fillId="12" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 15: Even Row Integer -->
    <xf numFmtId="164" fontId="0" fillId="4" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 16: Odd Row Integer -->
    <xf numFmtId="164" fontId="0" fillId="5" borderId="1" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 17: Grand Total Integer -->
    <xf numFmtId="164" fontId="2" fillId="3" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 18: Grand Total Saved Money (Emerald Bold) -->
    <xf numFmtId="165" fontId="3" fillId="6" borderId="2" xfId="0" applyNumberFormat="1" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment horizontal="center" vertical="center"/>
    </xf>
    <!-- 19: Even Row Message (Wrap, General align for RTL/LTR natural flow) -->
    <xf numFmtId="0" fontId="0" fillId="4" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment vertical="center" wrapText="1"/>
    </xf>
    <!-- 20: Odd Row Message (Wrap, General align for RTL/LTR natural flow) -->
    <xf numFmtId="0" fontId="0" fillId="5" borderId="1" xfId="0" applyFont="1" applyFill="1" applyBorder="1" applyAlignment="1">
      <alignment vertical="center" wrapText="1"/>
    </xf>
  </cellXfs>
</styleSheet>"##
}

fn package_workbook(sheets: Vec<(&str, String)>) -> Vec<u8> {
    let mut z = ZipBuilder::new();

    // [Content_Types].xml
    let mut ct = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
  <Default Extension="xml" ContentType="application/xml"/>
  <Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>
  <Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/>"#);
    for i in 0..sheets.len() {
        ct.push_str(&format!(
            "\n  <Override PartName=\"/xl/worksheets/sheet{}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/>",
            i + 1
        ));
    }
    ct.push_str("\n  <Override PartName=\"/xl/metadata.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheetMetadata+xml\"/>");
    ct.push_str("\n</Types>");
    z.add_file("[Content_Types].xml", ct.as_bytes());

    // _rels/.rels
    let root_rels = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/>
</Relationships>"#;
    z.add_file("_rels/.rels", root_rels.as_bytes());

    // xl/workbook.xml & xl/_rels/workbook.xml.rels
    let mut wb = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships">
  <sheets>"#);
    let mut wb_rels = String::from(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#);

    for (i, (name, xml)) in sheets.iter().enumerate() {
        let idx = i + 1;
        wb.push_str(&format!(
            "\n    <sheet name=\"{}\" sheetId=\"{}\" r:id=\"rId{}\"/>",
            xml_esc(name), idx, idx
        ));
        wb_rels.push_str(&format!(
            "\n  <Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet{}.xml\"/>",
            idx, idx
        ));
        z.add_file(&format!("xl/worksheets/sheet{}.xml", idx), xml.as_bytes());
    }
    let style_rid = sheets.len() + 1;
    let meta_rid = sheets.len() + 2;
    wb.push_str("\n  </sheets>\n</workbook>");
    wb_rels.push_str(&format!(
        "\n  <Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/>",
        style_rid
    ));
    wb_rels.push_str(&format!(
        "\n  <Relationship Id=\"rId{}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/sheetMetadata\" Target=\"metadata.xml\"/>\n</Relationships>",
        meta_rid
    ));

    z.add_file("xl/workbook.xml", wb.as_bytes());
    z.add_file("xl/_rels/workbook.xml.rels", wb_rels.as_bytes());
    z.add_file("xl/styles.xml", styles_xml().as_bytes());
    z.add_file("xl/metadata.xml", metadata_xml().as_bytes());

    z.finish()
}

fn cols_xml(widths: &[f64]) -> String {
    let mut out = String::from("<cols>");
    for (i, &w) in widths.iter().enumerate() {
        out.push_str(&format!("<col min=\"{}\" max=\"{}\" width=\"{:.1}\" customWidth=\"1\"/>", i + 1, i + 1, w));
    }
    out.push_str("</cols>");
    out
}

fn sheet_wrapper(rtl: bool, selected: bool, freeze_row: usize, widths: &[f64], body: &str, autofilter: Option<&str>, merges: &[&str]) -> String {
    let rtl_v = if rtl { "1" } else { "0" };
    let sel_v = if selected { " tabSelected=\"1\"" } else { "" };
    let pane = if freeze_row > 0 {
        format!("<pane ySplit=\"{}\" topLeftCell=\"A{}\" activePane=\"bottomLeft\" state=\"frozen\"/>", freeze_row, freeze_row + 1)
    } else {
        String::new()
    };
    let af = autofilter.map(|r| format!("<autoFilter ref=\"{}\"/>", r)).unwrap_or_default();
    let mc = if merges.is_empty() {
        String::new()
    } else {
        let mut m = format!("<mergeCells count=\"{}\">", merges.len());
        for rng in merges {
            m.push_str(&format!("<mergeCell ref=\"{}\"/>", rng));
        }
        m.push_str("</mergeCells>");
        m
    };
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetViews><sheetView{} rightToLeft="{}" workbookViewId="0">{}</sheetView></sheetViews>
  <sheetFormatPr defaultRowHeight="22"/>
  {}
  <sheetData>{}</sheetData>
  {}
  {}
</worksheet>"#,
        sel_v, rtl_v, pane, cols_xml(widths), body, mc, af
    )
}

// ---------------------------------------------------------------------------
// 1. Analytics & Savings Multi-Sheet Workbook (.xlsx)
//    Sheet 1: Summary (Row 1 Headers, Row 2 Grand Total Spent+Saved, Row 3+ Per-Printer)
//    Sheet 2: Daily Breakdown (Date-by-Date rows inside selected range)
// ---------------------------------------------------------------------------
pub struct AnalyticsDayRow {
    pub date: String,
    pub gate_name: String,
    pub is_color: bool,
    pub printed: u64,
    pub blocked: u64,
    pub unit_cost: f64,
}

pub fn build_analytics_xlsx(
    en: bool,
    period_label: &str,
    currency: &str,
    day_rows: &[AnalyticsDayRow],
) -> Vec<u8> {
    let rtl = !en;

    // Aggregate per printer for Sheet 1
    let mut by_gate: BTreeMap<String, (bool, f64, u64, u64)> = BTreeMap::new();
    let mut tot_pr = 0u64;
    let mut tot_bl = 0u64;
    let mut tot_spent = 0.0f64;
    let mut tot_saved = 0.0f64;

    for r in day_rows {
        let e = by_gate.entry(r.gate_name.clone()).or_insert((r.is_color, r.unit_cost, 0, 0));
        e.0 = r.is_color;
        e.1 = r.unit_cost;
        e.2 = e.2.saturating_add(r.printed);
        e.3 = e.3.saturating_add(r.blocked);
        tot_pr = tot_pr.saturating_add(r.printed);
        tot_bl = tot_bl.saturating_add(r.blocked);
        tot_spent += (r.printed as f64) * r.unit_cost;
        tot_saved += (r.blocked as f64) * r.unit_cost;
    }

    // ---- Sheet 1: Summary ----
    let mut s1 = String::new();
    let headers1: [&str; 10] = if en {
        ["Period", "Printer / Gate", "Type", "Printed", "Blocked (Saved)", "Cost / Sheet", "Total Spent", "Total Saved", "Savings %", "Currency"]
    } else {
        ["الفترة", "البوابة / الطابعة", "النوع", "إجمالي المطبوع", "التكرارات المحظورة", "تكلفة الورقة", "إجمالي المصروف", "إجمالي التوفير", "نسبة التوفير", "العملة"]
    };
    s1.push_str("<row r=\"1\" ht=\"30\" customHeight=\"1\">");
    for (c, h) in headers1.iter().enumerate() {
        s1.push_str(&cell_str(c, 1, 1, h));
    }
    s1.push_str("</row>");

    // Row 2: Grand Total (Spent + Saved highlighted!)
    let tot_pct = if tot_pr + tot_bl > 0 {
        format!("{:.1}%", (tot_bl as f64) * 100.0 / ((tot_pr + tot_bl) as f64))
    } else {
        "0.0%".to_string()
    };
    let gt_label = if en { "GRAND TOTAL" } else { "الإجمالي العام" };
    s1.push_str("<row r=\"2\" ht=\"28\" customHeight=\"1\">");
    s1.push_str(&cell_str(0, 2, 2, period_label));
    s1.push_str(&cell_str(1, 2, 2, gt_label));
    s1.push_str(&cell_str(2, 2, 2, "—"));
    s1.push_str(&cell_int(3, 2, 17, tot_pr));
    s1.push_str(&cell_int(4, 2, 17, tot_bl));
    s1.push_str(&cell_str(5, 2, 2, "—"));
    s1.push_str(&cell_num(6, 2, 3, tot_spent));
    s1.push_str(&cell_num(7, 2, 18, tot_saved));
    s1.push_str(&cell_str(8, 2, 2, &tot_pct));
    s1.push_str(&cell_str(9, 2, 2, currency));
    s1.push_str("</row>");

    // Row 3+: Per-Printer rows
    let mut row_idx = 3usize;
    for (gate_name, (is_color, unit, pr, bl)) in &by_gate {
        let odd = row_idx % 2 == 1;
        let st_txt = if odd { 4 } else { 5 };
        let st_int = if odd { 15 } else { 16 };
        let st_mon = if odd { 6 } else { 7 };
        let st_type = if *is_color { 9 } else { 12 };
        let kind = if en {
            if *is_color { "Color" } else { "B&W" }
        } else if *is_color { "ألوان" } else { "أبيض وأسود" };
        let sp = (*pr as f64) * (*unit);
        let sv = (*bl as f64) * (*unit);
        let pct = if *pr + *bl > 0 {
            format!("{:.1}%", (*bl as f64) * 100.0 / ((*pr + *bl) as f64))
        } else {
            "0.0%".to_string()
        };
        s1.push_str(&format!("<row r=\"{}\" ht=\"24\" customHeight=\"1\">", row_idx));
        s1.push_str(&cell_str(0, row_idx, st_txt, period_label));
        s1.push_str(&cell_str(1, row_idx, st_txt, gate_name));
        s1.push_str(&cell_str(2, row_idx, st_type, kind));
        s1.push_str(&cell_int(3, row_idx, st_int, *pr));
        s1.push_str(&cell_int(4, row_idx, 8, *bl));
        s1.push_str(&cell_num(5, row_idx, st_mon, *unit));
        s1.push_str(&cell_num(6, row_idx, st_mon, sp));
        s1.push_str(&cell_num(7, row_idx, st_mon, sv));
        s1.push_str(&cell_str(8, row_idx, st_txt, &pct));
        s1.push_str(&cell_str(9, row_idx, st_txt, currency));
        s1.push_str("</row>");
        row_idx += 1;
    }
    let af1 = format!("A1:J{}", (row_idx - 1).max(2));
    let sheet1_xml = sheet_wrapper(
        rtl,
        true,
        1,
        &[24.0, 26.0, 15.0, 16.0, 18.0, 15.0, 17.0, 17.0, 15.0, 12.0],
        &s1,
        Some(&af1),
        &[],
    );

    // ---- Sheet 2: Daily Breakdown ----
    let mut s2 = String::new();
    let headers2: [&str; 9] = if en {
        ["Date", "Printer / Gate", "Type", "Printed", "Blocked (Saved)", "Cost / Sheet", "Spent", "Saved", "Currency"]
    } else {
        ["التاريخ", "البوابة / الطابعة", "النوع", "المطبوع", "المحظور (الموفّر)", "تكلفة الورقة", "المصروف", "التوفير", "العملة"]
    };
    s2.push_str("<row r=\"1\" ht=\"30\" customHeight=\"1\">");
    for (c, h) in headers2.iter().enumerate() {
        s2.push_str(&cell_str(c, 1, 1, h));
    }
    s2.push_str("</row>");

    let mut d_idx = 2usize;
    for r in day_rows {
        let odd = d_idx % 2 == 0;
        let st_txt = if odd { 4 } else { 5 };
        let st_int = if odd { 15 } else { 16 };
        let st_mon = if odd { 6 } else { 7 };
        let st_type = if r.is_color { 9 } else { 12 };
        let kind = if en {
            if r.is_color { "Color" } else { "B&W" }
        } else if r.is_color { "ألوان" } else { "أبيض وأسود" };
        let sp = (r.printed as f64) * r.unit_cost;
        let sv = (r.blocked as f64) * r.unit_cost;
        s2.push_str(&format!("<row r=\"{}\" ht=\"23\" customHeight=\"1\">", d_idx));
        s2.push_str(&cell_str(0, d_idx, st_txt, &r.date));
        s2.push_str(&cell_str(1, d_idx, st_txt, &r.gate_name));
        s2.push_str(&cell_str(2, d_idx, st_type, kind));
        s2.push_str(&cell_int(3, d_idx, st_int, r.printed));
        s2.push_str(&cell_int(4, d_idx, 8, r.blocked));
        s2.push_str(&cell_num(5, d_idx, st_mon, r.unit_cost));
        s2.push_str(&cell_num(6, d_idx, st_mon, sp));
        s2.push_str(&cell_num(7, d_idx, st_mon, sv));
        s2.push_str(&cell_str(8, d_idx, st_txt, currency));
        s2.push_str("</row>");
        d_idx += 1;
    }
    let af2 = format!("A1:I{}", (d_idx - 1).max(1));
    let sheet2_xml = sheet_wrapper(
        rtl,
        false,
        1,
        &[18.0, 26.0, 15.0, 14.0, 18.0, 15.0, 16.0, 16.0, 12.0],
        &s2,
        Some(&af2),
        &[],
    );

    let (n1, n2) = if en {
        ("Analytics Summary", "Daily Breakdown")
    } else {
        ("ملخص التحليلات", "التفصيل اليومي")
    };
    package_workbook(vec![(n1, sheet1_xml), (n2, sheet2_xml)])
}

// ---------------------------------------------------------------------------
// 2. Event Logs Multi-Sheet Workbook (.xlsx)
//    Sheet 1: Event Logs (Wide columns, color-coded status, AutoFilter, Freeze)
//    Sheet 2: Search & Classification (Live COUNTIF summary + Quick Search box)
// ---------------------------------------------------------------------------
pub struct LogXlsxRow {
    pub time: String,
    pub source: String,
    pub status: String,
    pub status_kind: u8, // 0=info, 1=printed, 2=success, 3=blocked, 4=alert
    pub message: String,
}

pub fn build_logs_xlsx(en: bool, rows: &[LogXlsxRow]) -> Vec<u8> {
    let rtl = !en;
    let (s1_name, s2_name) = if en {
        ("Event Logs", "Search & Filter")
    } else {
        ("سجل الأحداث", "بحث وتصنيف")
    };

    // ---- Sheet 1: Event Logs ----
    let mut s1 = String::new();
    let headers: [&str; 4] = if en {
        ["Timestamp", "Source", "Status", "Message"]
    } else {
        ["الوقت والتاريخ", "المصدر", "الحالة", "تفاصيل الحدث"]
    };
    s1.push_str("<row r=\"1\" ht=\"30\" customHeight=\"1\">");
    for (c, h) in headers.iter().enumerate() {
        s1.push_str(&cell_str(c, 1, 1, h));
    }
    s1.push_str("</row>");

    let mut row_idx = 2usize;
    for r in rows {
        let even = row_idx % 2 == 0;
        let st_txt = if even { 4 } else { 5 };
        let st_msg = if even { 19 } else { 20 };
        let st_badge = match r.status_kind {
            1 => 8,  // Printed (Emerald)
            2 => 9,  // Success (Sky)
            3 => 10, // Blocked (Amber)
            4 => 11, // Alert (Rose)
            _ => 12, // Info (Slate)
        };
        let ht = if r.message.chars().count() > 85 { 34 } else { 23 };
        s1.push_str(&format!("<row r=\"{}\" ht=\"{}\" customHeight=\"1\">", row_idx, ht));
        s1.push_str(&cell_str(0, row_idx, st_txt, &r.time));
        s1.push_str(&cell_str(1, row_idx, 9, &r.source));
        s1.push_str(&cell_str(2, row_idx, st_badge, &r.status));
        s1.push_str(&cell_str(3, row_idx, st_msg, &r.message));
        s1.push_str("</row>");
        row_idx += 1;
    }
    let last_row = (row_idx - 1).max(2);
    let af1 = format!("A1:D{}", last_row);
    let sheet1_xml = sheet_wrapper(
        rtl,
        true,
        1,
        &[23.0, 18.0, 15.0, 88.0],
        &s1,
        Some(&af1),
        &[],
    );

    // ---- Sheet 2: Search & Classification ----
    let mut s2 = String::new();
    let title = if en {
        "DedupPrint — Log Search & Classification"
    } else {
        "DedupPrint — البحث والتصنيف السريع في سجل الأحداث"
    };
    s2.push_str("<row r=\"1\" ht=\"32\" customHeight=\"1\">");
    s2.push_str(&cell_str(0, 1, 14, title));
    s2.push_str(&cell_str(1, 1, 14, ""));
    s2.push_str(&cell_str(2, 1, 14, ""));
    s2.push_str(&cell_str(3, 1, 14, ""));
    s2.push_str("</row>");

    // Row 3: Interactive Search Inputs
    let (lbl_kw, lbl_src) = if en {
        ("Search Keyword:", "Filter by Source (optional):")
    } else {
        ("كلمة البحث (اكتب هنا):", "تصفية بالمصدر (اختياري):")
    };
    s2.push_str("<row r=\"3\" ht=\"28\" customHeight=\"1\">");
    s2.push_str(&cell_str(0, 3, 2, lbl_kw));
    s2.push_str(&cell_str(1, 3, 13, ""));
    s2.push_str(&cell_str(2, 3, 2, lbl_src));
    s2.push_str(&cell_str(3, 3, 13, ""));
    s2.push_str("</row>");

    // Row 5: Classification Headers
    let (h_src, h_cnt, h_st, h_cnt2) = if en {
        ("By Source", "Count", "By Status", "Count")
    } else {
        ("التصنيف حسب المصدر", "العدد", "التصنيف حسب الحالة", "العدد")
    };
    s2.push_str("<row r=\"5\" ht=\"26\" customHeight=\"1\">");
    s2.push_str(&cell_str(0, 5, 1, h_src));
    s2.push_str(&cell_str(1, 5, 1, h_cnt));
    s2.push_str(&cell_str(2, 5, 1, h_st));
    s2.push_str(&cell_str(3, 5, 1, h_cnt2));
    s2.push_str("</row>");

    let s1_ref = format!("'{}'", s1_name);
    let src_items = ["GATE", "PRINTER-SNMP", "WIN-SPOOLER", ""];
    let st_items: [(&str, u32); 5] = if en {
        [("Printed", 8), ("Success", 9), ("Blocked", 10), ("Alert", 11), ("Info", 12)]
    } else {
        [("مطبوع", 8), ("ناجح", 9), ("محظور", 10), ("تنبيه", 11), ("معلومة", 12)]
    };

    for i in 0..5 {
        let rnum = 6 + i;
        let st_i = if i % 2 == 0 { 15 } else { 16 };
        s2.push_str(&format!("<row r=\"{}\" ht=\"23\" customHeight=\"1\">", rnum));
        if i < 3 {
            let src = src_items[i];
            let cnt = rows.iter().filter(|r| r.source == src).count();
            s2.push_str(&cell_str(0, rnum, 9, src));
            s2.push_str(&cell_formula_int(1, rnum, st_i, &format!("COUNTIF({}!B2:B{},\"{}\")", s1_ref, last_row, src), cnt));
        } else if i == 3 {
            let tot_lbl = if en { "Total Entries" } else { "إجمالي السجلات" };
            s2.push_str(&cell_str(0, rnum, 2, tot_lbl));
            s2.push_str(&cell_formula_int(1, rnum, 17, &format!("COUNTA({}!A2:A{})", s1_ref, last_row), rows.len()));
        } else {
            s2.push_str(&cell_str(0, rnum, 4, ""));
            s2.push_str(&cell_str(1, rnum, 4, ""));
        }
        let (st_lbl, badge_s) = st_items[i];
        let st_cnt = rows.iter().filter(|r| r.status == st_lbl).count();
        s2.push_str(&cell_str(2, rnum, badge_s, st_lbl));
        s2.push_str(&cell_formula_int(3, rnum, st_i, &format!("COUNTIF({}!C2:C{},\"{}\")", s1_ref, last_row, st_lbl), st_cnt));
        s2.push_str("</row>");
    }

    // Row 12: Live Filtered Results Header
    s2.push_str("<row r=\"12\" ht=\"28\" customHeight=\"1\">");
    for (c, h) in headers.iter().enumerate() {
        s2.push_str(&cell_str(c, 12, 1, h));
    }
    s2.push_str("</row>");

    // Row 13: Dynamic Excel FILTER formula (array-safe even when B3 or D3 is blank!)
    let no_match = if en { "No matching entries" } else { "لا توجد نتائج مطابقة للبحث" };
    let filter_formula = format!(
        "_xlfn._xlws.FILTER({s1}!A2:D{lr},((ISNUMBER(SEARCH(B3,{s1}!D2:D{lr}))+ISNUMBER(SEARCH(B3,{s1}!C2:C{lr}))+ISNUMBER(SEARCH(B3,{s1}!A2:A{lr})))>0)*ISNUMBER(SEARCH(D3,{s1}!B2:B{lr})),\"{nm}\")",
        s1 = s1_ref,
        lr = last_row,
        nm = no_match
    );
    s2.push_str("<row r=\"13\" ht=\"24\" customHeight=\"1\">");
    s2.push_str(&cell_dyn_array(0, 13, 19, &filter_formula));
    s2.push_str("</row>");

    let sheet2_xml = sheet_wrapper(
        rtl,
        false,
        0,
        &[24.0, 26.0, 24.0, 68.0],
        &s2,
        None,
        &["A1:D1"],
    );

    package_workbook(vec![(s1_name, sheet1_xml), (s2_name, sheet2_xml)])
}
