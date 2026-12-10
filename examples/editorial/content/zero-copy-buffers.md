---
title: Zero-Copy Buffers in Practice
date: 2026-12-05
summary: Keeping memory overhead flat with Arena allocators and slices.
publish: true
---

Modern static tooling benefits dramatically from ==zero-copy parsing==[[right] [Borrowing slices directly from the input buffer avoids intermediate heap allocations.]]. Instead of cloning strings for every token, a single contiguous buffer can back an entire syntax tree.

1. Read the source file once into memory
2. Slice tokens with ==lifetime-bound views==[[left] [Rust verifies at compile time that no slice outlives the source buffer.]]
3. Stream HTML directly to disk

```rust
pub fn first_line(input: &str) -> &str {
    input.lines().next().unwrap_or("")
}
```

> [note] Measure allocations before optimizing — simplicity usually wins.
