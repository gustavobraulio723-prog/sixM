#!/usr/bin/env python3
"""Find world-position candidates in sixm-probe.bin.

A candidate is three consecutive floats (f32 or f64) in the same block that are
finite, of plausible magnitude, move smoothly between samples, and cover a real
distance over the recording.

usage: analyze_probe.py sixm-probe.bin [--min-range 2.0]
"""
import struct
import sys
from collections import defaultdict

import numpy as np

KIND = {0: "ped", 1: "ped->ptr", 2: "component"}


def read_records(path):
    data = open(path, "rb").read()
    if data[:8] != b"SIXMPRB1":
        sys.exit("not a sixm probe file")
    pos, recs = 8, []
    while pos + 4 <= len(data):
        (rlen,) = struct.unpack_from("<I", data, pos)
        if pos + 4 + rlen > len(data):
            break  # truncated last record (game closed mid-write)
        p = pos + 4
        t_ms, ped, handle, nblocks = struct.unpack_from("<QQII", data, p)
        p += 24
        blocks = {}
        for _ in range(nblocks):
            kind, tag, addr, blen = struct.unpack_from("<BIQI", data, p)
            p += 17
            blocks[(kind, tag)] = (addr, data[p : p + blen])
            p += blen
        recs.append((t_ms, ped, handle, blocks))
        pos += 4 + rlen
    return recs


def candidates(recs, min_range, dtype, width):
    series = defaultdict(list)
    for i, (_, _, _, blocks) in enumerate(recs):
        for key, (addr, b) in blocks.items():
            series[key].append((i, addr, b))
    out = []
    for key, items in series.items():
        if len(items) < max(8, len(recs) // 2):
            continue
        # only keep samples where the block stayed at the same address and size
        addr0, len0 = items[0][1], len(items[0][2])
        items = [it for it in items if it[1] == addr0 and len(it[2]) == len0]
        if len(items) < max(8, len(recs) // 2):
            continue
        n = len0 // 4 * 4
        raw = np.frombuffer(b"".join(it[2][:n] for it in items), dtype=np.uint8).reshape(len(items), n)
        for off in range(0, n - 3 * width + 1, 4):
            v = raw[:, off : off + 3 * width].copy().view(dtype).astype(np.float64)
            if not np.isfinite(v).all() or (np.abs(v) > 1e6).any():
                continue
            rng = v.max(axis=0) - v.min(axis=0)
            if (rng > min_range).sum() < 2:
                continue
            step = np.abs(np.diff(v, axis=0)).max(axis=0)
            if (step > 60).any():  # > 120 m/s between 0.5 s samples: not a walking/driving position
                continue
            if (np.abs(v).max(axis=0) < 1.5).all():
                continue  # unit vectors / rotations
            out.append((key, addr0, off, rng, step, v[0], v[-1], len(items)))
    return out


def main():
    path = sys.argv[1]
    min_range = float(sys.argv[sys.argv.index("--min-range") + 1]) if "--min-range" in sys.argv else 2.0
    recs = read_records(path)
    peds = sorted({r[1] for r in recs})
    print(f"{len(recs)} samples, {recs[-1][0] / 1000:.1f} s, ped addresses: {[hex(p) for p in peds]}, handle {recs[0][2]:#010x}")
    for name, dtype, width in (("f32", "<f4", 4), ("f64", "<f8", 8)):
        c = candidates(recs, min_range, dtype, width)
        print(f"\n{name}: {len(c)} candidate triples")
        for key, addr, off, rng, step, first, last, n in sorted(c, key=lambda x: (x[0], x[2])):
            print(
                f"  {KIND[key[0]]:<9} tag {key[1]:#06x} @ {addr:#x} +{off:#05x}  n={n}"
                f"  range=({rng[0]:.2f}, {rng[1]:.2f}, {rng[2]:.2f})  maxstep=({step[0]:.2f}, {step[1]:.2f}, {step[2]:.2f})"
                f"  first=({first[0]:.2f}, {first[1]:.2f}, {first[2]:.2f})  last=({last[0]:.2f}, {last[1]:.2f}, {last[2]:.2f})"
            )


if __name__ == "__main__":
    main()
