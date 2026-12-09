export type OrthelErrorCode =
  | "ABI_MISMATCH"
  | "ABI_DECODE_ERROR"
  | "LAYOUT_VALIDATION_ERROR"
  | "INVALID_RESPONSE"
  | "TRUNCATED_BUFFER";

/**
 * Structured diagnostic details surfaced from `orthel-wasm` when validation or decoding fails.
 */
export interface OrthelErrorDetail {
  readonly kind: string;
  readonly code: number;
  readonly index?: number;
  readonly targetId?: number;
}

/**
 * Structured error thrown by the `orthel` TypeScript SDK and binary codec.
 */
export class OrthelError extends Error {
  readonly code: OrthelErrorCode;
  readonly detail?: OrthelErrorDetail;

  constructor(code: OrthelErrorCode, message: string, detail?: OrthelErrorDetail) {
    super(message);
    this.name = "OrthelError";
    this.code = code;
    if (detail !== undefined) {
      this.detail = detail;
    }
  }
}
