# ADR 0020: Bounded GIF structure and animation preflight

- **Status:** Accepted for prototype testing
- **Date:** 2026-11-29

## Evidence

Header dimensions and an 8 MiB compressed-file limit do not bound animation work. The new Windows regression generated a valid GIF with 301 frames through the existing image encoder; before the import change it failed with `301-frame GIF was accepted`. Android's native header gate accepted the same class of stream. GIF structure is based on the [GIF89a specification](https://www.w3.org/Graphics/GIF/spec-gif89a.txt), particularly image descriptors, color tables, extension data sub-blocks and trailer grammar.

## Decision

Add an allocation-free structural scan to ctdozlite-core. Keep the inexpensive header-only helper for metadata listing; it is not permission to decode/import/send. Accept a single complete GIF stream with at least one image, valid in-canvas nonempty rectangles, palettes, bounded data sub-blocks and a final trailer. Handle graphic controls, comment and application extensions; reject unsupported plain-text rendering, unknown extensions, malformed control lengths/reserved fields, truncated data and trailing bytes. The scanner skips compressed LZW data without expanding it and is not a complete codec validator.

Bound input to 8 MiB, canvas to 4,000,000 pixels, image descriptors to 300, full-canvas pixels summed per frame to 64,000,000, top-level blocks to 4,096 and data sub-blocks to 65,536. Charge the full logical canvas even for a tiny updated rectangle: platform compositing may touch that canvas. These are local resource policies, not Zalo account limits or claims of an exact RAM/CPU ceiling. The conservative policy intentionally rejects some valid large/long/unsupported GIFs; retain originals and explain import failures.

Apply before Windows personal-library import decoder/publication, Android ImageDecoder import/preview through nativeGifDimensions, and the Rust PhotoSnapshot factory. JNI rejects compressed oversize before copying for preview as well as prepare. Android still downscales explicitly requested previews, limits repeats and stops on dismissal/background. The new import error uses a protected visible dialog while its Activity lifecycle ticket remains current; navigation/background cancels it.

## Boundaries and rollback

No network packet, Session cookie destination, image content, recompression or storage format changes. Existing library files are not removed or rewritten. Windows list remains header-only and does not claim to revalidate old preview/send paths; broader legacy-file revalidation remains open. Android storage is still plaintext and the outbox is still process-owned memory. Scanner success does not prove complete LZW correctness, successful Zalo delivery or bounded behavior of every platform decoder.

Tests cover exact animation boundaries, partial rectangles charged at full canvas, all 3,551 truncated prefixes of the real synthetic two-frame fixture, 1,024 rectangle-offset cases, extension/control/table failures and block-count bounds. The old ledger byte-budget fixture appended arbitrary trailing bytes; the stricter gate rejected it, so replace that padding with legal GIF comment sub-blocks while preserving the exact 8 MiB test size. No policy bypass was added for fixtures. Full `--all-targets` Clippy also reports an existing items-after-test-module issue; production core and the new integration target are checked separately with warnings denied.

Rollback restores callers to the header gate and retains the scanner/tests for diagnosis. It weakens resource protection and should only be used to investigate a demonstrated compatibility failure. See the [verification record](../verification/2026-11-29-gif-animation-budget.md) for final artifact hashes and manual scope.
