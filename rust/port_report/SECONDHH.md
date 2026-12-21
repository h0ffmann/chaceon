# SECONDHH

The ww3-gpu fork at `5123f40d`, `model/src/w3iogomd.F90:4622-4863`, computes
the sum and difference interaction factors. Rust builds them once per output grid
in [skewness.rs](../crates/ww3-host/src/skewness.rs) when the requested fields need them.
The frequency and direction loops follow the order in which [SKEWNESS](SKEWNESS.md)
uses the factors. The MetOcean pin has no corresponding routine.

(v) The [smoke comparison](../../docs/log/2026-12-21-ww3-gpu.md) exercised these
factors through the three output fields on the CPU. The CUDA run also wrote the same files. This output calculation stays on the host. No separate timing.
