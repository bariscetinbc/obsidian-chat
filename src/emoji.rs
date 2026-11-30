use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use egui::{Color32, ColorImage, Context, FontId, Galley, Painter, Pos2, Rect, TextureHandle, TextureOptions, Ui, pos2, vec2};
use ttf_parser::gsub::SubstitutionSubtable;
use ttf_parser::{Face, GlyphId, RasterImageFormat};

/// Transparent square placeholder placed in `LayoutJob` where each inline emoji sits,
/// then painted over with the crisp full-color emoji texture from the system emoji font.
pub const EMOJI_PLACEHOLDER: char = '\u{2003}';

static FONT_BYTES: OnceLock<Option<Vec<u8>>> = OnceLock::new();
static TEXTURE_CACHE: OnceLock<Mutex<HashMap<String, Option<TextureHandle>>>> = OnceLock::new();

fn load_system_color_emoji_font() -> Option<Vec<u8>> {
    let candidates: &[&str] = &[
        // Linux (Arch, Debian/Ubuntu, Fedora, Nix, Flatpak host)
        "/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-emoji/NotoColorEmoji.ttf",
        "/usr/share/fonts/google-noto-color-emoji-fonts/NotoColorEmoji.ttf",
        "/usr/share/fonts/NotoColorEmoji.ttf",
        "/run/host/usr/share/fonts/noto/NotoColorEmoji.ttf",
        "/run/host/usr/share/fonts/truetype/noto/NotoColorEmoji.ttf",
        // Android
        "/system/fonts/NotoColorEmoji.ttf",
        // macOS
        "/System/Library/Fonts/Apple Color Emoji.ttc",
        // Windows (if user has Noto installed)
        "C:\\Windows\\Fonts\\NotoColorEmoji.ttf",
    ];
    for p in candidates {
        if Path::new(p).is_file() {
            if let Ok(bytes) = std::fs::read(p) {
                if Face::parse(&bytes, 0).is_ok() {
                    return Some(bytes);
                }
            }
        }
    }
    None
}

fn font_bytes() -> Option<&'static [u8]> {
    FONT_BYTES
        .get_or_init(load_system_color_emoji_font)
        .as_deref()
}

/// Resolves a single-codepoint or multi-codepoint emoji sequence (including flags, skin tones,
/// hearts with VS16, keycaps, and ZWJ sequences) to its `GlyphId` using `cmap` + `GSUB` ligatures.
fn resolve_emoji_glyph(face: &Face<'_>, cluster: &str) -> Option<GlyphId> {
    let mut gids: Vec<GlyphId> = Vec::with_capacity(8);
    for ch in cluster.chars() {
        if let Some(gid) = face.glyph_index(ch) {
            gids.push(gid);
        } else if ch != '\u{FE0F}' && ch != '\u{FE0E}' {
            // Try ignoring variation selector if not directly mapped
            return None;
        }
    }
    if gids.is_empty() {
        return None;
    }

    // Apply GSUB Single & Ligature lookups until no further substitution occurs
    if gids.len() > 1 {
        if let Some(gsub) = face.tables().gsub {
            for _pass in 0..8 {
                let mut changed = false;
                for lookup in gsub.lookups {
                    for subtable in lookup.subtables.into_iter::<SubstitutionSubtable<'_>>() {
                        if let SubstitutionSubtable::Ligature(lig_sub) = subtable {
                            let mut i = 0;
                            while i < gids.len() {
                                if let Some(cov_idx) = lig_sub.coverage.get(gids[i]) {
                                    if let Some(lig_set) = lig_sub.ligature_sets.get(cov_idx) {
                                        let mut matched = None;
                                        for lig in lig_set {
                                            let comp_len = lig.components.len() as usize;
                                            if i + 1 + comp_len <= gids.len()
                                                && lig
                                                    .components
                                                    .into_iter()
                                                    .zip(&gids[i + 1..i + 1 + comp_len])
                                                    .all(|(a, &b)| a == b)
                                            {
                                                matched = Some((comp_len, lig.glyph));
                                                break;
                                            }
                                        }
                                        if let Some((comp_len, out_gid)) = matched {
                                            gids.splice(i..=i + comp_len, [out_gid]);
                                            changed = true;
                                            continue;
                                        }
                                    }
                                }
                                i += 1;
                            }
                        }
                    }
                    if gids.len() == 1 {
                        break;
                    }
                }
                if !changed || gids.len() == 1 {
                    break;
                }
            }
        }
    }

    if gids.len() == 1 {
        return Some(gids[0]);
    }
    // Fallback: try dropping variation selector `\u{FE0F}` and re-checking single glyph
    let stripped: Vec<char> = cluster
        .chars()
        .filter(|&c| c != '\u{FE0F}' && c != '\u{FE0E}')
        .collect();
    if stripped.len() == 1 {
        return face.glyph_index(stripped[0]);
    }
    // Fallback: first glyph that actually has a raster bitmap
    gids.into_iter()
        .find(|&gid| face.glyph_raster_image(gid, 128).is_some())
}

fn decode_emoji_image(cluster: &str) -> Option<ColorImage> {
    let bytes = font_bytes()?;
    let face = Face::parse(bytes, 0).ok()?;
    let gid = resolve_emoji_glyph(&face, cluster)?;
    let raster = face.glyph_raster_image(gid, 128)?;
    if raster.format != RasterImageFormat::PNG {
        return None;
    }
    let dyn_img = image::load_from_memory(raster.data).ok()?;
    let rgba = dyn_img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

pub fn emoji_texture(ctx: &Context, cluster: &str) -> Option<TextureHandle> {
    let cache = TEXTURE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(entry) = guard.get(cluster) {
            return entry.clone();
        }
    }
    let tex = decode_emoji_image(cluster).map(|img| {
        ctx.load_texture(
            format!("emoji:{cluster}"),
            img,
            TextureOptions::LINEAR,
        )
    });
    if let Ok(mut guard) = cache.lock() {
        guard.insert(cluster.to_owned(), tex.clone());
    }
    tex
}

pub fn paint_emoji_cluster(painter: &Painter, ctx: &Context, cluster: &str, rect: Rect) -> bool {
    if let Some(tex) = emoji_texture(ctx, cluster) {
        let ts = tex.size_vec2();
        let scale = (rect.width() / ts.x.max(1.0)).min(rect.height() / ts.y.max(1.0));
        let draw_r = Rect::from_center_size(rect.center(), ts * scale);
        painter.image(
            tex.id(),
            draw_r,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        return true;
    }
    false
}

pub fn is_emoji_base(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x1F000..=0x1FAFF
            | 0x2600..=0x27BF
            | 0x2300..=0x23FF
            | 0x2B05..=0x2B07
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x203C
            | 0x2049
            | 0x2122
            | 0x2139
            | 0x2194..=0x21AA
            | 0x25AA..=0x25AB
            | 0x25B6
            | 0x25C0
            | 0x25FB..=0x25FE
            | 0x2934..=0x2935
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
    )
}

fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

fn is_skin_tone(c: char) -> bool {
    matches!(c as u32, 0x1F3FB..=0x1F3FF)
}

fn is_tag_char(c: char) -> bool {
    matches!(c as u32, 0xE0020..=0xE007F)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment<'a> {
    Text(&'a str),
    Emoji(&'a str),
}

/// Splits text into plain text spans and complete emoji clusters (including VS16,
/// skin tones, regional indicator flag pairs, keycaps, and ZWJ sequences).
pub fn split_emoji_segments(text: &str) -> Vec<Segment<'_>> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let len = chars.len();
    let mut text_start = 0usize;
    let mut i = 0usize;

    while i < len {
        let (byte_pos, ch) = chars[i];
        let is_keycap_start = (ch.is_ascii_digit() || ch == '#' || ch == '*')
            && ((i + 1 < len && chars[i + 1].1 == '\u{20E3}')
                || (i + 2 < len
                    && chars[i + 1].1 == '\u{FE0F}'
                    && chars[i + 2].1 == '\u{20E3}'));

        if is_emoji_base(ch) || is_keycap_start {
            if byte_pos > text_start {
                out.push(Segment::Text(&text[text_start..byte_pos]));
            }
            let start_byte = byte_pos;
            let mut j = i + 1;

            if is_keycap_start {
                if j < len && chars[j].1 == '\u{FE0F}' {
                    j += 1;
                }
                if j < len && chars[j].1 == '\u{20E3}' {
                    j += 1;
                }
            } else if is_regional_indicator(ch) && j < len && is_regional_indicator(chars[j].1) {
                j += 1;
            } else {
                // Consume VS16, skin tone modifiers, tag sequences, and ZWJ chains
                loop {
                    let prev_j = j;
                    while j < len
                        && (chars[j].1 == '\u{FE0F}'
                            || is_skin_tone(chars[j].1)
                            || is_tag_char(chars[j].1))
                    {
                        j += 1;
                    }
                    if j + 1 < len && chars[j].1 == '\u{200D}' {
                        j += 2; // consume ZWJ + joined emoji base
                        continue;
                    }
                    if j == prev_j {
                        break;
                    }
                }
            }

            let end_byte = if j < len { chars[j].0 } else { text.len() };
            out.push(Segment::Emoji(&text[start_byte..end_byte]));
            text_start = end_byte;
            i = j;
        } else {
            i += 1;
        }
    }

    if text_start < text.len() {
        out.push(Segment::Text(&text[text_start..]));
    }
    out
}

pub fn contains_emoji(text: &str) -> bool {
    split_emoji_segments(text)
        .iter()
        .any(|s| matches!(s, Segment::Emoji(_)))
}

/// Returns `Some(emojis)` when a message consists purely of 1..=3 emojis (and optional whitespace),
/// so chat bubbles can render jumbo full-color emojis just like WhatsApp.
pub fn emoji_only_clusters(text: &str) -> Option<Vec<String>> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let segs = split_emoji_segments(trimmed);
    let mut emojis = Vec::new();
    for seg in segs {
        match seg {
            Segment::Emoji(e) => emojis.push(e.to_owned()),
            Segment::Text(t) if t.trim().is_empty() => {}
            Segment::Text(_) => return None,
        }
    }
    if (1..=3).contains(&emojis.len()) {
        Some(emojis)
    } else {
        None
    }
}

/// Appends text to a `LayoutJob`, substituting each emoji cluster with a transparent
/// square placeholder and pushing the cluster into `placements` in order.
pub fn append_job_with_emoji(
    job: &mut egui::text::LayoutJob,
    placements: &mut Vec<String>,
    text: &str,
    format: egui::TextFormat,
) {
    for seg in split_emoji_segments(text) {
        match seg {
            Segment::Text(t) => {
                if !t.is_empty() {
                    if t.contains(EMOJI_PLACEHOLDER) {
                        let cleaned = t.replace(EMOJI_PLACEHOLDER, " ");
                        job.append(&cleaned, 0.0, format.clone());
                    } else {
                        job.append(t, 0.0, format.clone());
                    }
                }
            }
            Segment::Emoji(e) => {
                placements.push(e.to_owned());
                let mut ph_fmt = format.clone();
                ph_fmt.color = Color32::TRANSPARENT;
                ph_fmt.underline = egui::Stroke::NONE;
                let mut buf = [0u8; 4];
                let s = EMOJI_PLACEHOLDER.encode_utf8(&mut buf);
                job.append(s, 0.0, ph_fmt);
            }
        }
    }
}

/// Paints every recorded emoji cluster directly over its corresponding `EMOJI_PLACEHOLDER`
/// glyph in a laid-out `Galley`.
pub fn paint_galley_emojis(
    painter: &Painter,
    ctx: &Context,
    galley: &Galley,
    origin: Pos2,
    placements: &[String],
    fallback_color: Color32,
) {
    if placements.is_empty() {
        return;
    }
    let mut idx = 0usize;
    for row in &galley.rows {
        let row_top = origin.y + row.rect().top();
        let row_h = row.rect().height();
        for glyph in &row.glyphs {
            if glyph.chr == EMOJI_PLACEHOLDER {
                if let Some(cluster) = placements.get(idx) {
                    let gx = origin.x + glyph.pos.x;
                    let gw = glyph.advance_width.max(row_h * 0.9);
                    let side = row_h.clamp(12.0, 24.0);
                    let rect = Rect::from_center_size(
                        pos2(gx + gw * 0.5, row_top + row_h * 0.5),
                        vec2(side, side),
                    );
                    if !paint_emoji_cluster(painter, ctx, cluster, rect) {
                        painter.text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            cluster,
                            FontId::proportional(side * 0.85),
                            fallback_color,
                        );
                    }
                    idx += 1;
                    if idx >= placements.len() {
                        return;
                    }
                }
            }
        }
    }
}

/// Renders a single-line truncated label with inline full-color emojis (for chat list
/// previews, quoted replies, etc.).
pub fn paint_singleline_with_emoji(
    painter: &Painter,
    ctx: &Context,
    pos: Pos2,
    max_width: f32,
    text: &str,
    font: FontId,
    color: Color32,
) {
    let single_line: std::borrow::Cow<'_, str> = if text.contains(['\n', '\r']) {
        std::borrow::Cow::Owned(text.replace(['\r', '\n'], " "))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    if !contains_emoji(&single_line) {
        let mut job = egui::text::LayoutJob::single_section(
            single_line.into_owned(),
            egui::TextFormat::simple(font, color),
        );
        job.wrap.max_width = max_width;
        job.wrap.max_rows = 1;
        job.wrap.break_anywhere = true;
        job.wrap.overflow_character = Some('…');
        let galley = painter.layout_job(job);
        painter.galley(pos, galley, color);
        return;
    }
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let mut placements = Vec::new();
    append_job_with_emoji(
        &mut job,
        &mut placements,
        &single_line,
        egui::TextFormat::simple(font, color),
    );
    let galley = painter.layout_job(job);
    painter.galley(pos, galley.clone(), color);
    paint_galley_emojis(painter, ctx, &galley, pos, &placements, color);
}

/// Renders a clickable full-color emoji button (used in the composer picker & quick-reaction bar).
pub fn emoji_button(
    ui: &mut Ui,
    cluster: &str,
    size: f32,
    bg: Color32,
    hover_bg: Color32,
    border: Color32,
    tooltip: &str,
) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(vec2(size, size), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().rect_filled(
        r,
        egui::CornerRadius::same(7),
        if resp.hovered() { hover_bg } else { bg },
    );
    if border != Color32::TRANSPARENT {
        ui.painter().rect_stroke(
            r,
            egui::CornerRadius::same(7),
            egui::Stroke::new(1.0, border),
            egui::StrokeKind::Inside,
        );
    }
    let icon_r = r.shrink(size * 0.16);
    if !paint_emoji_cluster(ui.painter(), ui.ctx(), cluster, icon_r) {
        ui.painter().text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            cluster,
            FontId::proportional(size * 0.55),
            Color32::WHITE,
        );
    }
    if tooltip.is_empty() {
        resp
    } else {
        resp.on_hover_text(tooltip)
    }
}

/// Standard curated WhatsApp-style emoji picker palette (all rendered in full color).
pub const PICKER_EMOJIS: &[(&str, &str)] = &[
    ("👍", "Thumbs up"),
    ("❤️", "Red heart"),
    ("😂", "Tears of joy"),
    ("😊", "Smiling"),
    ("😍", "Heart eyes"),
    ("🙏", "Thank you / Please"),
    ("🔥", "Fire"),
    ("🎉", "Party"),
    ("✨", "Sparkles"),
    ("👏", "Clap"),
    ("🤝", "Handshake"),
    ("👌", "OK"),
    ("😁", "Grinning"),
    ("😅", "Sweat smile"),
    ("😉", "Wink"),
    ("😎", "Cool"),
    ("🤔", "Thinking"),
    ("😮", "Surprised"),
    ("😢", "Sad"),
    ("😭", "Crying"),
    ("😡", "Angry"),
    ("🥳", "Celebrating"),
    ("🤩", "Star-struck"),
    ("🤗", "Hugging"),
    ("✅", "Check mark"),
    ("❌", "Cross mark"),
    ("💯", "100"),
    ("💪", "Strong"),
    ("👀", "Eyes"),
    ("🫶", "Heart hands"),
    ("🚀", "Rocket"),
    ("☕", "Coffee"),
    ("📌", "Pin"),
    ("📎", "Paperclip"),
    ("📞", "Phone"),
    ("🇹🇷", "Turkiye"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emoji_segmentation_and_clusters() {
        assert_eq!(
            emoji_only_clusters("👍"),
            Some(vec!["👍".to_owned()])
        );
        assert_eq!(
            emoji_only_clusters("😂 🙏 ❤️"),
            Some(vec!["😂".to_owned(), "🙏".to_owned(), "❤️".to_owned()])
        );
        assert_eq!(emoji_only_clusters("hello 👍"), None);
        assert!(contains_emoji("Thanks 🙏!"));
        assert!(!contains_emoji("Plain text 123"));
    }

    #[test]
    fn decodes_system_color_emoji_pngs() {
        if font_bytes().is_none() {
            return;
        }
        for &(sample, name) in PICKER_EMOJIS {
            let img = decode_emoji_image(sample)
                .unwrap_or_else(|| panic!("failed to decode picker emoji {sample} ({name})"));
            assert!(img.size[0] >= 16 && img.size[1] >= 16, "bad size for {sample}");
            assert!(
                img.pixels.iter().any(|p| p.a() > 0),
                "blank image for {sample}"
            );
        }
        for sample in ["👍🏽", "1️⃣", "❤️", "👨‍👩‍👧"] {
            let img = decode_emoji_image(sample)
                .unwrap_or_else(|| panic!("failed to decode complex emoji {sample}"));
            assert!(img.size[0] >= 16 && img.size[1] >= 16);
        }
    }
}
