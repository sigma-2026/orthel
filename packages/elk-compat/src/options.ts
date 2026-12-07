import type {
  Direction,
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

/**
 * Parse either numeric padding (`24` / `"24"`) or bracketed ELK padding syntax
 * (`"[top=20,left=20,bottom=20,right=20]"`) into a uniform numeric padding value.
 */
export function parseElkPadding(raw: string | number | undefined): number | undefined {
  if (raw === undefined) return undefined;
  if (typeof raw === "number") return Number.isFinite(raw) ? raw : undefined;
  const direct = Number.parseFloat(raw);
  if (Number.isFinite(direct)) return direct;

  const matches = raw.match(/\d+(?:\.\d+)?/g);
  if (!matches || matches.length === 0) return undefined;
  const nums = matches.map((m) => Number.parseFloat(m)).filter(Number.isFinite);
  if (nums.length === 0) return undefined;
  return nums.reduce((a, b) => a + b, 0) / nums.length;
}

export function mapElkPortSide(raw?: string | number): PortSide {
  if (raw === undefined) return "auto";
  return PORT_SIDE_MAP[String(raw).toUpperCase()] ?? "auto";
}

export function mapElkPortConstraint(raw?: string | number): PortConstraint {
  if (raw === undefined) return "fixedOrder";
  return PORT_CONSTRAINT_MAP[String(raw).toUpperCase()] ?? "fixedOrder";
}

/**
 * Translate the Top-15 most common ELK JSON layout options into clean `OrthelOptions`.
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
    parseNumericOption(raw, "spacing.edgeEdge") ??
    parseNumericOption(raw, "elk.spacing.edgeNode");
  if (edgeSpacing !== undefined) out.edgeSpacing = edgeSpacing;

  const padding = parseElkPadding(raw["elk.padding"] ?? raw["padding"]);
  if (padding !== undefined) {
    out.padding = padding;
    out.groupPadding = padding;
  }

  const thoroughness =
    parseNumericOption(raw, "elk.layered.thoroughness") ??
    parseNumericOption(raw, "layered.thoroughness");
  if (thoroughness !== undefined && thoroughness >= 1) {
    out.crossingSweeps = Math.round(thoroughness);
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
