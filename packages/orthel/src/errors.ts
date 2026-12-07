export type OrthelErrorCode =
  | "ABI_MISMATCH"
  | "ABI_DECODE_ERROR"
  | "LAYOUT_VALIDATION_ERROR"
  | "INVALID_RESPONSE"
  | "TRUNCATED_BUFFER";

/**
 * Structured error thrown by the `orthel` TypeScript SDK and binary codec.
 */
export class OrthelError extends Error {
  readonly code: OrthelErrorCode;

  constructor(code: OrthelErrorCode, message: string) {
    super(message);
    this.name = "OrthelError";
    this.code = code;
  }
}
