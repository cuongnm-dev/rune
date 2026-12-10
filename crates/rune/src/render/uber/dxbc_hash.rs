// Written by `cargo run -p rune --example regen_dxbc` on Windows, the one way to regenerate the uber bytecode:
// it also writes the pinned fragments and their hashes (dxbc_pinned_hash.rs), which nothing else updates.
pub(super) const UBER_DXBC_WGSL_BLAKE3: &str = "df402f56ffb52f8f0b958c87c969be0c3e12b498ad825bbe799dfb167fe56a32";
pub(super) const UBER_DXBC_ABI_FNV64: u64 = 0x6b9932e7795ec011;
#[cfg(test)]
pub(super) const UBER_DXBC_HLSL_BLAKE3: &str = "811c98462e2def38ea286c42e6307c7c49d7d2ec91d1d0b2275ee7746c06b5ff";
#[cfg(test)]
pub(super) const UBER_DXBC_DUAL_HLSL_BLAKE3: &str = "a03dd96a792128b49e1893cd4882a7ef7e596817c8a16c546b19b4fb1ccf94e0";
