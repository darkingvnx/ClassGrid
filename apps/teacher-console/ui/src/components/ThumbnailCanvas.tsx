import React, { useEffect, useRef } from 'react';
import type { LanTelemetrySnapshot, StudentNode } from '../api/types';

interface ThumbnailCanvasProps {
  student: StudentNode;
  telemetry: LanTelemetrySnapshot;
  tick: number;
  width?: number;
  height?: number;
  isLarge?: boolean;
  calmMode?: boolean;
  fullScreenBroadcast?: boolean;
  onPointerMoveNorm?: (x: number, y: number) => void;
  onPointerClickNorm?: (x: number, y: number) => void;
}

function drawScreen(
  ctx: CanvasRenderingContext2D,
  w: number,
  h: number,
  student: StudentNode,
  telemetry: LanTelemetrySnapshot,
  tick: number,
  isLarge: boolean,
  fullScreenBroadcast: boolean
) {
  ctx.clearRect(0, 0, w, h);

  if (student.state === 'offline') {
    ctx.fillStyle = '#0f1217';
    ctx.fillRect(0, 0, w, h);
    return;
  }

  const win = student.activeWindowTitle.toLowerCase();
  const isBroadcasting = telemetry.activeMode !== 'idle' && !telemetry.exhibitSourceId;
  const isExhibiting = Boolean(telemetry.exhibitSourceId);
  const isExhibitSource = telemetry.exhibitSourceId === student.machineId;
  const scale = w / 320;

  // Base desktop screen by activeWindowTitle from classGridApi
  if (win.includes('visual studio code')) {
    ctx.fillStyle = '#14171f';
    ctx.fillRect(0, 0, w, h);
    // Activity bar & sidebar
    ctx.fillStyle = '#0e1117';
    ctx.fillRect(0, 0, 14 * scale, h - 10 * scale);
    ctx.fillStyle = '#181c26';
    ctx.fillRect(14 * scale, 0, 52 * scale, h - 10 * scale);
    // Tab bar
    ctx.fillStyle = '#11141b';
    ctx.fillRect(66 * scale, 0, w - 66 * scale, 14 * scale);
    ctx.fillStyle = '#1e2430';
    ctx.fillRect(66 * scale, 0, 74 * scale, 14 * scale);
    ctx.fillStyle = '#3b82f6';
    ctx.fillRect(66 * scale, 0, 74 * scale, 1.5 * scale);
    // File tree lines
    for (let i = 0; i < 6; i++) {
      ctx.fillStyle = i === 1 ? '#3b82f6' : '#3a4254';
      ctx.fillRect(20 * scale, (18 + i * 11) * scale, (24 + ((i * 13) % 18)) * scale, 3.5 * scale);
    }
    // Code lines (deterministic by seatIndex + animated cursor)
    const colors = ['#60a5fa', '#a78bfa', '#34d399', '#e2e8f0', '#fbbf24'];
    for (let line = 0; line < 10; line++) {
      const y = (22 + line * 11) * scale;
      const indent = ((line + student.seatIndex) % 3) * 10 * scale;
      ctx.fillStyle = '#374151';
      ctx.fillRect(72 * scale, y, 8 * scale, 3 * scale);
      ctx.fillStyle = colors[(line + student.seatIndex) % colors.length];
      ctx.fillRect(86 * scale + indent, y, (34 + ((line * 29 + student.seatIndex * 7) % 52)) * scale, 3.5 * scale);
      ctx.fillStyle = '#94a3b8';
      ctx.fillRect(
        86 * scale + indent + (40 + ((line * 17) % 35)) * scale,
        y,
        (26 + ((line * 19) % 40)) * scale,
        3.5 * scale
      );
    }
    // Blinking cursor
    if ((tick + student.seatIndex) % 2 === 0) {
      ctx.fillStyle = '#3b82f6';
      const cursorLine = (student.seatIndex + Math.floor(tick / 3)) % 8;
      ctx.fillRect(156 * scale, (21 + cursorLine * 11) * scale, 2 * scale, 6 * scale);
    }
    // Bottom terminal
    ctx.fillStyle = '#0d1016';
    ctx.fillRect(66 * scale, h - 38 * scale, w - 66 * scale, 28 * scale);
    ctx.fillStyle = '#10b981';
    ctx.fillRect(74 * scale, h - 28 * scale, 68 * scale, 3 * scale);
    // Status bar
    ctx.fillStyle = '#2563eb';
    ctx.fillRect(0, h - 10 * scale, w, 10 * scale);
  } else if (win.includes('word')) {
    ctx.fillStyle = '#e5e7eb';
    ctx.fillRect(0, 0, w, h);
    // Ribbon header
    ctx.fillStyle = '#1d4ed8';
    ctx.fillRect(0, 0, w, 14 * scale);
    ctx.fillStyle = '#f3f4f6';
    ctx.fillRect(0, 14 * scale, w, 16 * scale);
    // A4 Sheet
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(58 * scale, 36 * scale, w - 116 * scale, h - 42 * scale);
    ctx.fillStyle = '#111827';
    ctx.fillRect(74 * scale, 48 * scale, 92 * scale, 5 * scale);
    for (let i = 0; i < 8; i++) {
      ctx.fillStyle = i % 3 === 0 ? '#374151' : '#6b7280';
      const lineW = i === 7 ? 70 : 120 + ((i * 19 + student.seatIndex * 5) % 45);
      ctx.fillRect(74 * scale, (62 + i * 10) * scale, lineW * scale, 3 * scale);
    }
  } else if (win.includes('edge')) {
    ctx.fillStyle = '#f8fafc';
    ctx.fillRect(0, 0, w, h);
    // Browser chrome
    ctx.fillStyle = '#e2e8f0';
    ctx.fillRect(0, 0, w, 24 * scale);
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(46 * scale, 5 * scale, w - 92 * scale, 13 * scale);
    ctx.fillStyle = '#0f172a';
    ctx.fillRect(54 * scale, 10 * scale, 84 * scale, 3 * scale);
    // LMS page header & cards
    ctx.fillStyle = '#1e293b';
    ctx.fillRect(0, 24 * scale, w, 18 * scale);
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(18 * scale, 52 * scale, 132 * scale, 48 * scale);
    ctx.fillRect(162 * scale, 52 * scale, 136 * scale, 48 * scale);
    ctx.fillStyle = '#3b82f6';
    ctx.fillRect(26 * scale, 60 * scale, 54 * scale, 4 * scale);
    ctx.fillStyle = '#94a3b8';
    ctx.fillRect(26 * scale, 70 * scale, 98 * scale, 3 * scale);
    ctx.fillRect(26 * scale, 78 * scale, 78 * scale, 3 * scale);
    ctx.fillStyle = '#10b981';
    ctx.fillRect(170 * scale, 60 * scale, 48 * scale, 4 * scale);
    ctx.fillStyle = '#94a3b8';
    ctx.fillRect(170 * scale, 70 * scale, 104 * scale, 3 * scale);
    // Bottom progress block
    ctx.fillStyle = '#e2e8f0';
    ctx.fillRect(18 * scale, 112 * scale, w - 36 * scale, 52 * scale);
    ctx.fillStyle = '#3b82f6';
    ctx.fillRect(28 * scale, 128 * scale, (110 + ((student.seatIndex * 11) % 90)) * scale, 6 * scale);
  } else if (win.includes('code::blocks')) {
    ctx.fillStyle = '#f1f5f9';
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = '#cbd5e1';
    ctx.fillRect(0, 0, w, 20 * scale);
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 20 * scale, 62 * scale, h - 46 * scale);
    ctx.fillRect(64 * scale, 20 * scale, w - 64 * scale, h - 46 * scale);
    for (let i = 0; i < 8; i++) {
      ctx.fillStyle = i % 2 === 0 ? '#1d4ed8' : '#334155';
      ctx.fillRect(74 * scale, (28 + i * 11) * scale, (64 + ((i * 23 + student.seatIndex * 9) % 110)) * scale, 3.5 * scale);
    }
    ctx.fillStyle = '#e2e8f0';
    ctx.fillRect(0, h - 24 * scale, w, 24 * scale);
    ctx.fillStyle = '#0f766e';
    ctx.fillRect(8 * scale, h - 15 * scale, 110 * scale, 3 * scale);
  } else if (win.includes('powerpoint')) {
    ctx.fillStyle = '#1e2028';
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = '#b45309';
    ctx.fillRect(0, 0, w, 14 * scale);
    // Slide list
    ctx.fillStyle = '#272a34';
    ctx.fillRect(0, 14 * scale, 54 * scale, h - 14 * scale);
    for (let i = 0; i < 3; i++) {
      ctx.fillStyle = i === 0 ? '#f8fafc' : '#3f4454';
      ctx.fillRect(8 * scale, (22 + i * 38) * scale, 38 * scale, 26 * scale);
    }
    // Main slide
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(68 * scale, 28 * scale, w - 82 * scale, h - 44 * scale);
    ctx.fillStyle = '#0f172a';
    ctx.fillRect(82 * scale, 46 * scale, 126 * scale, 7 * scale);
    ctx.fillStyle = '#3b82f6';
    ctx.fillRect(82 * scale, 60 * scale, 64 * scale, 3 * scale);
    ctx.fillStyle = '#cbd5e1';
    ctx.fillRect(82 * scale, 76 * scale, 84 * scale, 48 * scale);
    ctx.fillStyle = '#64748b';
    ctx.fillRect(176 * scale, 80 * scale, 108 * scale, 4 * scale);
    ctx.fillRect(176 * scale, 92 * scale, 92 * scale, 4 * scale);
    ctx.fillRect(176 * scale, 104 * scale, 102 * scale, 4 * scale);
  } else {
    // Clean Windows 11 Desktop
    ctx.fillStyle = '#131924';
    ctx.fillRect(0, 0, w, h);
    ctx.fillStyle = '#1d2738';
    ctx.fillRect(24 * scale, 20 * scale, w - 48 * scale, h - 46 * scale);
    // Desktop icons
    for (let i = 0; i < 4; i++) {
      ctx.fillStyle = '#3b82f6';
      ctx.fillRect(10 * scale, (14 + i * 24) * scale, 10 * scale, 10 * scale);
    }
    // Taskbar
    ctx.fillStyle = '#0c1017';
    ctx.fillRect(0, h - 14 * scale, w, 14 * scale);
    ctx.fillStyle = '#3b82f6';
    ctx.fillRect(w / 2 - 22 * scale, h - 10 * scale, 6 * scale, 6 * scale);
    ctx.fillStyle = '#94a3b8';
    ctx.fillRect(w / 2 - 10 * scale, h - 10 * scale, 6 * scale, 6 * scale);
    ctx.fillRect(w / 2 + 2 * scale, h - 10 * scale, 6 * scale, 6 * scale);
  }

  // Broadcast or Student Exhibit feed overlay
  if ((isBroadcasting || isExhibiting) && !student.flags.isLocked) {
    if (fullScreenBroadcast || isExhibiting) {
      ctx.fillStyle = isExhibitSource ? 'rgba(16, 185, 129, 0.14)' : 'rgba(11, 13, 16, 0.88)';
      ctx.fillRect(0, 0, w, h);
      if (!isExhibitSource) {
        // Teacher slide / code broadcast content
        ctx.fillStyle = '#161b24';
        ctx.fillRect(12 * scale, 12 * scale, w - 24 * scale, h - 24 * scale);
        ctx.strokeStyle = isExhibiting ? '#10b981' : '#3b82f6';
        ctx.lineWidth = Math.max(1, 1.5 * scale);
        ctx.strokeRect(12 * scale, 12 * scale, w - 24 * scale, h - 24 * scale);

        ctx.fillStyle = isExhibiting ? '#10b981' : '#3b82f6';
        ctx.fillRect(22 * scale, 22 * scale, 52 * scale, 8 * scale);
        ctx.fillStyle = '#e5e7eb';
        ctx.fillRect(22 * scale, 38 * scale, 176 * scale, 5 * scale);
        for (let i = 0; i < 6; i++) {
          ctx.fillStyle = i % 2 === 0 ? '#93c5fd' : '#9ca3af';
          ctx.fillRect(22 * scale, (52 + i * 13) * scale, (110 + ((i * 31 + tick * 7) % 90)) * scale, 4 * scale);
        }
        if (isLarge) {
          ctx.fillStyle = '#ededef';
          ctx.font = `600 ${Math.round(11 * scale)}px Inter, system-ui, sans-serif`;
          ctx.fillText(
            isExhibiting
              ? `STUDENT EXHIBIT FEED (${telemetry.exhibitSourceId?.slice(-3) ?? ''})`
              : 'LIVE TEACHER STREAM • H.264 1080p',
            22 * scale,
            h - 20 * scale
          );
        }
      }
    } else {
      // F3 Windowed PiP overlay in top-right corner
      const pw = w * 0.48;
      const ph = h * 0.48;
      ctx.fillStyle = '#0f131b';
      ctx.fillRect(w - pw - 8 * scale, 8 * scale, pw, ph);
      ctx.strokeStyle = '#3b82f6';
      ctx.lineWidth = Math.max(1, 1.5 * scale);
      ctx.strokeRect(w - pw - 8 * scale, 8 * scale, pw, ph);
      ctx.fillStyle = '#3b82f6';
      ctx.fillRect(w - pw - 8 * scale, 8 * scale, pw, 9 * scale);
      ctx.fillStyle = '#93c5fd';
      ctx.fillRect(w - pw - 2 * scale, 24 * scale, pw - 16 * scale, 4 * scale);
      ctx.fillStyle = '#9ca3af';
      ctx.fillRect(w - pw - 2 * scale, 34 * scale, pw - 28 * scale, 3.5 * scale);
    }
  }

  // Lock screen shield overlay
  if (student.flags.isLocked) {
    ctx.fillStyle = 'rgba(11, 13, 16, 0.84)';
    ctx.fillRect(0, 0, w, h);
    ctx.strokeStyle = 'rgba(239, 68, 68, 0.55)';
    ctx.lineWidth = Math.max(1, 1.5 * scale);
    ctx.strokeRect(8 * scale, 8 * scale, w - 16 * scale, h - 16 * scale);
    // Padlock vector
    const cx = w / 2;
    const cy = h / 2 - 4 * scale;
    ctx.strokeStyle = '#ef4444';
    ctx.lineWidth = Math.max(1.5, 2.2 * scale);
    ctx.beginPath();
    ctx.arc(cx, cy - 8 * scale, 8 * scale, Math.PI, 0);
    ctx.stroke();
    ctx.fillStyle = '#ef4444';
    ctx.fillRect(cx - 11 * scale, cy - 8 * scale, 22 * scale, 16 * scale);
    ctx.fillStyle = '#0b0d10';
    ctx.fillRect(cx - 2 * scale, cy - 2 * scale, 4 * scale, 6 * scale);
    if (isLarge) {
      ctx.fillStyle = '#fca5a5';
      ctx.textAlign = 'center';
      ctx.font = `600 ${Math.round(10 * scale)}px Inter, system-ui, sans-serif`;
      ctx.fillText('MÀN HÌNH ĐANG KHÓA • FAIL-SAFE ACTIVE', cx, cy + 24 * scale);
      ctx.textAlign = 'left';
    }
  }
}

export const ThumbnailCanvas: React.FC<ThumbnailCanvasProps> = ({
  student,
  telemetry,
  tick,
  width = 320,
  height = 180,
  isLarge = false,
  calmMode = false,
  fullScreenBroadcast = true,
  onPointerMoveNorm,
  onPointerClickNorm,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    drawScreen(ctx, width, height, student, telemetry, tick, isLarge, fullScreenBroadcast);
  }, [student, telemetry, tick, width, height, isLarge, fullScreenBroadcast]);

  const extractNorm = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const rect = e.currentTarget.getBoundingClientRect();
    const x = Math.max(0, Math.min(1, (e.clientX - rect.left) / rect.width));
    const y = Math.max(0, Math.min(1, (e.clientY - rect.top) / rect.height));
    return { x, y };
  };

  const isAttention =
    student.flags.isHandRaised ||
    student.flags.isLocked ||
    student.recentLogs.length > 0 ||
    telemetry.exhibitSourceId === student.machineId ||
    telemetry.activeMode !== 'idle';

  return (
    <canvas
      ref={canvasRef}
      width={width}
      height={height}
      onMouseMove={
        onPointerMoveNorm
          ? (e) => {
              const { x, y } = extractNorm(e);
              onPointerMoveNorm(x, y);
            }
          : undefined
      }
      onClick={
        onPointerClickNorm
          ? (e) => {
              const { x, y } = extractNorm(e);
              onPointerClickNorm(x, y);
            }
          : undefined
      }
      className={`block w-full h-full object-cover cg-motion-fast ${
        calmMode && !isAttention ? 'saturate-[0.35] brightness-[0.92] group-hover:saturate-100 group-hover:brightness-100' : ''
      }`}
    />
  );
};
