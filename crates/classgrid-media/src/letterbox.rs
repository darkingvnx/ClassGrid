//! Aspect-Ratio Preserving Letterbox Viewport & Inverse Coordinate Mapper (C6).
//!
//! Ensures 16:10 / 16:9 Teacher screens project onto legacy 4:3 (1280x1024) or 1366x768
//! lab monitors with crisp, undistorted code/text, and maps Remote Control clicks accurately
//! back to normalized `[0.0 .. 1.0]` source coordinates while ignoring black letterbox bars.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LetterboxViewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub scale: f32,
}

/// Computes the centered aspect-ratio-preserving destination viewport inside `(dst_w, dst_h)`.
pub fn compute_letterbox_viewport(
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> LetterboxViewport {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return LetterboxViewport {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
            scale: 1.0,
        };
    }

    let scale_x = dst_w as f32 / src_w as f32;
    let scale_y = dst_h as f32 / src_h as f32;
    let scale = scale_x.min(scale_y);

    let width = ((src_w as f32 * scale).round() as u32).min(dst_w).max(1);
    let height = ((src_h as f32 * scale).round() as u32).min(dst_h).max(1);
    let x = (dst_w.saturating_sub(width)) / 2;
    let y = (dst_h.saturating_sub(height)) / 2;

    LetterboxViewport {
        x,
        y,
        width,
        height,
        scale,
    }
}

/// Maps a physical pixel click `(click_x, click_y)` inside the viewer window to normalized
/// `[0.0 .. 1.0]` coordinates on the remote source monitor. Returns `None` if clicked on a
/// black letterbox/pillarbox margin.
pub fn map_viewport_click_to_source_norm(
    click_x: f32,
    click_y: f32,
    vp: LetterboxViewport,
) -> Option<(f32, f32)> {
    if vp.width == 0 || vp.height == 0 {
        return None;
    }
    let rel_x = click_x - vp.x as f32;
    let rel_y = click_y - vp.y as f32;
    if rel_x < 0.0 || rel_y < 0.0 || rel_x > vp.width as f32 || rel_y > vp.height as f32 {
        return None;
    }
    Some((
        (rel_x / vp.width as f32).clamp(0.0, 1.0),
        (rel_y / vp.height as f32).clamp(0.0, 1.0),
    ))
}
