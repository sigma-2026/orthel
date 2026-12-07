# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in `orthel` (for example, an out-of-bounds memory read/write in the WASM binary ABI parser, an integer overflow in `orthel-abi`, or a denial-of-service infinite loop on crafted graphs), please **do not** open a public GitHub issue.

Instead, report it privately via **GitHub Security Advisories** on this repository with:
- A minimal reproducible input (binary payload or JSON graph)
- Affected version / commit hash
- Expected vs. actual behavior

We aim to acknowledge reports within 72 hours and provide a fix or mitigation plan promptly.

## Security Boundaries

- `orthel-core` and `orthel-abi` contain `#![forbid(unsafe_code)]`.
- `orthel-wasm` restricts `unsafe` strictly to the minimal C-ABI linear-memory boundary (`orthel_alloc`, `orthel_dealloc`, `orthel_layout`) with explicit bounds checks on all slices.
