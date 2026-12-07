import type { Point } from "./types.js";

/**
 * Convert an orthogonal polyline into an SVG `<path d="...">` string with
 * optional quadratic-Bezier rounded corners (`cornerRadius > 0`).
 */
export function pointsToSvgPath(points: readonly Point[], cornerRadius = 8): string {
  if (points.length === 0) return "";
  const first = points[0]!;
  if (points.length === 1) return `M ${fmt(first.x)} ${fmt(first.y)}`;
  if (points.length === 2 || cornerRadius <= 0) {
    return points.map((p, i) => `${i === 0 ? "M" : "L"} ${fmt(p.x)} ${fmt(p.y)}`).join(" ");
  }

  const cmds: string[] = [`M ${fmt(first.x)} ${fmt(first.y)}`];

  for (let i = 1; i < points.length - 1; i++) {
    const prev = points[i - 1]!;
    const cur = points[i]!;
    const next = points[i + 1]!;

    const dx1 = cur.x - prev.x;
    const dy1 = cur.y - prev.y;
    const len1 = Math.hypot(dx1, dy1);

    const dx2 = next.x - cur.x;
    const dy2 = next.y - cur.y;
    const len2 = Math.hypot(dx2, dy2);

    if (len1 < 1e-3 || len2 < 1e-3) {
      cmds.push(`L ${fmt(cur.x)} ${fmt(cur.y)}`);
      continue;
    }

    const r = Math.min(cornerRadius, len1 * 0.5, len2 * 0.5);
    const inX = cur.x - (dx1 / len1) * r;
    const inY = cur.y - (dy1 / len1) * r;
    const outX = cur.x + (dx2 / len2) * r;
    const outY = cur.y + (dy2 / len2) * r;

    cmds.push(`L ${fmt(inX)} ${fmt(inY)}`);
    cmds.push(`Q ${fmt(cur.x)} ${fmt(cur.y)} ${fmt(outX)} ${fmt(outY)}`);
  }

  const last = points[points.length - 1]!;
  cmds.push(`L ${fmt(last.x)} ${fmt(last.y)}`);
  return cmds.join(" ");
}

/**
 * Format an orthogonal polyline as an SVG `<polyline points="...">` attribute.
 */
export function pointsToPolylineAttr(points: readonly Point[]): string {
  return points.map((p) => `${fmt(p.x)},${fmt(p.y)}`).join(" ");
}

/**
 * Compute the exact arc-length midpoint of a polyline (ideal for edge label placement).
 */
export function edgeMidpoint(points: readonly Point[]): Point {
  if (points.length === 0) return { x: 0, y: 0 };
  if (points.length === 1) return { x: points[0]!.x, y: points[0]!.y };

  let total = 0;
  const lengths: number[] = [];
  for (let i = 0; i < points.length - 1; i++) {
    const a = points[i]!;
    const b = points[i + 1]!;
    const len = Math.hypot(b.x - a.x, b.y - a.y);
    lengths.push(len);
    total += len;
  }

  if (total < 1e-6) {
    return { x: points[0]!.x, y: points[0]!.y };
  }

  const half = total * 0.5;
  let acc = 0;
  for (let i = 0; i < lengths.length; i++) {
    const len = lengths[i]!;
    if (acc + len >= half) {
      const t = len > 1e-6 ? (half - acc) / len : 0;
      const a = points[i]!;
      const b = points[i + 1]!;
      return {
        x: a.x + (b.x - a.x) * t,
        y: a.y + (b.y - a.y) * t,
      };
    }
    acc += len;
  }

  const last = points[points.length - 1]!;
  return { x: last.x, y: last.y };
}

function fmt(n: number): string {
  return Number.isInteger(n) ? String(n) : n.toFixed(2);
}
