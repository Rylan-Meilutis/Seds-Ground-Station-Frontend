# Calibration Fit card

The card on the Calibration page draws the selected sensor's calibration:
its points, its fit and its zero. Everything is drawn in **one reference:
the reading the station uses now**, after any re-zero.

## Points and the zero

A station re-zero (**Re-zero…**), the automatic zero before fill or Launch
and a captured zero move only the channel's zero. The fit stays as it was,
so every reading is `base(V) − base(zero)`, where `base` is the fit.

Each point keeps the zero it was captured against, `points[].zero_raw_ref`
(the channel's zero when it was captured). The card and the page's refit
use each point moved into the current zero's reference:
`raw + (zero − zero_raw_ref)`. A point without `zero_raw_ref` (captured
before the field existed) is relative to **where the stored fit reads 0**
(linear: `−b/m`; a polynomial: its crossing nearest the zero). If the fit
does not cross 0 near the points, such a point is used as stored and the
card says so. Before a refit, a manual equation or a capture changes the
fit, points without a reference get the one they have then, so refitting
the same points twice gives the same line.

Capturing a zero with **keep the regression** on moves the points with it
(they keep their references); with it off they stay where they are (their
references move with the zero).

The **drift** is how far the current zero is from the zeros the points were
captured against, on the current fit: `base(zero)` minus the mean of
`base(reference)` over the points. A refit of the same points keeps it;
only points captured at the current zero bring it down.

The card draws:

- **the line**: the live curve `base(V) − base(zero)`. It reads 0 at the
  zero. It is drawn over the whole plot, also below 0, and never flattened.
  A dashed line marks 0.
- **the zero**: a ring labelled "zero" where the line reads 0. It is not a
  calibration point.
- **each point** at its reading moved to the current zero. A point is off
  the line only by its fit residual, and a later zero change moves points
  and zero together.

Above the plot:

- the equation of the drawn line. When the fit does not read 0 at the zero
  it states the intercept after the re-zero with the fit's own intercept and
  the offset `base(zero)`, e.g. `kg = m·V + b: slope 14693.9062 kg/V,
  intercept −34.9573 kg after the re-zero (fit b −28.6865 kg, re-zero
  offset −6.2707 kg), zero 2.3790 mV`;
- "Points moved to the current zero (+0.4268 mV = 6.271 kg since they were
  captured, zero changed on <date>; points without a stored zero are
  relative to where the fit reads 0)": the mean move and the drift, with the
  date of the last re-zero (`zero_changed_ms`) when the station has it;
- "N point(s) drawn as stored, against the current zero: …" for points with
  no reference;
- a suggestion to recalibrate when the drift is larger than the station's
  threshold: `sensors[].recalibrate_offset` from `/api/calibration_config`,
  set in Settings > Ground Station > Loadcells (default 2 kg).

The point list keeps each point's stored reading and known value, with its
**fit residual** (the drawn line at the drawn point minus the known value)
and what its stored reading **reads now** against the known value. Example:
the 2.46 kg point of the 50 kg cell, 2.1049 mV, has a fit residual of
−0.217 kg and reads −4.027 kg now (−6.487 kg).

Code: `src/telemetry_dashboard/calibration/calibration_tab/fit_view.rs`,
`point_ref.rs`. Tests: `fit_view_tests.rs` (the 50 kg, 1000 kg and HTFP
calibrations), `point_ref_tests.rs` (the Pi's file, tares, re-zeros, mixed
points), `tests/calibration-fit-reference-browser.mjs`.
Station side: GroundStation26 `docs/backend/calibration-rezero.md`.
