//! Fast BGRA Thumbnail Downscaler & Dirty-Rect Extractor for Hybrid Sharp-Text Mode.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirtyRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Fast bilinear/nearest-grid downscaler for BGRA8888 frames (e.g., 1920x1080 -> 320x180).
/// Uses fixed-point integer math (zero floating-point overhead in the inner loop).
pub fn downscale_bgra(
    src: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
) -> Vec<u8> {
    if src_w == 0 || src_h == 0 || dst_w == 0 || dst_h == 0 {
        return Vec::new();
    }
    let expected_src = (src_w as usize) * (src_h as usize) * 4;
    if src.len() < expected_src {
        return Vec::new();
    }

    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * 4];
    for dy in 0..dst_h {
        let sy = ((dy as u64) * (src_h as u64) / (dst_h as u64)) as usize;
        let src_row = sy * (src_w as usize) * 4;
        let dst_row = (dy as usize) * (dst_w as usize) * 4;
        for dx in 0..dst_w {
            let sx = ((dx as u64) * (src_w as u64) / (dst_w as u64)) as usize;
            let s_off = src_row + sx * 4;
            let d_off = dst_row + (dx as usize) * 4;
            dst[d_off..d_off + 4].copy_from_slice(&src[s_off..s_off + 4]);
        }
    }
    dst
}

/// Computes the minimal bounding `DirtyRect` where two consecutive BGRA frames differ.
/// Returns `None` if both frames are bit-for-bit identical (enabling 0-bps static skip).
pub fn compute_dirty_bounding_rect(
    prev: &[u8],
    curr: &[u8],
    width: u32,
    height: u32,
) -> Option<DirtyRect> {
    let expected = (width as usize) * (height as usize) * 4;
    if prev.len() < expected || curr.len() < expected || width == 0 || height == 0 {
        return None;
    }

    let mut min_x = width;
    let mut min_y = height;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;

    let row_bytes = (width as usize) * 4;
    for y in 0..height {
        let row_start = (y as usize) * row_bytes;
        let prev_row = &prev[row_start..row_start + row_bytes];
        let curr_row = &curr[row_start..row_start + row_bytes];
        if prev_row == curr_row {
            continue;
        }
        for x in 0..width {
            let px = (x as usize) * 4;
            if prev_row[px..px + 4] != curr_row[px..px + 4] {
                found = true;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }

    if !found {
        return None;
    }
    Some(DirtyRect {
        x: min_x,
        y: min_y,
        width: max_x - min_x + 1,
        height: max_y - min_y + 1,
    })
}

/// Extracts raw BGRA pixels inside `rect` for a Hybrid Sharp-Text lossless refine tile.
pub fn extract_dirty_tile(frame: &[u8], frame_w: u32, rect: DirtyRect) -> Vec<u8> {
    let tile_row_bytes = (rect.width as usize) * 4;
    let frame_row_bytes = (frame_w as usize) * 4;
    let mut out = Vec::with_capacity(tile_row_bytes * (rect.height as usize));
    for row in 0..rect.height {
        let y = (rect.y + row) as usize;
        let start = y * frame_row_bytes + (rect.x as usize) * 4;
        if start + tile_row_bytes <= frame.len() {
            out.extend_from_slice(&frame[start..start + tile_row_bytes]);
        }
    }
    out
}
