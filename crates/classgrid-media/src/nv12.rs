//! Fast fixed-point BGRA8888 <-> NV12 color-space conversion (BT.601 studio range)
//! for Windows Media Foundation Hardware H.264 encoders (NVENC / QuickSync / AMF)
//! and D3D11VA hardware decoders.

/// Converts tightly-packed `BGRA8888` (`w * h * 4` bytes) into `NV12` (`w * h * 3 / 2` bytes):
/// - Y plane: `w * h` bytes (1 byte/pixel)
/// - Interleaved UV plane: `(w / 2) * (h / 2) * 2` bytes (2x2 box-averaged chroma)
///
/// Requires even `width` and `height` (standard for H.264 4:2:0).
pub fn bgra_to_nv12(bgra: &[u8], width: u32, height: u32) -> Result<Vec<u8>, &'static str> {
    if width == 0 || height == 0 || (width & 1) != 0 || (height & 1) != 0 {
        return Err("NV12 requires non-zero even width and height");
    }
    let w = width as usize;
    let h = height as usize;
    if bgra.len() < w * h * 4 {
        return Err("BGRA buffer shorter than width * height * 4");
    }

    let y_size = w * h;
    let uv_size = y_size / 2;
    let mut nv12 = vec![0u8; y_size + uv_size];
    let (y_plane, uv_plane) = nv12.split_at_mut(y_size);

    for row in 0..h {
        let bgra_row = row * w * 4;
        let y_row = row * w;
        for col in 0..w {
            let p = bgra_row + col * 4;
            let b = bgra[p] as i32;
            let g = bgra[p + 1] as i32;
            let r = bgra[p + 2] as i32;
            // BT.601 Y = ((66*R + 129*G + 25*B + 128) >> 8) + 16
            let y = ((66 * r + 129 * g + 25 * b + 128) >> 8) + 16;
            y_plane[y_row + col] = y.clamp(16, 235) as u8;
        }
    }

    // 2x2 box-averaged UV chroma subsampling
    let half_h = h / 2;
    let half_w = w / 2;
    for by in 0..half_h {
        let r0 = (by * 2) * w * 4;
        let r1 = (by * 2 + 1) * w * 4;
        let uv_row = by * w;
        for bx in 0..half_w {
            let c0 = bx * 8;
            let c1 = c0 + 4;
            let b = (bgra[r0 + c0] as i32
                + bgra[r0 + c1] as i32
                + bgra[r1 + c0] as i32
                + bgra[r1 + c1] as i32)
                >> 2;
            let g = (bgra[r0 + c0 + 1] as i32
                + bgra[r0 + c1 + 1] as i32
                + bgra[r1 + c0 + 1] as i32
                + bgra[r1 + c1 + 1] as i32)
                >> 2;
            let r = (bgra[r0 + c0 + 2] as i32
                + bgra[r0 + c1 + 2] as i32
                + bgra[r1 + c0 + 2] as i32
                + bgra[r1 + c1 + 2] as i32)
                >> 2;

            let u = ((-38 * r - 74 * g + 112 * b + 128) >> 8) + 128;
            let v = ((112 * r - 94 * g - 18 * b + 128) >> 8) + 128;
            uv_plane[uv_row + bx * 2] = u.clamp(16, 240) as u8;
            uv_plane[uv_row + bx * 2 + 1] = v.clamp(16, 240) as u8;
        }
    }

    Ok(nv12)
}

/// Converts `NV12` (`w * h * 3 / 2` bytes) back into `BGRA8888` (`w * h * 4` bytes)
/// for software viewer fallback or unit test verification.
pub fn nv12_to_bgra(nv12: &[u8], width: u32, height: u32) -> Result<Vec<u8>, &'static str> {
    if width == 0 || height == 0 || (width & 1) != 0 || (height & 1) != 0 {
        return Err("NV12 requires non-zero even width and height");
    }
    let w = width as usize;
    let h = height as usize;
    let y_size = w * h;
    if nv12.len() < y_size + y_size / 2 {
        return Err("NV12 buffer too short");
    }

    let (y_plane, uv_plane) = nv12.split_at(y_size);
    let mut bgra = vec![0u8; w * h * 4];

    for row in 0..h {
        let uv_row = (row / 2) * w;
        let y_row = row * w;
        let out_row = row * w * 4;
        for col in 0..w {
            let c = (y_plane[y_row + col] as i32 - 16).max(0);
            let uv_idx = uv_row + (col & !1);
            let d = uv_plane[uv_idx] as i32 - 128;
            let e = uv_plane[uv_idx + 1] as i32 - 128;

            let r = (298 * c + 409 * e + 128) >> 8;
            let g = (298 * c - 100 * d - 208 * e + 128) >> 8;
            let b = (298 * c + 516 * d + 128) >> 8;

            let p = out_row + col * 4;
            bgra[p] = b.clamp(0, 255) as u8;
            bgra[p + 1] = g.clamp(0, 255) as u8;
            bgra[p + 2] = r.clamp(0, 255) as u8;
            bgra[p + 3] = 255;
        }
    }

    Ok(bgra)
}
