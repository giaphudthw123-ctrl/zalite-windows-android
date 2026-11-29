# ADR 0019: Immutable Android GIF intents with explicit confirmation

- **Status:** Accepted for prototype testing
- **Date:** 2026-11-29

## Context

ADR 0018 extracted the desktop photo transport but Android still blocked selected GIFs. Removing that guard without a snapshot, confirmation and receipt identity would permit file replacement after preview or consumption of a newer draft by an older receipt.

## Decision

Extend the existing shared text intent ledger with a typed PhotoSnapshot. It owns immutable bytes, SHA-256, dimensions and original compressed size. Java reads the content-addressed local file and runs its bounded decoder on a worker; JNI rejects arrays over 8 MiB before copying. Rust independently checks size, header/pixel bounds and content identity. Rust header validation is not a complete GIF decoder.

Text and GIF intents share the 32-entry capacity, one-in-flight gate, account/Session generation and 120-second preview lifetime. Retained photo bytes in the ledger are limited to 16 MiB; this is not a total process memory ceiling. Terminal entries release their byte reference but keep receipt metadata. Unknown outcomes block equivalent retries within this process. Process death loses the ledger: there is no persistent encrypted outbox or cross-restart duplicate guarantee.

Preparation performs no network send. A protected dialog shows account, recipient, caption, file identity, dimensions and size. Confirmation sends the frozen bytes through the shared Session/photo transport with Companion policy, an overall 60-second deadline and ownership checks between chunks and before dispatch. No automatic retry or legacy upload fallback. No mutex is held over network awaits. Lock order when nested is ledger then a short auth-owner check; auth code never acquires the ledger. A request already in flight cannot be recalled.

UI cancellation/navigation frees an unsent preview. GIF receipts bind the pending ticket and hash so selecting the same file again does not let an older receipt clear the new choice. Completion compares the current draft model before clearing text. Message previews decode local bytes only on request and stop on background/navigation. A debug sample confirmation adds a visibly local bubble without invoking native prepare/confirm send. A debug-only instrumentation probe refuses to operate unless logged out and never confirms a send.

## Verification and open gates

See [verification record](../verification/2026-11-29-android-gif-send-intents.md). Shared ledger-to-transport contracts assert exact frozen multipart bytes after the source is changed, client identity, accepted/unknown handling, byte release and no uncertain retry. JVM tests cover ticket/hash draft matching. Both APK variants compile both native ABIs and pass logged-out JNI probes on x86_64. Internal demo cancel/confirm/preview/background flows were exercised.

Authenticated Zalo upload, recipient animation, complete authenticated lifecycle/error recovery, physical ARM64 devices, independent review, full frame-decode budgets, encrypted GIF storage and release signing remain open. Compilation and localhost contracts do not establish server interoperability. Rollback keeps the library/picker and restores the Android GIF send guard; no storage migration is required.
