//! Pictures as the pages of a PDF. Each page is one JPEG from edge to edge.
//!
//! From PixelPerch, Copyright (c) 2026 Rover1218, see `LICENSE-PIXELPERCH`.

/// A JPEG and how many pixels it has.
pub struct Page {
    pub jpeg: Vec<u8>,
    pub size: (u32, u32),
}
/// The long side of a sheet of A4 in points, so that pages are printed in a usual size.
const LONG: f32 = 842.0;

/// How large the page is in points. It has the shape of its picture.
fn page_size((w, h): (u32, u32)) -> (f32, f32) {
    let k = LONG / w.max(h).max(1) as f32;
    (w.max(1) as f32 * k, h.max(1) as f32 * k)
}
/// The whole file. Its objects are the catalogue, the list of pages, and for each page itself, what is drawn on it, and the picture.
pub fn write(pages: &[Page]) -> Vec<u8> {
    let mut out: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut starts = vec![];
    let mut object = |out: &mut Vec<u8>, body: &[&[u8]]| {
        starts.push(out.len());
        out.extend(format!("{} 0 obj\n", starts.len()).as_bytes());
        body.iter().for_each(|b| out.extend_from_slice(b));
        out.extend(b"\nendobj\n");
    };
    object(&mut out, &[b"<< /Type /Catalog /Pages 2 0 R >>"]);
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    object(&mut out, &[format!("<< /Type /Pages /Count {} /Kids [{}] >>", pages.len(), kids.join(" ")).as_bytes()]);
    for (i, p) in pages.iter().enumerate() {
        let ((w, h), (drawn, picture)) = (page_size(p.size), (4 + i * 3, 5 + i * 3));
        let page = format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Contents {drawn} 0 R /Resources << /XObject << /P {picture} 0 R >> >> >>");
        object(&mut out, &[page.as_bytes()]);
        let draw = format!("q {w:.2} 0 0 {h:.2} 0 0 cm /P Do Q");
        object(&mut out, &[format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes()]);
        let (w, h) = p.size;
        let head = format!("<< /Type /XObject /Subtype /Image /Width {w} /Height {h} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode /Length {} >>\nstream\n", p.jpeg.len());
        object(&mut out, &[head.as_bytes(), &p.jpeg, b"\nendstream"]);
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", starts.len() + 1).as_bytes());
    for s in &starts {
        out.extend(format!("{s:010} 00000 n \n").as_bytes());
    }
    out.extend(format!("trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n", starts.len() + 1).as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_have_the_shape_of_their_pictures() {
        assert_eq!((page_size((4000, 2000)), page_size((100, 200))), ((842.0, 421.0), (421.0, 842.0)));
    }
    #[test]
    fn the_table_points_at_every_object() {
        let find = |all: &[u8], what: &[u8]| all.windows(what.len()).position(|w| w == what).unwrap();
        let page = |n: u8| Page { jpeg: vec![0xFF, 0xD8, n, 0xFF, 0xD9], size: (40, 20) };
        let pdf = write(&[page(1), page(2)]);
        assert!(pdf.starts_with(b"%PDF-1.4") && pdf.ends_with(b"%%EOF\n"));
        let table = find(&pdf, b"xref\n0 9\n");
        assert_eq!(&pdf[find(&pdf, b"startxref\n") + 10..][..table.to_string().len()], table.to_string().as_bytes());
        // After its head and the entry that is free. Each entry has 20 bytes.
        let entries = &pdf[table + 9 + 20..];
        for i in 0..8 {
            let at: usize = std::str::from_utf8(&entries[i * 20..i * 20 + 10]).unwrap().parse().unwrap();
            assert!(pdf[at..].starts_with(format!("{} 0 obj", i + 1).as_bytes()), "object {}", i + 1);
        }
    }
}
