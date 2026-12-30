//! Live Screen Annotation State & Windowed PiP Broadcast Layout Helper (F3).
//!
//! Annotations use normalized `[0.0 .. 1.0]` screen coordinates so Teacher drawings align
//! accurately on both 4K Teacher displays and 1366x768 Student monitors regardless of DPI scaling.

use classgrid_proto::control::{AnnotationCommand, BroadcastViewerMode};

#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    pub stroke_id: u32,
    pub color_rgba: u32,
    pub thickness_px: f32,
    pub points: Vec<(f32, f32)>,
}

/// Maintains the active whiteboard/annotation strokes overlaid on Teacher or Student Exhibit broadcasts.
#[derive(Debug, Default, Clone)]
pub struct AnnotationCanvasState {
    strokes: Vec<Stroke>,
    viewer_mode: Option<BroadcastViewerMode>,
}

impl AnnotationCanvasState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn apply(&mut self, cmd: AnnotationCommand) {
        match cmd {
            AnnotationCommand::AddStroke {
                stroke_id,
                color_rgba,
                thickness_px,
                points,
            } => {
                let clamped: Vec<(f32, f32)> = points
                    .into_iter()
                    .map(|(x, y)| (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
                    .collect();
                self.strokes.push(Stroke {
                    stroke_id,
                    color_rgba,
                    thickness_px: thickness_px.clamp(1.0, 32.0),
                    points: clamped,
                });
            }
            AnnotationCommand::UndoLast => {
                self.strokes.pop();
            }
            AnnotationCommand::ClearAll => {
                self.strokes.clear();
            }
        }
    }

    pub fn strokes(&self) -> &[Stroke] {
        &self.strokes
    }

    pub fn set_viewer_mode(&mut self, mode: BroadcastViewerMode) {
        self.viewer_mode = Some(mode);
    }

    pub fn viewer_mode(&self) -> BroadcastViewerMode {
        self.viewer_mode
            .unwrap_or(BroadcastViewerMode::FullscreenLocked)
    }

    /// Computes physical target window rectangle `(x, y, w, h)` for a student's monitor dimensions.
    pub fn compute_viewer_rect(
        mode: BroadcastViewerMode,
        screen_w: u32,
        screen_h: u32,
    ) -> (i32, i32, u32, u32) {
        match mode {
            BroadcastViewerMode::FullscreenLocked => (0, 0, screen_w, screen_h),
            BroadcastViewerMode::WindowedPip { width, height } => {
                let w = (width as u32).clamp(320, screen_w);
                let h = (height as u32).clamp(180, screen_h);
                // Dock cleanly to top-right with 24px margin so student can code on the left
                let x = (screen_w.saturating_sub(w + 24)) as i32;
                let y = 24;
                (x, y, w, h)
            }
        }
    }
}
