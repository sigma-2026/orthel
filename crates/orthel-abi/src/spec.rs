//! `OTHL` v1 wire-format constants and exact record sizes.
//!
//! Single source of truth mirrored byte-for-byte in `packages/orthel/src/protocol.ts`.

/// 4-byte ASCII magic header (`OTHL`).
pub const MAGIC: [u8; 4] = *b"OTHL";
/// Current wire format version.
pub const ABI_VERSION: u32 = 1;
/// Sentinel representing `Option::None` for `u32` fields.
pub const NONE_U32: u32 = u32::MAX;

/// Option flag bit 0: select `PlacementStrategy::Compact` instead of `Balanced`.
pub const FLAG_COMPACT_PLACEMENT: u32 = 1 << 0;
/// Option flag bit 1: request includes trailing compound group hierarchy section.
pub const FLAG_HAS_GROUPS: u32 = 1 << 1;
/// Option flag bit 2: request includes trailing per-edge label dimensions section.
pub const FLAG_HAS_EDGE_LABELS: u32 = 1 << 2;
/// Option flag bit 3: select `LayeringStrategy::LongestPath` instead of `NetworkSimplex`.
pub const FLAG_LONGEST_PATH_LAYERING: u32 = 1 << 3;
/// Option flag bit 4: select `LayoutAlgorithm::Tree`.
pub const FLAG_ALGO_TREE: u32 = 1 << 4;
/// Option flag bit 5: select `LayoutAlgorithm::Force`.
pub const FLAG_ALGO_FORCE: u32 = 1 << 5;
/// Option flag bit 6: request includes trailing extended options `(group_padding_top, aspect_ratio)`.
pub const FLAG_HAS_EXT_OPTIONS: u32 = 1 << 6;
/// Option flag bit 7: preserve input node declaration order within every layer.
pub const FLAG_PRESERVE_MODEL_ORDER: u32 = 1 << 7;
/// Option flag bit 8: request includes trailing per-edge `LabelPlacement` u32 section.
pub const FLAG_HAS_EDGE_LABEL_PLACEMENTS: u32 = 1 << 8;

/// Response edge flag bit 0: edge was temporarily reversed during cycle breaking.
pub const RESP_EDGE_FLAG_REVERSED: u32 = 1 << 0;
/// Response edge flag bit 1: edge record includes trailing `(label_x, label_y)` pair.
pub const RESP_EDGE_FLAG_LABEL_POS: u32 = 1 << 1;

/// Byte size of the request header (`magic`, `version`, 4 counts).
pub const REQ_HEADER_BYTES: usize = 24;
/// Byte size of the request options block (9 × 4-byte fields).
pub const REQ_OPTIONS_BYTES: usize = 36;
/// Byte size of one encoded request node record.
pub const REQ_NODE_BYTES: usize = 24;
/// Byte size of one encoded request port record.
pub const REQ_PORT_BYTES: usize = 24;
/// Byte size of one encoded request edge record.
pub const REQ_EDGE_BYTES: usize = 20;
/// Byte size of one encoded `PreviousNodePos` record.
pub const REQ_PREV_NODE_BYTES: usize = 20;
/// Byte size of one encoded request `Group` hierarchy record (`id`, `parent_group`).
pub const REQ_GROUP_BYTES: usize = 8;
/// Byte size of one encoded request edge label dimension pair (`label_width`, `label_height`).
pub const REQ_EDGE_LABEL_BYTES: usize = 8;
/// Byte size of the optional extended options block (`group_padding_top`, `aspect_ratio`).
pub const REQ_EXT_OPTIONS_BYTES: usize = 8;
/// Byte size of one encoded request edge label placement discriminant (`u32`).
pub const REQ_EDGE_LABEL_PLACEMENT_BYTES: usize = 4;

/// Byte size of the response header (`magic`, `version`, bounds, counts, metrics).
pub const RESP_HEADER_BYTES: usize = 48;
/// Byte size of one encoded `NodePlacement` record.
pub const RESP_NODE_BYTES: usize = 28;
/// Byte size of one encoded `PortPlacement` record.
pub const RESP_PORT_BYTES: usize = 20;
/// Byte size of one encoded `EdgeRoute` fixed prefix (`id`, `was_reversed`, `point_count`).
pub const RESP_EDGE_HEADER_BYTES: usize = 12;
/// Byte size of one encoded 2D polyline vertex (`x`, `y`).
pub const RESP_POINT_BYTES: usize = 8;
/// Byte size of one encoded `GroupBounds` record.
pub const RESP_GROUP_BYTES: usize = 20;
/// Byte size of one encoded edge label position (`x`, `y`).
pub const RESP_LABEL_POS_BYTES: usize = 8;
