- Keep incremental redraws when hundreds of moving instances fit in a small window region, such as
  an animated vector overlay. For paired measurements, a frame-profile build can restore the
  previous instance-count fallback with `RUNE_LEGACY_MANY_DAMAGE=1`.
