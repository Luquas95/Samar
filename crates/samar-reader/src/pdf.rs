//! PDF: počet stran, rozměry a vykreslení strany do obrázku (rasterizér `hayro`).

use std::sync::Arc;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf as Syntax;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{PixmapSettings, RenderCache, RenderSettings, render};

use crate::ReaderError;

/// Vykreslená strana: nepředmultiplikovaný RGBA, řádek za řádkem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// Otevřené PDF. Klonování je levné (sdílí data).
#[derive(Clone)]
pub struct Pdf {
    inner: Arc<Syntax>,
}

impl std::fmt::Debug for Pdf {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pdf")
            .field("pages", &self.page_count())
            .finish()
    }
}

/// Nejdelší strana vykresleného obrázku v pixelech (ochrana paměti).
const MAX_SIDE: f32 = 4000.0;

impl Pdf {
    pub fn open(bytes: Vec<u8>) -> Result<Self, ReaderError> {
        let pdf = Syntax::new(Arc::new(bytes))
            .map_err(|e| ReaderError(format!("PDF se nepodařilo otevřít: {e:?}")))?;
        if pdf.pages().is_empty() {
            return Err(ReaderError("PDF neobsahuje žádné strany.".into()));
        }
        Ok(Self {
            inner: Arc::new(pdf),
        })
    }

    pub fn page_count(&self) -> usize {
        self.inner.pages().len()
    }

    /// Rozměry strany v bodech (1/72 palce) po otočení.
    pub fn page_size(&self, page: usize) -> Option<(f32, f32)> {
        self.inner.pages().get(page).map(|p| p.render_dimensions())
    }

    /// Vykreslí stranu (od 0) tak, aby `width` pixelů odpovídalo její šířce.
    pub fn render(&self, page: usize, width: f32) -> Result<RenderedPage, ReaderError> {
        let page = self
            .inner
            .pages()
            .get(page)
            .ok_or_else(|| ReaderError("Taková strana v PDF není.".into()))?;
        let (w, h) = page.render_dimensions();
        if w <= 0.0 || h <= 0.0 {
            return Err(ReaderError("Strana má nulový rozměr.".into()));
        }
        let scale = (width.max(16.0) / w).min(MAX_SIDE / w).min(MAX_SIDE / h);
        let pixmap = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: WHITE,
            },
        );
        // Pozadí je bílé a neprůhledné, předmultiplikace tedy na barvy nemá vliv.
        Ok(RenderedPage {
            width: u32::from(pixmap.width()),
            height: u32::from(pixmap.height()),
            rgba: pixmap.data_as_u8_slice().to_vec(),
        })
    }
}

/// Jednostránkové PDF s textem „Ahoj“ pro testy a ukázky.
#[cfg(test)]
pub(crate) fn sample(pages: usize) -> Vec<u8> {
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    let mut object = |out: &mut String, body: String| {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{body}\nendobj\n", offsets.len()));
    };
    object(&mut out, "<< /Type /Catalog /Pages 2 0 R >>".into());
    let kids: Vec<String> = (0..pages).map(|i| format!("{} 0 R", 4 + 2 * i)).collect();
    object(
        &mut out,
        format!(
            "<< /Type /Pages /Kids [{}] /Count {pages} >>",
            kids.join(" ")
        ),
    );
    object(
        &mut out,
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".into(),
    );
    for i in 0..pages {
        object(
            &mut out,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 100] \
                 /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
                5 + 2 * i
            ),
        );
        let content = format!("BT /F1 40 Tf 10 30 Td (Strana {}) Tj ET", i + 1);
        object(
            &mut out,
            format!(
                "<< /Length {} >>\nstream\n{content}\nendstream",
                content.len()
            ),
        );
    }
    let xref_at = out.len();
    out.push_str(&format!(
        "xref\n0 {}\n0000000000 65535 f \n",
        offsets.len() + 1
    ));
    for offset in &offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n",
        offsets.len() + 1
    ));
    out.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_pages_and_renders_text() {
        let pdf = Pdf::open(sample(3)).expect("platné PDF");
        assert_eq!(pdf.page_count(), 3);
        assert_eq!(pdf.page_size(0), Some((200.0, 100.0)));
        assert!(pdf.page_size(3).is_none());
        let page = pdf.render(1, 400.0).expect("vykreslení");
        assert_eq!((page.width, page.height), (400, 200));
        assert_eq!(page.rgba.len(), 400 * 200 * 4);
        // Stránka je bílá s tmavým textem.
        let dark = page.rgba.chunks(4).filter(|p| p[0] < 100).count();
        let white = page
            .rgba
            .chunks(4)
            .filter(|p| p[0] == 255 && p[3] == 255)
            .count();
        assert!(dark > 200, "text se nevykreslil ({dark})");
        assert!(white > dark);
        assert!(pdf.render(9, 400.0).is_err());
    }

    #[test]
    fn rejects_files_that_are_not_pdf() {
        assert!(Pdf::open(b"to neni pdf".to_vec()).is_err());
        assert!(Pdf::open(Vec::new()).is_err());
    }

    #[test]
    fn handles_can_be_shared_between_threads() {
        let pdf = Pdf::open(sample(2)).expect("platné PDF");
        let copy = pdf.clone();
        let worker = std::thread::spawn(move || copy.render(0, 100.0).map(|p| p.width));
        assert_eq!(worker.join().expect("vlákno"), Ok(100));
    }
}
