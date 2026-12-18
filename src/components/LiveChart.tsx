import React, { useEffect, useRef } from "react";
import { LogChannel, LoggerSample } from "../types";

interface LiveChartProps {
  channels: LogChannel[];
  samplesRef: React.MutableRefObject<LoggerSample[]>;
  windowSeconds: number;
}

/**
 * High-FPS HTML5 Canvas time-series renderer.
 * Reads directly from `samplesRef` via requestAnimationFrame so 100+ Hz logging
 * never triggers React tree re-renders on every sample.
 */
export const LiveChart: React.FC<LiveChartProps> = ({
  channels,
  samplesRef,
  windowSeconds,
}) => {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    let rafId = 0;
    const enabled = channels.filter((c) => c.enabled);

    const draw = () => {
      const canvas = canvasRef.current;
      if (canvas) {
        const dpr = window.devicePixelRatio || 1;
        const rect = canvas.getBoundingClientRect();
        const width = Math.max(300, Math.floor(rect.width));
        const height = Math.max(220, Math.floor(rect.height));

        if (canvas.width !== width * dpr || canvas.height !== height * dpr) {
          canvas.width = width * dpr;
          canvas.height = height * dpr;
        }

        const ctx = canvas.getContext("2d");
        if (ctx) {
          ctx.save();
          ctx.scale(dpr, dpr);

          // Background
          ctx.fillStyle = "#0b1120";
          ctx.fillRect(0, 0, width, height);

          const padL = 14;
          const padR = 14;
          const padT = 16;
          const padB = 26;
          const plotW = width - padL - padR;
          const plotH = height - padT - padB;

          // Horizontal gridlines
          ctx.strokeStyle = "#1e293b";
          ctx.lineWidth = 1;
          for (let i = 0; i <= 4; i++) {
            const y = padT + (plotH * i) / 4;
            ctx.beginPath();
            ctx.moveTo(padL, y);
            ctx.lineTo(padL + plotW, y);
            ctx.stroke();
          }

          const samples = samplesRef.current;
          if (samples.length >= 2 && enabled.length > 0) {
            const latestMs = samples[samples.length - 1].elapsed_ms;
            const minMs = Math.max(0, latestMs - windowSeconds * 1000);
            const spanMs = Math.max(1000, latestMs - minMs);

            // Slice visible samples
            let startIdx = samples.length - 1;
            while (startIdx > 0 && samples[startIdx - 1].elapsed_ms >= minMs) {
              startIdx--;
            }
            const visible = samples.slice(startIdx);

            // Vertical time ticks
            ctx.fillStyle = "#64748b";
            ctx.font = "11px ui-monospace, SFMono-Regular, Menlo, monospace";
            for (let i = 0; i <= 4; i++) {
              const x = padL + (plotW * i) / 4;
              const tSec = (minMs + (spanMs * i) / 4) / 1000;
              ctx.fillText(`${tSec.toFixed(1)}s`, Math.min(x, width - 44), height - 8);
            }

            // Draw each enabled channel normalized to its own visible min/max so
            // mixed units (RPM, Voltage, °C) overlay cleanly.
            for (const ch of enabled) {
              let minV = Infinity;
              let maxV = -Infinity;
              for (const s of visible) {
                const v = s.values[ch.id];
                if (v !== undefined) {
                  if (v < minV) minV = v;
                  if (v > maxV) maxV = v;
                }
              }
              if (!Number.isFinite(minV) || !Number.isFinite(maxV)) continue;
              const range = maxV - minV;
              const padRange = range < 1e-6 ? 1.0 : range * 0.12;
              const lo = minV - padRange;
              const hi = maxV + padRange;

              ctx.strokeStyle = ch.color;
              ctx.lineWidth = 1.8;
              ctx.beginPath();
              let started = false;
              for (const s of visible) {
                const v = s.values[ch.id];
                if (v === undefined) continue;
                const x = padL + ((s.elapsed_ms - minMs) / spanMs) * plotW;
                const norm = (v - lo) / (hi - lo);
                const y = padT + plotH * (1 - norm);
                if (!started) {
                  ctx.moveTo(x, y);
                  started = true;
                } else {
                  ctx.lineTo(x, y);
                }
              }
              ctx.stroke();
            }
          } else {
            ctx.fillStyle = "#64748b";
            ctx.font = "13px -apple-system, BlinkMacSystemFont, sans-serif";
            ctx.fillText(
              "Start logging to stream high-speed UDS telemetry...",
              padL + 10,
              padT + plotH / 2
            );
          }

          ctx.restore();
        }
      }
      rafId = requestAnimationFrame(draw);
    };

    rafId = requestAnimationFrame(draw);
    return () => cancelAnimationFrame(rafId);
  }, [channels, samplesRef, windowSeconds]);

  return (
    <canvas
      ref={canvasRef}
      style={{
        width: "100%",
        height: "310px",
        display: "block",
        borderRadius: "8px",
        border: "1px solid var(--border)",
      }}
    />
  );
};
