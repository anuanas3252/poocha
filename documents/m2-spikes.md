# M2 spike results

This file records the results of the M2 spikes. A spike is a small
experiment that answers one question before the full build.

## Zeno rasterizer spike (passed, adopted)

- Question: is `zeno` fast and good enough as the glyph rasterizer?
- Test: `crates/poocha-font/tests/zeno_spike_quality_and_speed`
  (in `crates/poocha-font/src/raster.rs` test code).
- Speed: about 20,000 glyph rasterizations per second in a debug
  build. Release builds are faster.
- Quality checks: the rasterized glyph has ink (no empty bitmap), the
  outline fills correctly, and the placement (top, left) is right for
  typical glyphs of the embedded font.
- Decision: adopt `zeno` 0.3.3. The owner approved this.

## egui text spike (passed, with a finding)

- Question: can egui use poocha's font layer for its UI text?
- Result: no. egui (epaint 0.38) shapes and rasterizes text with its
  own font stack. It has its own copy of `harfrust` inside. There is
  no API to plug in an external shaper or rasterizer.
- Impact: the terminal grid uses poocha-render (poocha-font shapes
  and zeno rasterizes). egui draws the UI on top with its own fonts.
  Both look correct, but the UI text does not share poocha's font
  layer. This is acceptable for M2 and later.
- Verified by: the settings overlay, the config error overlay, the
  consent dialog, and the IME preedit display all render text through
  egui. The `poocha` binary runs them on the live window.

## Render thread (deviation, follow-up)

- The PRD sync model gives each window a render thread. In M2 the
  render runs on the main (winit) thread on a redraw request. This is
  simpler and works. A follow-up task moves the render to its own
  thread as the PRD says. The owner should confirm this deviation.
