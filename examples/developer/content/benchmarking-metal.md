---
title: Benchmarking Metal Kernels on Apple Silicon
date: 2026-11-29
summary: Measuring memory bandwidth vs compute utilization with Python and MLX.
publish: true
---

Unified memory removes the PCIe transfer bottleneck, making small-batch inference remarkably fast on laptops.

```python
import mlx.core as mx

def rms_norm(x, eps=1e-6):
    return x * mx.rsqrt(mx.mean(x * x, axis=-1, keepdims=True) + eps)
```
