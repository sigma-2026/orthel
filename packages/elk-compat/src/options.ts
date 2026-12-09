import type {
  Direction,
  LabelPlacement,
  LayeringStrategy,
  LayoutAlgorithm,
  OrthelOptions,
  PlacementStrategy,
  PortConstraint,
  PortSide,
} from "orthel";

const DIRECTION_MAP: Readonly<Record<string, Direction>> = Object.freeze({
  RIGHT: "right",
  DOWN: "down",
  LEFT: "left",
  UP: "up",
});

const PORT_SIDE_MAP: Readonly<Record<string, PortSide>> = Object.freeze({
  NORTH: "north",
  EAST: "east",
  SOUTH: "south",
  WEST: "west",
});

const PORT_CONSTRAINT_MAP: Readonly<Record<string, PortConstraint>> = Object.freeze({
  FREE: "free",
  FIXED_SIDE: "fixedSide",
  FIXED_ORDER: "fixedOrder",
  FIXED_POS: "fixedPosition",
  FIXED_RATIO: "fixedRatio",
});

const LABEL_PLACEMENT_MAP: Readonly<Record<string, LabelPlacement>> = Object.freeze({
  CENTER: "center",
  HEAD: "head",
  TAIL: "tail",
});

const PLACEMENT_MAP: Readonly<Record<string, PlacementStrategy>> = Object.freeze({
  BRANDES_KOEPF: "balanced",
  NETWORK_SIMPLEX: "balanced",
  SIMPLE: "compact",
  LINEAR_SEGMENTS: "compact",
});

const LAYERING_MAP: Readonly<Record<string, LayeringStrategy>> = Object.freeze({
  NETWORK_SIMPLEX: "networkSimplex",
  LONGEST_PATH: "longestPath",
  LONGEST_PATH_SOURCE: "longestPath",
});

const ALGORITHM_MAP: Readonly<Record<string, LayoutAlgorithm>> = Object.freeze({
  LAYERED: "layered",
  "ORG.ECLIPSE.ELK.LAYERED": "layered",
  MRTREE: "tree",
  TREE: "tree",
  "ORG.ECLIPSE.ELK.MRTREE": "tree",
  FORCE: "force",
  STRESS: "force",
  "ORG.ECLIPSE.ELK.FORCE": "force",
  "ORG.ECLIPSE.ELK.STRESS": "force",
});

export function parseNumericOption(
  opts: Record<string, string | number> | undefined,
  key: string,
): number | undefined {
  const raw = opts?.[key];
  if (raw === undefined) return undefined;
  const parsed = typeof raw === "number" ? raw : Number.parseFloat(raw);
  return Number.isFinite(parsed) ? parsed : undefined;
}

export interface ElkPaddingDetails {
  uniform: number;
  top?: number;
}

/**
 * Parse either numeric padding (`24` / `"24"`) or bracketed ELK padding syntax
 * (`"[top=44,left=16,bottom=16,right=16]"`) into `{ uniform, top? }`, preserving
 * asymmetric top padding for compound group header clearance.
 */
export function parseElkPaddingDetails(
  raw: string | number | undefined,
): ElkPaddingDetails | undefined {
  if (raw === undefined) return undefined;
  if (typeof raw === "number") {
    return Number.isFinite(raw) && raw >= 0 ? { uniform: raw } : undefined;
  }
  const trimmed = raw.trim();
  if (/^-?\d+(?:\.\d+)?$/.test(trimmed)) {
    const direct = Number.parseFloat(trimmed);
    return Number.isFinite(direct) && direct >= 0 ? { uniform: direct } : undefined;
  }

  let top: number | undefined;
  const otherSides: number[] = [];
  const namedRegex = /(top|left|bottom|right)\s*=\s*(-?\d+(?:\.\d+)?)/gi;
  let match: RegExpExecArray | null;
  let foundNamed = false;
  while ((match = namedRegex.exec(trimmed)) !== null) {
    const side = match[1]!.toLowerCase();
    const val = Number.parseFloat(match[2]!);
    if (!Number.isFinite(val) || val < 0) continue;
    foundNamed = true;
    if (side === "top") {
      top = val;
    } else {
      otherSides.push(val);
    }
  }

  if (foundNamed) {
    const uniform =
      otherSides.length > 0
        ? otherSides.reduce((a, b) => a + b, 0) / otherSides.length
        : (top ?? 0);
    if (top !== undefined && Math.abs(top - uniform) > 1e-3) {
      return { uniform, top };
    }
    return { uniform };
  }

  const matches = trimmed.match(/-?\d+(?:\.\d+)?/g);
  if (!matches || matches.length === 0) return undefined;
  const nums = matches.map((m) => Number.parseFloat(m)).filter(Number.isFinite);
  if (nums.length === 0) return undefined;
  const avg = nums.reduce((a, b) => a + b, 0) / nums.length;
  return avg >= 0 ? { uniform: avg } : undefined;
}

/**
 * Parse either numeric padding (`24` / `"24"`) or bracketed ELK padding syntax
 * (`"[top=20,left=20,bottom=20,right=20]"`) into a uniform numeric padding value.
 */
export function parseElkPadding(raw: string | number | undefined): number | undefined {
  return parseElkPaddingDetails(raw)?.uniform;
}

/**
 * Parse ELK minimum node size strings such as `"(120, 60)"` or `"120,60"`.
 */
export function parseElkMinSize(
  raw: string | number | undefined,
): { width: number; height: number } | undefined {
  if (raw === undefined) return undefined;
  if (typeof raw === "number") {
    return Number.isFinite(raw) && raw > 0 ? { width: raw, height: raw } : undefined;
  }
  const matches = raw.match(/-?\d+(?:\.\d+)?/g);
  if (!matches || matches.length < 2) return undefined;
  const width = Number.parseFloat(matches[0]!);
  const height = Number.parseFloat(matches[1]!);
  if (!Number.isFinite(width) || !Number.isFinite(height) || width < 0 || height < 0) {
    return undefined;
  }
  return { width, height };
}

export function mapElkPortSide(raw?: string | number): PortSide {
  if (raw === undefined) return "auto";
  return PORT_SIDE_MAP[String(raw).toUpperCase()] ?? "auto";
}

export function mapElkPortConstraint(raw?: string | number): PortConstraint {
  if (raw === undefined) return "fixedOrder";
  return PORT_CONSTRAINT_MAP[String(raw).toUpperCase()] ?? "fixedOrder";
}

export function mapElkLabelPlacement(raw?: string | number): LabelPlacement {
  if (raw === undefined) return "center";
  return LABEL_PLACEMENT_MAP[String(raw).toUpperCase()] ?? "center";
}

const SUPPORTED_ELK_OPTION_KEYS: ReadonlySet<string> = new Set([
  "elk.direction",
  "direction",
  "elk.spacing.nodeNode",
  "spacing.nodeNode",
  "elk.spacing.componentComponent",
  "elk.layered.spacing.nodeNodeBetweenLayers",
  "layered.spacing.nodeNodeBetweenLayers",
  "elk.spacing.edgeEdge",
  "spacing.edgeEdge",
  "elk.padding",
  "padding",
  "elk.aspectRatio",
  "aspectRatio",
  "elk.layered.considerModelOrder.strategy",
  "layered.considerModelOrder.strategy",
  "elk.layered.thoroughness",
  "layered.thoroughness",
  "elk.layered.nodePlacement.strategy",
  "layered.nodePlacement.strategy",
  "elk.layered.layering.strategy",
  "layered.layering.strategy",
  "elk.algorithm",
  "algorithm",
  "elk.nodeSize.minimum",
  "nodeSize.minimum",
  "elk.portConstraints",
  "elk.port.side",
  "elk.port.index",
  "elk.edgeLabels.placement",
  "edgeLabels.placement",
]);

/**
 * Return human-readable warnings for any ELK option keys present in `raw`
 * that are not mapped by `@orthel/elk-compat` (preventing silent drops).
 */
export function collectUnsupportedElkOptions(
  raw?: Record<string, string | number>,
  scope = "root",
): string[] {
  if (!raw) return [];
  const warnings: string[] = [];
  for (const key of Object.keys(raw)) {
    if (!SUPPORTED_ELK_OPTION_KEYS.has(key)) {
      warnings.push(
        `@orthel/elk-compat: unsupported option '${key}' on ${scope} was ignored`,
      );
    }
  }
  return warnings;
}

/**
 * Translate supported ELK JSON layout options into clean `OrthelOptions`.
 *
 * Clean-room boundary: this adapter lives strictly in TypeScript; `orthel-core`
 * and `orthel-wasm` contain zero ELK option strings or reflection metadata.
 */
export function mapElkOptions(raw?: Record<string, string | number>): OrthelOptions {
  if (!raw) return {};

  const out: OrthelOptions = {};
  const dirKey = String(raw["elk.direction"] ?? raw["direction"] ?? "").toUpperCase();
  const mappedDir = DIRECTION_MAP[dirKey];
  if (mappedDir !== undefined) {
    out.direction = mappedDir;
  }

  const nodeSpacing =
    parseNumericOption(raw, "elk.spacing.nodeNode") ??
    parseNumericOption(raw, "spacing.nodeNode") ??
    parseNumericOption(raw, "elk.spacing.componentComponent");
  if (nodeSpacing !== undefined) out.nodeSpacing = nodeSpacing;

  const layerSpacing =
    parseNumericOption(raw, "elk.layered.spacing.nodeNodeBetweenLayers") ??
    parseNumericOption(raw, "layered.spacing.nodeNodeBetweenLayers");
  if (layerSpacing !== undefined) out.layerSpacing = layerSpacing;

  const edgeSpacing =
    parseNumericOption(raw, "elk.spacing.edgeEdge") ??
    parseNumericOption(raw, "spacing.edgeEdge");
  if (edgeSpacing !== undefined) out.edgeSpacing = edgeSpacing;

  const paddingDetails = parseElkPaddingDetails(raw["elk.padding"] ?? raw["padding"]);
  if (paddingDetails !== undefined) {
    out.padding = paddingDetails.uniform;
  }

  const aspectRatio =
    parseNumericOption(raw, "elk.aspectRatio") ?? parseNumericOption(raw, "aspectRatio");
  if (aspectRatio !== undefined && aspectRatio > 0) {
    out.aspectRatio = aspectRatio;
  }

  const modelOrderRaw = String(
    raw["elk.layered.considerModelOrder.strategy"] ??
      raw["layered.considerModelOrder.strategy"] ??
      "",
  ).toUpperCase();
  if (modelOrderRaw.length > 0 && modelOrderRaw !== "NONE") {
    out.preserveModelOrder = true;
  }

  const thoroughness =
    parseNumericOption(raw, "elk.layered.thoroughness") ??
    parseNumericOption(raw, "layered.thoroughness");
  if (thoroughness !== undefined && thoroughness >= 1) {
    out.crossingSweeps = Math.min(256, Math.round(thoroughness));
  }

  const placementRaw = String(
    raw["elk.layered.nodePlacement.strategy"] ?? raw["layered.nodePlacement.strategy"] ?? "",
  ).toUpperCase();
  const mappedPlacement = PLACEMENT_MAP[placementRaw];
  if (mappedPlacement !== undefined) {
    out.placementStrategy = mappedPlacement;
  }

  const layeringRaw = String(
    raw["elk.layered.layering.strategy"] ?? raw["layered.layering.strategy"] ?? "",
  ).toUpperCase();
  const mappedLayering = LAYERING_MAP[layeringRaw];
  if (mappedLayering !== undefined) {
    out.layeringStrategy = mappedLayering;
  }

  const algoRaw = String(raw["elk.algorithm"] ?? raw["algorithm"] ?? "").toUpperCase();
  const mappedAlgo = ALGORITHM_MAP[algoRaw];
  if (mappedAlgo !== undefined) {
    out.algorithm = mappedAlgo;
  }

  return out;
}
