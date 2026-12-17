# Calibration Fit card

The card on the Calibration page draws the selected sensor's calibration:
its points, its fit and its zero. Everything is drawn in **one reference:
the reading the station uses now**, after any re-zero.

## What a re-zero does to the drawing

A station re-zero (**Re-zero…**) moves only the channel's zero. The points
and the fit stay as they were captured. Every reading becomes
`base(V) − base(zero)`, where `base` is the fit. What the fit reads at the
zero, `base(zero)`, is the **re-zero offset**: after a re-zero of the empty
cell, it is how far the empty reading moved since the calibration.

The card draws:

- **the line**: the live curve `base(V) − base(zero)`. It reads 0 at the
  zero. It is drawn over the whole plot, also below 0, and never flattened.
  A dashed line marks 0.
- **the zero**: a ring labelled "zero" where the line reads 0. It is not a
  calibration point.
- **each point** where it lies on the live curve. For a linear fit the
  point is moved along the reading axis by offset / slope (the change in the
  empty reading). For a polynomial fit it is moved down by the offset. A
  point is off the line only by its fit residual, and a later re-zero moves
  points and line together.

Above the plot:

- the equation of the drawn line. After a re-zero it states the intercept
  after the re-zero with the fit's own intercept and the offset, e.g.
  `kg = m·V + b: slope 14693.9062 kg/V, intercept −34.9573 kg after the
  re-zero (fit b −28.6865 kg, re-zero offset −6.2707 kg), zero 2.3790 mV`;
- "Points shifted by re-zero (+0.4268 mV = 6.271 kg on <date>)", with the
  date of the re-zero (the channel's `zero_changed_ms`) when the station
  has it;
- a suggestion to recalibrate when the offset is larger than the station's
  threshold: `sensors[].recalibrate_offset` from `/api/calibration_config`,
  set in Settings > Ground Station > Loadcells (default 2 kg).

The point list keeps each point's stored reading and known value, with its
**fit residual** (the fit at the stored reading minus the known value) and
what that reading **reads now** (after the re-zero) against the known value.
Example: the 2.46 kg point of the 50 kg cell, 2.1049 mV, has a fit residual
of −0.217 kg and reads −4.027 kg now (−6.487 kg).

Code: `src/telemetry_dashboard/calibration/calibration_tab/fit_view.rs`.
Tests: `fit_view_tests.rs` (the 50 kg, 1000 kg and HTFP calibrations).
Station side: GroundStation26 `docs/backend/calibration-rezero.md`.
