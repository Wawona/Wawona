# WebSocket PNG nonzero RLE tail regression (2026-12-27)

Source: Wawona/Web #260 base `3d85c42a909056600b8d578fd94747c4c981732c`, encoder blob `5bd5b580944da461e5682f930c33521ecdc28e95`.
Rust 1.100.1, Linux x86_64. Cargo lock unchanged. The existing workspace path dependency
framebuffer-replace was retrieved from its exact public development commit
`5ae418aafcb011153f3fdefa19e8cc741f1918b7`; the product manifest itself does not pin that path.

## Causal proof

Alternating premultiplied BGRA pixels [0,0,0,127] and [128,128,128,255] across a
66x1 frame produce a PNG Sub-filter scanline of [1,0,0,0,127] followed by 260
copies of 128. A DEFLATE distance-one match of length 258 leaves a literal
tail of 128, not zero. Before the correction, the IDAT stream is
`780163646060a86f18050c00cc6b8281`. After it, the stream is
`780163646060a86f18050d00cc6b8281`. The checksum is unchanged because it
covers the intended bytes, and the old stream fails independent decoding.

The same test with only the three fix lines reverted failed in the actual
binary target (exit 101). Restoring the fix passed all 12 binary tests (exit 0).

```sh
cargo test --locked -p wawona-bridge --bin wawona-bridge-host compressed_png_preserves_nonzero_rle_tail -- --nocapture
cargo test --locked -p wawona-bridge --bin wawona-bridge-host -- --test-threads=1
```

Independent decoder cross-check (Python standard library, not a runtime dependency):
```python
import zlib
expected = bytes([1, 0, 0, 0, 127]) + bytes([128])*260
before = bytes.fromhex("780163646060a86f18050c00cc6b8281")
after = bytes.fromhex("780163646060a86f18050d00cc6b8281")
try:
    zlib.decompress(before)
except zlib.error:
    pass
else:
    raise AssertionError("broken stream decoded unexpectedly")
assert zlib.decompress(after) == expected
```

The isolated exact encoder excerpt additionally checked 60 repeated-byte
boundary streams against the independent zlib decoder (48/60 before, 60/60
after). Separate synthetic 1080p encoding microbenchmarks rejected a candidate
optimization because it regressed the solid-color workload; that optimization
is not included here. No browser or physical hardware runtime is claimed.

Raw test logs are alongside this receipt. No runtime dependency or protocol,
ABI, or UI change.
