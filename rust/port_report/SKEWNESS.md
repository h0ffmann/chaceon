# SKEWNESS

The ww3-gpu fork at `5123f40d`, `model/src/w3iogomd.F90:4883-5054`, extends the
spectrum and integrates its moments with the [SECONDHH](SECONDHH.md) factors.
[The Rust translation](../crates/ww3-host/src/skewness.rs) preserves the loop order
and the multiplication order for the fifth power in the tail. The output writer
resets the fields at dry points as in `model/src/w3iogomd.F90:2975-2977`.

(v) The [smoke comparison](../../docs/log/2026-12-21-ww3-gpu.md) requested
`SKW EMB EMC`. Both the raw grid and NetCDF files matched on the CPU.
Drying and rewetting were not exercised ⚠. The CUDA run also matched with this output calculation on the host. No timing.

(v) In the GFS storm run the fork's optimized SKEWNESS calls `powf`
for the half powers. Rust uses `ww3_libm::powf` for these moments.
The one-bit difference in EMB disappeared with this change.
See [W3FLD2](W3FLD2.md) for the command.
