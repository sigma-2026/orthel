import type { Direction, LabelPlacement, PortConstraint, PortSide } from "./types.js";

/**
 * `OTHL` v1 wire-format constants and discriminant tables.
 *
 * Mirrors `crates/orthel-abi/src/spec.rs` byte-for-byte.
 */
export const OTHL_MAGIC = 0x4c48544f; // "OTHL" little-endian
export const OTHL_VERSION = 1;
export const NONE_U32 = 0xffffffff;
export const FLAG_COMPACT_PLACEMENT = 1 << 0;
export const FLAG_HAS_GROUPS = 1 << 1;
export const FLAG_HAS_EDGE_LABELS = 1 << 2;
export const FLAG_LONGEST_PATH_LAYERING = 1 << 3;
export const FLAG_ALGO_TREE = 1 << 4;
export const FLAG_ALGO_FORCE = 1 << 5;
export const FLAG_HAS_EXT_OPTIONS = 1 << 6;
export const FLAG_PRESERVE_MODEL_ORDER = 1 << 7;
export const FLAG_HAS_EDGE_LABEL_PLACEMENTS = 1 << 8;

export const RESP_EDGE_FLAG_REVERSED = 1 << 0;
export const RESP_EDGE_FLAG_LABEL_POS = 1 << 1;

export const REQ_HEADER_BYTES = 24;
export const REQ_OPTIONS_BYTES = 36;
export const REQ_NODE_BYTES = 24;
export const REQ_PORT_BYTES = 24;
export const REQ_EDGE_BYTES = 20;
export const REQ_PREV_NODE_BYTES = 20;
export const REQ_GROUP_BYTES = 8;
export const REQ_EDGE_LABEL_BYTES = 8;
export const REQ_EXT_OPTIONS_BYTES = 8;
export const REQ_EDGE_LABEL_PLACEMENT_BYTES = 4;

export const RESP_HEADER_BYTES = 48;
export const RESP_NODE_BYTES = 28;
export const RESP_PORT_BYTES = 20;
export const RESP_EDGE_HEADER_BYTES = 12;
export const RESP_POINT_BYTES = 8;
export const RESP_GROUP_BYTES = 20;
export const RESP_LABEL_POS_BYTES = 8;

export const WASM_STATUS = Object.freeze({
  OK: 0,
  ABI_ERROR: 1,
  LAYOUT_ERROR: 2,
});

export const WASM_ERROR_DETAIL = Object.freeze({
  NONE: 0,
  ABI_NULL_OR_EMPTY: 1,
  ABI_UNEXPECTED_EOF: 2,
  ABI_INVALID_MAGIC: 3,
  ABI_UNSUPPORTED_VERSION: 4,
  ABI_INVALID_DISCRIMINANT: 5,
  INVALID_NODE_DIMENSIONS: 10,
  INVALID_PORT_OWNER: 11,
  INVALID_PORT_OFFSET: 12,
  INVALID_EDGE_ENDPOINT: 13,
  INVALID_EDGE_PORT: 14,
  INVALID_EDGE_LABEL: 15,
  INVALID_GROUP_HIERARCHY: 16,
  INVALID_OPTIONS: 17,
});

export const DIRECTION_TO_U32: Readonly<Record<Direction, number>> = Object.freeze({
  right: 0,
  down: 1,
  left: 2,
  up: 3,
});

export const U32_TO_DIRECTION: readonly Direction[] = Object.freeze([
  "right",
  "down",
  "left",
  "up",
]);

export const PORT_SIDE_TO_U32: Readonly<Record<PortSide, number>> = Object.freeze({
  auto: 0,
  north: 1,
  east: 2,
  south: 3,
  west: 4,
});

export const U32_TO_PORT_SIDE: readonly PortSide[] = Object.freeze([
  "auto",
  "north",
  "east",
  "south",
  "west",
]);

export const PORT_CONSTRAINT_TO_U32: Readonly<Record<PortConstraint, number>> = Object.freeze({
  free: 0,
  fixedSide: 1,
  fixedOrder: 2,
  fixedPosition: 3,
  fixedRatio: 4,
});

export const U32_TO_PORT_CONSTRAINT: readonly PortConstraint[] = Object.freeze([
  "free",
  "fixedSide",
  "fixedOrder",
  "fixedPosition",
  "fixedRatio",
]);

export const LABEL_PLACEMENT_TO_U32: Readonly<Record<LabelPlacement, number>> = Object.freeze({
  center: 0,
  head: 1,
  tail: 2,
});

export const U32_TO_LABEL_PLACEMENT: readonly LabelPlacement[] = Object.freeze([
  "center",
  "head",
  "tail",
]);
