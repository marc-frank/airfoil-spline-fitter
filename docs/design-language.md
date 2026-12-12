# Logbook: the SplineAirfoilDesigner design language

A fitting session is a logbook: every run is an entry, and the window reads
like a technical drawing laid on it. Ink is the product, greys are the
drawing's construction, and colour appears only where it carries a meaning.

> Ink for the curve and the one action that makes it; pencil and edge
> greys for everything that is not the product; sky and earth for the two
> sides; alert red for what needs you. Nothing else is coloured.

Everything below is implemented in
[`crates/spline-airfoil-designer-gui/src/theme.rs`](../crates/spline-airfoil-designer-gui/src/theme.rs)
(colours, sizes, type, the line grammar, glyphs) and
[`fonts.rs`](../crates/spline-airfoil-designer-gui/src/fonts.rs) (the typeface).
`theme.rs` is the **only** place colours, sizes and radii are defined.
[`tests/design_language.rs`](../crates/spline-airfoil-designer-gui/tests/design_language.rs)
fails if another GUI module sets its own (section 8).

---

## 1. Principles

1. **Ink is the product.** The fitted curve, the text and the primary
   button are ink. Construction, data and references are greys, and a dash
   always means "not the product".
2. **Colour is information.** Sky and earth mean the two sides (alternate
   sections). Alert means "this needs you": a missed tolerance, a failed
   fit, an error, a destructive action. A run within its tolerance draws no
   colour anywhere.
3. **One control height.** Every input and button is 26 tall, and every
   bar row is 30.
4. **Tone and rules, not boxes.** The window is one plane without shadows.
   Regions are told apart by tone (sheet against frame) and 1-point rules.
5. **The layout never jumps on its own.** Region sizes change only with the
   window or by the user's hand; the status line never wraps.
6. **One theme, owned by the app.** The look does not depend on the OS:
   only light or dark follows it, and only while the user leaves it so.

---

## 2. Colour

### Theme setting (Preferences, View > Theme...)

The user picks the **mode** (system, light or dark) and the
**temperature** (-100 cool .. 0 neutral .. +100 warm). Both are saved and
applied live.

- **Greys are lightness values, never hex.** Each grey is an OKLCH
  lightness pair (light, dark) in `GREY_LIGHTNESS`. The temperature tints
  the greys only: hue 250 (cool) or 75 (warm), chroma rising from 0 at the
  centre to 0.012 at either end, brought into the sRGB gamut. At the cool
  end the light sheet is `#F7FAFE`, at the warm end `#FEF9F3`.
- **Sky, earth and alert are fixed** and never tinted.
- **Read the palette at draw time.** Every view takes the `Palette` it is
  given; nothing caches a colour across frames.
- **No flash when switching.** `theme::install` builds both egui `Visuals`
  from the palette and hands them over with `set_visuals_of`; the mode is
  chosen with `set_theme`, and the app's palette follows the theme egui
  actually shows (`ctx.theme()`).

### The six named colours

| Name | Role | Light | Dark |
|---|---|---|---|
| **Sheet** | Reading surfaces: plots, tables, the report | `#FAFAFA` | `#1E1E1E` |
| **Frame** | Chrome: the sidebar, menu bar, status line, toolbars | `#ECECEC` | `#272727` |
| **Ink** | Text, the fitted curve, the primary button, the chosen segment; the focus of a control whose border is the edge grey already | `#1E1E1E` | `#EBEBEB` |
| **Sky** | Odd sections (the upper side): comb, deviation, swatches | `#2370BD` | `#4B95E5` |
| **Earth** | Even sections (the lower side), the same uses | `#926502` | `#BD871C` |
| **Alert** | A missed tolerance, a failed fit, an error, a destructive action. Nothing else | `#9B1207` | `#FE8674` |

In dark the reading surfaces are darker than the chrome, so the plots sit
like sheets in a frame; in light it is the reverse. Dark is designed, not
inverted: the curve is 1.75 rather than 2 (light lines on dark look
heavier), comb teeth are 40 % rather than 35 %, alert is lighter than earth.

### Every token (`Palette`)

| Token | Light | Dark | Use |
|---|---|---|---|
| `field` | `#FFFFFF` | `#171717` | Fill of fields, dropdowns and checkboxes |
| `sheet` | `#FAFAFA` | `#1E1E1E` | Reading surfaces |
| `band` | `#F5F5F5` | `#222222` | Banded rows |
| `hover` | `#EEEEEE` | `#2A2A2A` | A row or item under the pointer, on the sheet |
| `frame` | `#ECECEC` | `#272727` | Chrome |
| `grid` | `#E6E6E6` | `#2E2E2E` | Plot grid: one level, at the major ticks |
| `raised` | `#E1E1E1` | `#313131` | A control under the pointer on the frame; a toggle that is on; scroll tracks |
| `selected` | `#D7D7D7` | `#3C3C3C` | Selected rows and items; the pressed state |
| `rule` | `#D1D1D1` | `#464646` | 1-point separators, axes, field side borders |
| `disabled` | `#9E9E9E` | `#636363` | Labels and glyphs of disabled controls: dim but visible |
| `edge` | `#868686` | `#808080` | Edges that must reach 3:1 (field bottoms, checkboxes, segmented outlines); the focus (a control's border with the keys, as a field's); data rings; polygon dashes |
| `pencil` | `#585858` | `#B1B1B1` | Secondary text, tick labels, knots, control points, the tolerance line |
| `ink` | `#1E1E1E` | `#EBEBEB` | See above |
| `ink_hover`, `ink_pressed` | `#353535`, `#0D0D0D` | `#D1D1D1`, `#FCFCFC` | The primary button and chosen segment under the pointer and pressed |
| `key_hint` | `#B8B8B8` | `#5C5C5C` | A shortcut written on the ink button |
| `key_hint_hover` | sheet at 70 % over `ink_hover` | the same | The shortcut while the button is under the pointer |
| `sky`, `earth`, `alert` | | | The fixed colours above |
| `alert_tint`, `alert_pressed` | alert at 10 %, 18 % | at 16 %, 22 % | Destructive button under the pointer and pressed |
| `sky_tooth`, `earth_tooth` | at 35 % | at 40 % | Comb teeth |
| `scrim` | black at 28 % | at 50 % | Over the main window behind a modal dialog |
| `scroll_thumb` | ink at 16 % | at 24 % | Scroll bar thumbs |
| `ruler_thumb` | ink at 16 %, see-through | at 24 % | The log's overview ruler's thumb, drawn over its ticks |
| `dense_dot` | ink at 60 % | the same | The runs chart's small dots past 500 runs |
| `popup_shadow`, `dialog_shadow` | | | The two elevations (section 4) |

Mixed tokens are mixed in sRGB over the sheet. `Palette::section(i)` and
`Palette::tooth(i)` give a section's colour and its teeth's colour.
Contrast: every text pair is at least 4.5:1, every edge at least 3:1, in
both modes and at both ends of the temperature;
`contrast_holds_at_every_setting` checks it, the shortcut on the button
under the pointer and alert on a destructive button included. The lowest
text pairs are alert on `selected` in dark (4.65) and pencil on `selected`
in light (4.9). Two departures from the design's table keep this:
`alert_pressed` in dark is alert at 22 % rather than 26 % (which gave
4.3), and the shortcut under the pointer has its own `key_hint_hover`
(`key_hint` on `ink_hover` gave 4.4 in dark). The chosen cell of a
choice that is locked or not available is sheet on edge, 3.5:1 in light
and 4.2 in dark: a disabled control, exempt from 4.5:1, kept above 3:1 so
the choice stays readable.

### Plot items

| Item | Drawing |
|---|---|
| The fitted curve | ink, thick (2; 1.75 in dark) |
| The curve while a fit runs, or of a cancelled run (provisional) | ink, long dashed (8 on, 5 off) |
| Chord line | thin chain in rule, from the leading edge (the point farthest from the trailing edge's midpoint) to that midpoint; a reference, never a toggle |
| Data points | 5-point rings in edge, 1 stroke, sheet fill, under the curve; 2-point edge dots where their median spacing on screen is under 6 |
| Control polygon | thin dashed (4 on, 3 off) in edge |
| Control points | 5-point hollow squares in pencil |
| Knots | ticks across the curve, 7 long, medium (1.5), in pencil |
| Comb | teeth thin in the section's tooth colour, envelope medium (1.5) in sky or earth. Compressed by default (`r asinh(v / r)`, r the median of the quantity along the outline) or linear; at the automatic scale the median tooth is 8 points at any zoom; fixed, a tooth is 0.05 chord for each unit of the quantity, the compressed law's r fixed at 1, so one value draws one length in every run. Linear and automatic, a tooth past 64 points ends open: a 3-point gap, then a 4-point cap, and the envelope breaks there |
| Deviation | whiskers and envelope thin in pencil; beyond the tolerance, thick whiskers in alert with a larger tip. The side is the tip: a 4-point dot outside the curve, a 5-point ring inside. At the automatic scale a deviation as large as the reference (the tolerance, else the largest) is 14 points. The tolerance is the shown run's own, for the deviation, the tolerance line, the key and the worst point alike; the settings' only before the first fit and while fitting; fixed, so many times its size. Every deviation uses the same scale, including misses, without a separate length cap in either mode |
| Tolerance | thin phantom line in pencil, the reference length out from the data; shown only with Deviation |
| Junctions (more than one section) | an ink tick across the curve, 12 long, 2; a chip (Micro ink on sheet, rule border, 2-point corners, 16 tall, a label with a tooltip) 16 out along the normal, slid along the curve by up to 24 to keep off the data, inside the outline where the outside has no room in the frame. Where the shown run's own cut put them (`Run::cut`, an inserted junction too), whatever the settings or a sweep's steps cut since. The chip says the continuity fitted there (`App::junction_facts`); where a junction fitted G2 or higher (C2 and C3 too, which hold all that G2 and G3 do) measures a jump in κ (G2) or dκ/ds (G3) past the solver's resolution of their size (`JunctionReport::contradicts`: on a unit chord, more than the square root of `LM_TOLERANCE` times the larger κ, or dκ/ds, of the two sides there, `junction_sizes`, and times 1 where that is smaller; the chord from the trailing edge to the point farthest from it, whatever cut is on screen), its border is alert and its tooltip begins "Fitted G2, but the curvature jumps by 4.20e-01 here.", the jump in the readout's `.2e`, as the measures under it |
| Curvature extrema, inflections | dots with a sheet halo, and rings on the sheet, medium (1.5), in the section colour |
| Worst point | an 11-point ring with four 4-point ticks, pencil, alert beyond the tolerance. A miss shows it whatever is on, with its callout ("Max deviation 1.69e-05, 17 times the tolerance", Micro ink on a sheet halo, a 1-point leader); else it shows with the deviation, the callout on hover |
| Selected points | rows selected in the Points tab: 9-point ink rings (data) or squares (control points) |
| Hover | within 12 points of the curve an ink ring on it; within 6 of a data point its readout ("Point 31: x 0.500587, y 0.072303. Deviation 7.31e-06, outside the curve", the file's decimals, the deviation in chords) on one line, never wrapped; a click selects its row in the Points tab. Of the marks in reach the nearest wins (a ring or a point measured from its edge, the curve from its line); marks within a point of each other are one place, taken in the order worst point, data point, curve, compared run, so the shown run's marks come before a compared run lying on them; a compared run's label under the pointer is that run's |
| The key | a Micro pencil line a scale in use, on a sheet halo, in the frame's corner with the fewest marks (top right first), never over the callout |
| The marked run | a 9-point ink dot ringed in the sheet colour |
| Grid and axes | one grid level, at the major ticks, in `grid`; axes in `rule`; tick labels in pencil; never dashed. In the framed charts (the report's, the runs chart, the load window's preview) a tick label that would overlap one already drawn on its axis is left out (major labels first), and a log axis has one style of label: where any label in view takes the power form ("10⁻⁵"), all do ("10⁻⁴", not "0.0001") |

Sky and earth on a plot mean only the sections (the comb, the curvature
marks); the deviation's side is told by the shape of its tip, and alert
marks the points the fit missed.

**The profile's frame** (`Axes::profile`): the sheet itself, no box;
gutters of 44 (left, shared with the trace; wider where the y labels in
view need it, such as 3000.05, and narrower again with them), 8, 20 and
8; ticks of one level, 1, 2 or 5 times a power of ten at least 48 points
apart, pointing 4 out of the axis lines with a Micro pencil label each;
the axis titles "y/c" and "x/c" ("y" and "x" unless the outline lies at
unit chord and level within 5e-3, by its farthest point from the
trailing edge or with its foremost x at 0 as its designer drew it: a
matter of the titles, as every place and length is in its true chord)
written level at the top and
the foot of the left gutter, "y/c" under the focus line. Another airfoil
of about the size of the one before (neither twice the other) where the
view shows it keeps the view; one elsewhere or of another size (in
millimetres after a unit chord) is fitted.
Autoscale leaves 16 points round the data. F6 or a click gives it the
keys (nothing marks it, so nothing covers the plot): arrows pan 48 points, + and -
zoom about the centre, 0 autoscales. Its keys are not typing: the
window's keys (Delete, undo and redo, paste, Ctrl+A and Ctrl+C in the
Points tab) still work, so picking a point leaves them in reach.
Z (from the log, the profile or the trace) zooms the profile to the
shown run's worst point, a twentieth of the autoscaled width wide, and
the trace to the stations inside that view; the worst point's target
shows while so zoomed. A second Z puts both views back as they were.
The mouse has the same way: on the worst point's target the pointer is a
hand ("Click, or press Z, to zoom to the worst point; Z again goes back")
and a click zooms there. Zoomed with the worst point out of view, a
7-point triangle just inside the plot area's edge points to it, alert on
a miss, else pencil ("The worst point is out of view. Click here, or
press Z, to go there."), and a click on it goes there. Where Z has no
worst point the status line says why (no airfoil, a fit running, a fit
that failed, no fit yet). While the profile is zoomed away from its
autoscale, "Zoomed 20 times" ("Zoomed out 3 times") stands in Micro
pencil on a sheet halo 6 points right of the autoscale icon. A junction
out of view has no chip.

**Drawing order** (back to front): chord, comb, deviation, tolerance,
control polygon, data, compared runs, curve, knots, junctions, curvature
points, worst point, selected points, the probe (an ink ring at the
curve point of its data point, pinned with a 13-point thin ink ring round
it), the key; the hover over all. The curve covers the
data it fits, so a point beside the curve is a deviation worth seeing.

**Compared runs** (`compare.rs`): the selected rows other than the shown
run that hold a fit of its airfoil (runs, and searches through the fit
they ended on); selecting is comparing. At most three are drawn, the
three nearest the shown row in the log (on a tie the one above), and the
key says "3 of 5 selected runs drawn" when there are more. Each is a thin
phantom pencil line 1.25 wide under the shown curve, labelled "run 9410"
("run 9410, cancelled") in Micro on a sheet halo 6 points past its
trailing edge; where the labels do not all fit there (the autoscaled view
leaves the edge little room) they stack 13 apart above the trailing edge,
clear of every curve and point, in the log's order from the top. In the
trace each is a phantom pencil line through its deviations (no stems)
and its curvature, mapped onto the shown run's stations through each data
point's foot, labelled at the right end where the channel has room for
them all (labels the room cannot hold are dropped, all of them), drawn
over the channel's own marks, so no stem or line crosses them. The log's
row under the pointer draws its run in ink; a compared
line under the pointer (within 6 points) gives its row the hover fill
and the tooltip "Run 9410: 2 × 11 control points, max deviation
8.244e-06. Click to show it.", and a click shows it (the selection stays,
so the run shown before is compared now). The title row reads "run 9412,
compared with run 9410 and run 9411" (past three "compared with 3 of 7
selected runs", narrow ", 2 compared"; its tooltip names those drawn and
the selected runs of other airfoils), with a Stop comparing x icon before
Export ("Stop comparing (Esc)"), which selects the shown run alone. Esc:
a popup closes, else the fit is cancelled, else a pinned probe is let
go, else comparing stops. With several rows selected the Report tab
stays the shown run's report (the run the plots show; while a fit runs,
the fit's), and over its title one line in pencil, wrapped, names the
selection and what the plots draw of it, the compared runs as the title
row names them: "5 runs selected; the plots compare run 1 with run 2,
run 3 and run 24; 1 of another airfoil is not drawn". The selection is
counted by kind ("2 runs and 1 search selected", "2 airfoils
selected"); the shown run is marked "(not selected)" where no selected
row holds it (its own, its search's or its airfoil's); past three it
says ", the nearest 3 of 4 in the log"; with nothing compared "the plots
show run 1 alone"; with no run shown (a failed fit) "the plots compare
run 1, run 2 and run 3". With one row selected the title names it and
there is no such line. While a fit runs the selected runs of its airfoil
stay drawn behind the live curve.

### The trace (`trace.rs`)

A recorder strip under the legend strip, exactly as wide as the profile,
its plot areas on the profile's gutters (44 or as the profile's y labels
widen it, and 8), so the two line up.
Two channels over one station axis that runs in the file's order: from
the first point's trailing edge round the nose to the other, so in Selig
order (counterclockwise) from the upper trailing edge to the lower one.
Its side names stand under their sides by the outline's orientation (each
side's where it passes x/c 0.5): of a file listed clockwise the lower
side comes first. A trace
narrower than its gutters (a narrow page in the browser) is not drawn.

- **Stations** are the comb's own measure (`overlays::Stations`): half
  arc length, half turning angle, 0 to 1 over the whole outline, so the
  nose gets about a third of the width. A data point stands at its foot
  on the curve (`FootPoints::curve` and `parameter`; where two curves
  are as near, as at a closed trailing edge, the one the chain has
  reached, so the first point stands at the start and the last at the
  end); before a fit, at the same blend along the data
  (`polyline_stations`). The shape (the stations, the curvature's
  reference, the curvature points) is measured anew with every curve,
  but while a fit runs or a held key steps through the runs at most ten
  times a second: between, the points are placed on the stations last
  measured, and the run shown gets its own once the key is let go.
- **Heights**: each channel (a 16 title line in Micro pencil over its
  plot area) is 64 in a sheet of at least 450, 52 from 370, 48 from 330;
  below, the one last chosen in View > Trace at 48 while the sheet is at
  least 280; the axis row is 30 (`TRACE_CHANNELS`, `TRACE_ONE_CHANNEL`).
  The steps decide how many channels show; the rule above the trace
  (`widgets::drag_rule`, the 1-point rule that was its top line) sets
  their height: dragged, the channels share the room down to the axis row
  equally, the profile giving or taking it and the log keeping its
  height, from 48 to what leaves the sheet its 140
  (`trace::channel_range`); remembered (`panels/trace_height`), a
  double-click gives the steps back. A channel turned off leaves the
  other at that height.
  Where it does not fit it is a Trace tab of the title row, after
  Profile (Profile | Trace | Report | Points), and takes the sheet there
  (with no rule).
  The flat chevron at the legend strip's right end folds it, down, "Hide
  the trace", and unfolds it, up, "Show the trace" (`sheet::HIDE_TRACE`,
  `SHOW_TRACE`): folded, it is neither drawn nor a tab, its room is the
  profile's, the log keeps its height, F6 and Z skip it, and View > Trace
  keeps its channels; remembered (`panels/trace_folded`). A channel turned
  on in View > Trace unfolds it.
  View > Trace turns Deviation and Curvature on and off; with neither the
  log takes the rows the trace would have had (23 at 1500 x 950) and the
  strip has no chevron.
- **Deviation**: zero line in rule; a stem a data point, up outside the
  curve and down inside ("outside" and "inside" in the gutter), pencil 1
  with a 2.5 dot, beyond a largest-deviation tolerance alert 2 with a 4
  dot and an alert-tint wash over its stations once the run has ended
  (while a fit runs a step needs nothing of the user: its stems stay
  pencil, clipped at the channel's edge, with no wash, as the design's
  running mockup draws them); where stems come closer
  than 3, a band per pixel column from the lowest to the highest
  (`STEM_CROWD`). The corridor: phantom lines at plus and minus a
  largest-deviation tolerance; dotted at an RMS target with a thin line
  at the fit's RMS; none for a fixed count. The data's rounding is a 45°
  hatch every 4 in grid. Its legend stands at the right of the title line
  ("Tolerance 2e-05", "Data rounding 3.5e-07", each after its swatch).
  The title's tooltip says what the channel shows ("Deviation of each
  data point from the curve, along the outline: up for a point outside
  the curve, down for one inside."), and names any legend entry that gave
  way to the worst tag.
  The scale is linear: the larger of 1.15 times the largest deviation and
  1.6 times the tolerance; while a fit runs, 1.6 times its tolerance, so
  the corridor stays where it is and the stems come and go inside it.
  After the fit the worst stem gets its tag ("8.24e-06 at x 0.570", Micro
  ink, alert beyond the tolerance, on a sheet halo with a rule border and
  a 1-point leader) in the title line, after the title drawn: over its
  stem, or slid as near it as the line allows with the leader slanting
  down to the tip, so it covers no stem. The tag wins the line (the
  collision order of the plot kit): where it would meet the legend, the
  legend gives way, the data's rounding first, then all of it. Only where
  the title line has no room for it at all does it stand beside the stem
  at the top of the channel.
- **Curvature**: the comb's quantity, titled as the comb names it
  ("Curvature (κ)"), "Compressed scale" at the right. Its values are the
  comb's teeth, sign included, signed by the outline's orientation
  (`overlays::shown_sign`): κ positive where the outline is convex, its
  derivatives along the arc run counterclockwise, the same whichever end
  the points are listed from; the data's own curvature and the readout
  likewise. With a curve the
  title is a dropdown (a drop-down's chevron after it, down closed and
  up open while its menu opens below) of the four quantities:
  choosing one there changes the comb's too, and the comb's popover
  changes the trace's. Before a fit the channel shows the data's own
  curvature, the one quantity there is, and says "Curvature (κ)" whatever
  the comb's choice. The scale is `asinh(v / r)` with the comb's
  reference r on a unit chord (the comb's own where the comb is on); ticks at 0, ±1, ±10, ±100 and
  ±1000 kept 14 apart; the range fits the stretch in view. A 1.5 line in
  the section's colour, long-dashed while a fit runs or for a cancelled
  run; the curvature points as on the profile (dots, rings on zero) with
  that layer on, for κ. The data's own curvature (the circle through each
  point and its neighbours) as 2.5 edge dots: always before a fit, after
  one from the Curvature points popover ("Also show each point's own
  curvature in the trace").
- **Junctions**: a 1-point pencil line through both channels with the
  junction's chip (as on the profile, its caution's alert border too) in
  the curvature channel's title line; while a fit runs, the continuity it
  is fitted with.
- **The axis row**: a rule, 4-point ticks where the outline passes x/c 1,
  0.8, 0.6, 0.4, 0.2, 0.1, 0.05, 0.02, 0.01 and 0.002 on each side (x/c
  measured along the chord from the leading edge, as every place the app
  names, "x 0.570" included: the same in millimetres, moved or tilted) and
  the leading edge (the design's list to 0.02, with the mockup's 0.01 and
  0.002, so the stretched nose keeps labels when it is zoomed to) (labelled 0, the side name "Nose" under it; with a fit too the
  data's leading edge, where a cut puts its junction, not the fitted
  curve's own farthest point), labels in Micro
  pencil kept 14 apart, the nose, 1 and 0.4 kept longest and the finest
  dropped first; the end labels stand inside the axis. Under them "Upper
  side", "Nose" (where x/c is below 0.05) and "Lower side", Base pencil,
  each centred on a fixed place of the outline, so they keep still as the
  view zooms and as a running fit's curve changes: a side's name where
  that side passes x/c 0.5 (the crossing nearest the nose; the middle of
  its stretch where it never does), "Nose" on the 0 tick. Zoomed, a name
  stands as near its place as the part of its stretch in view holds it,
  clear of Whole outline, and none where that part is narrower than the
  word (centred on the stretch's screen middle they read about 0.4 on the
  compressed axis and moved with the zoom and the crossings). The
  stretch in view is its click area: a click zooms to it, the one in view
  in ink; "Whole outline" at the right end while zoomed. An outline that is
  not two-sided keeps its ticks and drops the names.
- **The probe** (`trace::Probe`, app state): one place along the outline
  that the profile, the trace and the Points table show together. It
  stands at a data point: the one under the pointer in the trace (the
  nearest station), on the profile (a data point within 6, or the curve
  within 12 at the data point whose foot is nearest) or in the Points
  table's data (its row). The trace draws an ink hairline through both
  channels there with its readout ("x 0.300, upper side: deviation
  +3.10e-07; κ 0.68", ".2e" as every readout) on a sheet halo; the
  profile rings the point's foot on the curve; its row in the Points
  table has the hover fill. A click on a data point, the curve, a trace
  station or a data-table row pins it and selects that same point in all three
  views. Another point replaces it; re-selecting the same point keeps it
  (including a different cell of that row). A blank plot/table click or Esc
  clears the pin and data selection. A popup takes Esc first.
  While pinned, the profile adds a 13-point thin ink ring, the trace a 6 x 4 ink
  triangle on the station axis pointing down to the hairline and a
  pencil hairline where the pointer is, and the Points table brings the
  row into view. Table ranges retain their cell selection and show their
  selected stations as thin ink lines in the trace, with one active probe
  anchor. Control-point rows keep their own identity and never select data
  stations. A pin keeps its station and stands at the data point
  nearest it in whichever run is shown, so a place is compared from run
  to run; it stays when the trace is not drawn. The wheel zooms the stations
  about the pointer with the zooming glide, a drag pans, a double-click
  returns to the whole outline; the profile stays. The context menu's
  "Show this place on the profile" zooms the profile to a tenth of the
  chord there (from the Trace tab, the sheet turns to the profile). F6 a
  second time gives the trace the keys (in the Trace tab the first time),
  unmarked, as the profile: Left and Right step the pinned point, Home and End the first
  and last, 0 to 3 the whole outline and the three stretches.
- **States**: no airfoil, not drawn; before a fit "Fit the airfoil to
  measure each point's deviation along the outline." and the data's
  curvature; while fitting, each step's deviation as it comes, from its
  own foot points placed on the stations last measured, while the shape
  (stations, reference, axis, curvature line) is measured at most ten
  times a second, so the trace does not slow a Detailed fit; cancelled,
  "Deviation of the last step"; failed, "The fit failed, so there is
  nothing to measure." in each channel and a readout of the place alone
  (the profile without a curve, the verdict "Failed" with its cross, and
  no run shown: Export and the Save items are dimmed, the state line
  says "No run shown", the log marks no run; until another run shows or
  a fit starts).

---

## 3. Type

**One family: B612**, Regular and Bold, embedded (`assets/fonts`, with
its licence `OFL-B612.txt`) so the app looks the same on every system and
in the browser. Airbus commissioned it for cockpit displays to keep easily
confused characters apart at small sizes: s1223 against e387, 1e-06
against 1e-08.

- **No monospace anywhere.** B612's digits are tabular (one advance,
  0.65 em), so numbers line up without a code face; `digits_are_tabular`
  checks every size. egui's `Monospace` style points at B612 too.
- **Coverage.** B612 has every sign the app writes (κ Δ ∫ µ × ° ² ³ − ⁻ ≤ ≥
  → ← –); `b612_has_every_sign` checks it without fallbacks. egui's own
  fonts stay last in each family as a safety net.
- **The scale** (`typeface`): five sizes.

| Name | Size | Line | Weight | For |
|---|---|---|---|---|
| `MICRO` | 10 | 13 | Regular | Tick labels, notes under fields, readout labels |
| `BASE` | 11 | 15 | Regular; Bold for names | Labels, values, cells, column heads, menus, buttons, tabs, tooltips, the status line |
| `READING` | 12 | 18 | Regular | Sentences meant to be read; result readouts |
| `TITLE` | 14 | 18 | Bold | The airfoil's name, a report's title, dialog titles |
| `DISPLAY` | 18 | 24 | Regular | The empty window's one line |

- **Bold is for names only**: the airfoil, a report's run title, section
  heads. A current tab, a sorted column or a chosen segment never turns
  bold, so switching never changes widths. No italic, no letter spacing.
- **Numbers** take the decimal point of the system locale and no group
  separators: format with `spline_airfoil_designer::formatting::number`, never a bare
  `format!`. Small or large values are written in e-notation (`1.23e-05`).
  Values spanning decades use `widgets::scientific_field` (1-2-5 steps).

---

## 4. Space, lines and shape (`theme::size`, `theme::Line`)

**The spacing scale**: 2, 4, 6, 8, 12, 16. Use the named gaps, not
numbers.

| Token | Points | Between |
|---|---|---|
| `CONTROL_GAP` | 4 | Controls in a row; parts of one composite control |
| `CELL_PADDING` | 6 | Inside a cell, a field or a dropdown |
| `LABEL_GAP` | 8 | A label column and its control; a caption and its content |
| `INSET` | 12 | Content from its region's edge; between sections |
| `WIDE_GAP` | 16 | Between tabs and between columns of facts |

**Heights.** `CONTROL_HEIGHT` 26: every button, field, dropdown, segmented
choice, checkbox row, menu item and icon button (26 x 26). `BAR_HEIGHT`
30: a bar row, one control and 2 above and below. Menu bar 28, status line
26, table rows 22. A checkbox is a 14 box and its text, standing in a row
26 tall (`check_row`); the box and text are its hit area, so it also fits
a 22 table row. Glyphs sit on a 16 grid.

**The settings grid.** The sidebar's rows share two columns measured in
B612 (`SettingsGrid`, checked by `the_settings_grid_follows_b612`):

| Inset | Label column | Gap | Control column | Gap | Trailing slot | Inset |
|---|---|---|---|---|---|---|
| 12 | 92 (the widest label, rounded up to 4) | 8 | 188 at the least width, and every point above it | 4 | 26 | 12 |

The least sidebar width is their sum, **342**. The grid is computed, not
typed: `SettingsGrid::of` measures it once, when the fonts are in place,
from `SETTINGS_LABELS` and `SETTINGS_CHOICES`, and the dialogs' form rows
(`widgets::form_row`) lay their label column out from it. Every row of
the settings column takes its three parts from `SettingsGrid::row`: the
sidebar lays its rows out only through `Form::row` (which checks that
the label is in `SETTINGS_LABELS`, paints it and the row's tick, and
gives the label column, control column and slot) and its choices only
through `choice` (`the_settings_grid_measures_the_sidebar` checks that
it uses nothing else, and that only sweep toggles stand in a row's
slot). A new or longer label so widens the grid, and the columns stay
aligned. One choice is not measured into it: Live preview
(`FIT_AREA_CHOICE`), whose three cells at 8 each side would take 204 and
widen the column past 342, so that the legend strip's names would no
longer fit at 1366 x 768. Its cells share the control column equally as
every choice's do, and at the least width each holds its label whole
with at least 4 each side (about 5), which `the_settings_grid_follows_b612`
checks.

Three rules of the owner's hold for the settings column (section 7.1 of
the design):

1. **Every settings control has the same width.** One control column,
   with one left and one right edge, for every row.
   - **What fills the control column**, from edge to edge: number and
     text fields with their steppers (with or without a sweep icon
     beside them), the Step row of a sweep, sweep pairs ("[start] to
     [end]": "to" in pencil, centred in a 20-wide gap, the two ends
     sharing the rest), segmented choices (their cells share the width
     equally), the continuity matrix, the junction chain and the Live
     preview choice.
   - **Checkbox rows** start on the control column's left edge and have
     no right edge to keep. A checkbox never follows a field in its row:
     Auto has a row of its own under the tolerance field, its label
     column empty, with the source of the value under it in a Micro
     pencil note (`Form::note`: "One unit of the file's last decimal",
     "Set by the noise of the points" or "One millionth of the chord",
     from `airfoil::default_tolerance_and_source`). Checked, the field
     shows the derived value in pencil (`widgets::derived_value`), in
     chords of the airfoil as the typed one is.
   - **Notes** start on the control column's left edge and wrap at its
     right edge, never cut short.
   - **The trailing slot** (26) holds only icon buttons: a row's sweep
     toggle (|←→|), the head's hide icon and the Airfoil block's open
     icon. A row without one leaves the slot empty rather than widening
     its control.
2. **Fit spline is the last control.** The Fit area closes the column:
   the plan line, Live preview (a settings row: label, and the segmented
   choice Minimal | Moderate | Detailed across the control column, as the
   log's Rows | Columns | Chart, one Tab stop that Left and Right move, live
   while a fit runs, which follows it at once), then the primary button
   Fit spline at the very bottom. Fit spline spans the label and control columns (12 to
   300 at the least width), so it ends on the same right edge.
3. **The convergence chart stays viewable after a fit.** It is the first
   thing in the report column's Solver group, open by default, for every
   run (from its stored loss history), and live while fitting.

`every_settings_control_ends_on_one_right_edge` checks the first rule in
the window, at 342 and at 420 with every kind of row showing, and
`fit_spline_is_the_last_control_under_live_preview` the second.

**The column, from the top** (`sidebar.rs`):

- **Top row** (30): "Fit settings" in Base Bold, Restore default
  settings (`Glyph::Reset`, as Preferences' resets, named "Restore
  default settings") and 4 to its right Load settings (an icon, named
  "Load settings") ending on the control edge, the hide chevron in the
  slot. Load settings dims where the fields already hold the selected
  run's settings. Restore default settings sets every fit setting to the
  value the window starts with on a first run (`Settings::default`: Auto
  checked, every sweep off; not Live preview or the airfoil) as one undo
  step, with the rules after, as a run's settings are loaded; it asks
  nothing, since Undo takes it back ("Set every fit setting to its
  default (Ctrl+Z takes it back)"), and says "Restored the default
  settings." It dims where the fields already hold the defaults ("These
  fields hold the default settings") and while a fit runs ("Cancel the
  fit first (Esc)"). At the least width the name keeps its room left of
  both icons.
- **State line** (Micro pencil, at most two lines, as wide as the
  controls): "Same as run 9", "Differs from run 9 in degree and
  smoothing" (up to three fields, then "and 2 more"), "No run shown";
  while fitting "Fitting with these settings. Esc cancels." The row
  compared is the shown run, or where the shown run is a fit of a
  tolerance search, that search ("Same as search 4": the fields hold a
  search's settings), whichever row is selected. Only fields the
  settings show as used count, and a field that sweeps always differs
  (the next fit is a sweep). Each row that differs has a 2 x 12 ink tick
  centred in the gap before its control, saying "Run 9 used 25" on
  hover. Load settings dims where the fields hold the selected row's
  settings, compared or not.
- **Airfoil block**: its head (30) with Open (a folder icon, named
  "Open...") in the slot; the name in Title Bold on an 18 line, the
  file's first line and "1,161 points, 6 decimals" (`format_count`) in
  Base pencil on 15 lines, each one line. Empty: "No airfoil loaded" and
  "Open a .dat file or a project (Ctrl+O)".
- **Sections Goal, Curve and Solver**: a head (30) with the chevron and
  the title in Base Bold; closed, the section's values in pencil from the
  control column's left edge ("Solver  VarPro LM, uniform knots,
  smoothing 5e-12"). Where they do not fit, the head says them in short
  ("VarPro LM, uniform, smoothing 5e-12", "Degree 5, 2 × 10, G3"), every
  value kept; only then is anything cut with an ellipsis, and they are
  whole on hover. The whole head opens and closes it, in 120 ms (cubic
  ease-out; at once where the browser asks for reduced motion), also
  while a fit runs; with the keys it shows the focus border. Each is remembered
  (`settings/open/<name>`), open by default. Rows are 26 tall, 4 apart;
  10 under the last row; a rule between sections.
  - Goal: Goal, Target, the tolerance field named by its metric, Auto,
    and Auto's note. With Direct LSQ, Goal and Target dim and say "A
    tolerance search needs VarPro LM (Solver)" over the label and the
    control alike; with a fixed count Target, the tolerance and Auto say
    "Only a tolerance search has a target and a tolerance: choose
    Tolerance (Goal)".
  - Curve: Degree, Control points (Start count in a search), Bézier,
    Sections, Continuity (the matrix), Per junction (the chain, VarPro
    LM), Corners and its note.
  - Solver: Optimizer, Knots, Knot spacing, Smoothing (with its Step row
    while swept) and Junctions, or with Direct LSQ Parameterization and
    Junctions.
- **The continuity matrix** (`widgets::continuity_matrix`): G0 to G3 over
  C0 to C3 across the control column, 2 x 26; a cell sets the order and
  the kind. With Direct LSQ the G row dims ("Direct LSQ joins sections
  parametrically"); with one section the whole matrix ("One section has
  no junctions"). It is one Tab stop: with the keys its outline turns
  ink (it is the edge grey already), Left and Right move the order and Up
  and Down the kind. A
  segmented choice is one stop too, with Left and Right.
- **The junction chain** (`chain.rs`): a line for each section, in its
  side's colour (sky, earth, as the plots), its number in a gap at its
  middle; between them a 26-tall chip a junction with the continuity the
  next fit gives it (a 1.5 ink border where it is set apart from
  Continuity; G0 in pencil, set by the rule, where Corners joins a
  junction on a corner of the data, which its tooltip says), a gap of 4
  each side, its place under it in Micro ("nose", "x 0.400"); a chip
  shows the keys by its border in the edge grey (one set apart keeps its
  ink border and is raised instead). A chip opens a popover, "Junction at the nose",
  with the matrix and "Same as Continuity (G3)"; a fit starting closes
  it. Past the width, a last chip "+4 more" lists the rest (only the
  chips that fit are laid out, so thousands of junctions cost no more).
  The Per junction setting always holds one valid entry a junction, or
  none for "as Continuity"; an entry that is Continuity's follows it, and
  a section count resizes it, under either optimizer. A change that sets
  the entries themselves (a run's settings loaded) keeps them as set;
  text the chain cannot show is neither restored nor fitted.
- **Sweeps**: the sweep icon in the slot; swept, "[start] to [end]"
  fills the control column. In a tolerance search the count's icon dims
  ("A tolerance search sets the count itself"). Turned off and on again,
  or after a sweep ended, a sweep takes its last end (and step) back
  (`IntSweep::last_end`, `FloatSweep::last_range`, for the session).
- **The Fit area**: rule, 9, the plan line (Micro pencil, at most three
  lines, as wide as the controls), 6, Live preview, 4, Fit spline, 8. It
  takes its content's height on the frame the content changes (the frame
  is laid out again), so a plan line grown to two lines never covers Live
  preview for a frame.
  The plan line says what Fit spline will do (a sweep: how many fits or
  tolerance searches, every setting they use, the swept ones as ranges
  and the others as values, "23 fits: control points 8 to 30, degree 5,
  2 sections, G3.", and how many the sweep's rule leaves out), or while
  running what the
  job does ("Tolerance search: fit 4; the last fitted 2 × 23 control
  points with a max deviation of 1.20e-05.", "Fitting the 5th of 23:
  degree 5, 12 control points. Lowest RMS deviation so far 6.65e-05.",
  "Fitting e387, the 3rd of 12 airfoils.").
  Fit spline is a split button: its chevron part, a control's height wide
  at its right, opens a menu of Fit all {n} airfoils and Fit the {k}
  selected airfoils (as the Fit menu's items, each saying why it is not
  available) above it, over the settings (below only where the window
  leaves no room above), so its chevron points up closed and down open;
  the two parts are as wide as the column's controls.
  While a fit runs, Fit spline's place holds the
  busy button (`widgets::busy_button`): Cancel on a raised track with how
  far the job is at its right ("12 evaluations", "searching, fit 4",
  "5 of 23"; a sweep or the fits of several airfoils fill the track with
  ink as their fits end), "Cancelling..." once cancelled; its tooltip
  names what it stops ("Stop fitting the airfoils (Esc)"). Esc cancels
  too. A single fit stops at once; a job of several fits (a sweep, the
  fits of several airfoils, a tolerance search) asks first, "Cancel
  fitting" (section "Dialogs"), and goes on meanwhile.

### The frame (`sheet.rs`, `report.rs`)

From top to bottom: the menu bar (28); the body; the status line (26).
In the body:

- **The settings column** at the left, 342 by default and at least, up
  to 420 (`SIDEBAR_MAX_WIDTH`), remembered; Ctrl+B folds it to a 28 rail.
  Its head row (30) says "Fit settings" with Restore default settings,
  Load settings and the hide chevron at its right; the Fit area (plan line, Live preview, Fit
  spline) is pinned under the scrolling form. The form's scroll bar
  floats in the column's right inset, so the form keeps its width
  whether it scrolls or not and its controls end on the Fit area's
  right edge either way.
- **The sheet** across the top of the rest: a title row (30, frame) with
  the airfoil and the run, and the Export icon (a tray with an arrow out)
  whose menu holds the three exports; the profile; the legend strip (30,
  frame): the toggles are the legend. Each is its 16 x 12 swatch and its
  name; on, raised with an ink label and the swatch in colour (under the
  pointer, `selected`, a step further); off, no fill, a pencil label and
  the swatch in the edge grey; disabled while no curve is shown or fitting
  (nothing to draw on), the label and the swatch's outline in `disabled`,
  the arrows still live. Hollow marks of a swatch are filled with the
  toggle's own fill. Curve, Curvature
  comb, Curvature points and Deviation have an arrow a point away that
  opens their popover (Curve: Density; comb: Quantity, Law, Scale, Fixed
  scale, Density; Curvature points: the data's own curvature in the
  trace; Deviation: Scale, Fixed scale; every control as wide). The
  strip stands under the profile, so a popover opens upward, over the
  profile, its left edge on its arrow's (its right edge where the window
  ends first; downward only where the window leaves no room above, as at
  the smallest window with the log dragged tall). The arrow's chevron
  is a drop-down's: closed, it points the way its popover opens; open,
  back toward the arrow. The side is where egui
  places it this frame for the size it had when last shown (a popover
  never shown yet is laid out once, unseen, so the arrow knows). At its
  right end, while View > Trace has a channel on, the chevron that folds
  and unfolds the trace, 8 apart from the toggles as the log's own
  chevron is (its room kept before the names are measured). Under the legend strip, the trace (below). Where
  the names do not all fit, every toggle shows its swatch alone with its
  name in its tooltip: never a mix, never a second row, so the strip
  never scrolls (the names fit from 1366 x 768).
  With nothing loaded the whole sheet is the invitation instead: "Start
  with an airfoil" (Display), the three ways to start with their keys,
  the drop line and up to five recent files with their folders, which the
  keys 1 to 5 open (never behind a dialog). The report column beside it
  only says what it is for: the invitation is the one action offered.
- **The report column** at the sheet's right where it leaves the profile
  at least 640 (`PROFILE_MIN_WIDTH`): 280 wide, 320 in windows of 1440 and
  more, dragged from 240 to 480 and remembered; the 1-point rule at its
  left is its own, so it shows from a window of 1262 (342 + 280 + 640).
  It folds only where the smaller of the user's width and the default
  does not leave the profile 640; a column dragged wide narrows first
  (`App::report_column_width`). View > Report column hides it. Its tab
  row has Report and Points, the copy icon and the hide chevron. Where it
  does not fit, Report and Points are tabs of the title row (Profile |
  Trace | Report | Points, Trace where the trace does not fit under the
  profile), and the short verdict stands beside the run. The tabs
  and the icons keep their room; where the row is still too narrow the
  run drops first, then the verdict keeps its lamp and first word, and
  only then is the name cut short. View > Fit report (Ctrl+R) shows the
  column, or picks the Report tab where it is folded; without a fit the
  report says how to make one.
- **The Report tab** heads with the run, what it is and its verdict
  (with several rows selected, under the line that names them; see
  comparing runs above). The
  header is not pinned: it is the first part of the content and scrolls
  away with the groups, at every height, so the groups and the
  convergence chart get the whole column. The report's charts sit in a page
  that scrolls: the wheel scrolls the page, Ctrl+wheel zooms a chart
  (`View::in_page`). Each report chart is as tall as what `show_plot`
  keeps round its plot area (the insets, the band above it, the tick
  labels and the x title under it) and a plot area that holds its turned
  y title whole and three major ticks 48 apart (`plots::chart_height`):
  about 170 for the convergence chart, 183 for the shape chart, whose
  "Percent of the chord" is the longer. The shape chart's key (a 20-point
  sample of each line, 8 before its name in Base pencil, 16 between
  entries, `size::KEY_SAMPLE`) stands in the band above the plot area,
  ending at its right edge, so it never covers the curves; where one row
  does not fit, the band grows a line for each row more.
- **The log** across the full width under the sheet, past a draggable
  1-point rule (`widgets::drag_rule`, a 6-point grab): about 48 % of the
  body in whole rows (`LOG_SHARE`), dragged and remembered, a double-click
  resets it; dragged above the sheet's minimum (140) the sheet folds to its
  title row. It is sized in whole rows of 22 under its top row (30), its
  heads (34) and the sideways bar (8): `LOG_FIXED`. What it holds is
  below, under "The log".

Every size is worked out on every frame from the window and the drags,
never from content. The least window is 880 x 420 (`MIN_WINDOW`).

### The status line and the message log (`messages.rs`)

- **The status line** (26, frame, a rule as its top pixel) is one line
  that never wraps: a long message ends in an ellipsis and shows whole on
  hover. Three kinds of message (`messages::Kind`): ordinary, in pencil;
  a problem (a tolerance missed, a solver that did not converge), its
  lamp, then ink text; an error, the alert cross, then ink text, and the
  error chime (`App::fail`). The glyph carries the colour; the text stays
  ink, for reading.
- **At its right**: the message log icon (three lines, named
  "Messages"), with the count of errors not yet seen in alert Base Bold
  beside it; the size grip in the corner when the window is not
  maximized; the chevron that shows a hidden log.
- **The drop overlay** (`App::drop_overlay`): while files are dragged
  over the window, a 2-point ink inset frame round the body (pencil while
  a fit runs or when a drop would open nothing) and one Base ink line
  centred on the sheet on a level-1 box: "Drop to open e387.dat", "Drop
  to open 12 airfoils", "Drop to open the airfoils in uiuc", "Drop to
  open 3 files: the project, library.splineairfoil, opens alone", "Cancel the fit (Esc) to
  open files", or the type refused ("Cannot open .txt files. ..."). A
  drop is never ignored silently: refused, the status line says why.
- **Progress has one home, the Fit area.** The status line announces a job
  and says how it ended, in the action's own words: "Fitting e387: 2 × 11
  control points, degree 5, G3 continuity", "Fitted e387: 2 × 11 control
  points, max deviation 8.24e-06, missed 2e-06, in 6 ms" (where a section
  at a corner takes fewer, each section's: "13, 12 control points"),
  "Fitted 23 runs in 3.80 s. Lowest RMS deviation 5.49e-07 at degree 5, 30
  control points, now in the fit settings.", "[3/12] Fitting e387...",
  "Fitted 1,597 airfoils in 4m 12s (3 failed). The message log lists
  them.", "Cancelled after 1m 5s: 40 of 1,600 airfoils fitted",
  "Cancelled e387 after 31 evaluations".
- **The message log**: a level-1 popover over the line's right end, 520
  x 320 (smaller where the window leaves less above the status line):
  "Errors only" and the copy icon in its top row, then the session's last
  200 messages, newest first, each with its time (pencil) and glyph,
  wrapped under itself. The failures of a sweep or of the fits of several
  airfoils land here one line each ("e912 has 3 points, too few for 6
  sections. Lower Sections to 2 or fewer."; `App::log_error`) and the
  job's end counts them once; where the log no longer keeps them all, the
  end says how many it lists ("The message log lists the last 199.").
  The icon counts the errors the log holds that are not seen yet: the
  same error said again is one line and counts once. Opening it marks the
  errors seen; Esc or a click elsewhere closes it, and while a job runs
  Esc closes an open menu or popover first, the next Esc cancels. Copy
  gives a line per message, its time, kind and text tab separated.
- **What it says**: an action and its result use the same words, the
  verb then its object, no colon after the verb: "Created naca2412: 161
  points in 2 sections of 81", "Opened library.splineairfoil with 3
  airfoils and 120 runs", "Saved C:\data\e387.splineairfoil", "Could not copy the fit
  report: ...". What the import of an older project changed lands in the
  message log one line each. The library's words for a setting the
  column keeps ("num_sections must be >= 1") are said as the column says
  them ("Sections must be 1 or more"). Nothing is said at the start.
- **Wording**: one-line statuses have no final period; messages of more
  than one sentence end each with one. A name comes first and the error
  after it in lower case where its first word is a plain word
  (`messages::lower_first`): "Cannot open library.splineairfoil: the
  file is not a project file".

### Notices and adjustment notes (`report.rs`, `sheet.rs`, `settings.rs`)

- **A notice** says what a run needs from the user and offers what to do
  next, each a fix known to work, as secondary buttons (`report::Notice`,
  `NoticeAction`). It stands in the Report tab under the verdict: a
  3-point alert bar at its left (`NOTICE_BAR`), its text in Reading ink,
  the buttons under it in whole rows. The notices:
  - a missed tolerance: "Search 3 did not reach 2e-06. The fit it ended
    on, 2 × 11 control points, is 8.24e-06 off near x 0.570, lower
    side.", and what stopped the search; [Show the point] picks the
    worst point and shows it on the profile, [Use 1e-05 as the
    tolerance] sets the next 1-2-5 step the fit already meets (never
    below the data's rounding);
  - a tolerance below the data's rounding: [Use Auto tolerance];
  - a cancelled fit: [Fit again], which loads its settings (the
    search's, for a fit of a search) and fits them;
  - the fitted curve of the shown run, its points at unit chord (within
    5e-3, as the load window normalizes and aligns them), whose chord
    does not run from (0, 0) to (1, 0) by more than the data's rounding:
    one sentence naming the fitted curve first, only the clauses that
    are off, then the scope, "On the fitted curve, the nose is 4.6e-04
    from (0, 0), the chord is 0.246 degrees off level and 1.00047 long.
    This moves this run only."; [Normalize and align to curve], whose
    tooltip says what it does ("Transform this run, its curve and its
    data together, so the fitted curve's nose lands on (0, 0) and its
    trailing edge on (1, 0). Other runs and the airfoil's points stay as
    they are."), shows that run alone on its curve's chord (its nose,
    the curve's point farthest from the midpoint of its ends, on (0, 0),
    that midpoint on (1, 0)), and the status line says what was done
    ("Run 3 normalized and aligned to its fitted curve."). Points in
    their own units get none: the numbers would only say the outline is
    not normalized. It comes last: a fix of the fit comes first.

  A transformed run is no problem, so it has no notice: its report says,
  where the notice was, after the verdict, in Reading ink without the
  alert bar, "Normalized and aligned to its fitted curve. The airfoil's
  points are unchanged; this run shows them moved with it.", with
  [Revert] (secondary, its tooltip "Show this run as fitted, on the
  airfoil's points as they are.") under it.

  A fit that failed has no notice: its verdict says it. A cancelled fit's
  notice adds what its verdict does not say: "Fit again runs these
  settings from the start."; the "what this run is" line of a cancelled
  search says it was cancelled on this fit. [Use ... as the tolerance]
  and [Use Auto tolerance] set the shown run's settings (its search's,
  for a fit of a search) with that tolerance, as one undo step, so that
  the next fit is that run again. With the report column folded the
  first notice floats over the profile, inside its axes at the top left
  (level 1, at most 520 wide with its frame, `NOTICE_MAX_WIDTH`, its text
  cut at three lines and whole on hover; not shown where it would leave
  its text less than `NOTICE_MIN_WIDTH`, nor where the plot's frame is
  too short to hold it whole, so it never covers the legend strip or the
  trace, `report::notice_height`). It never pushes the plot: the
  frame and axes stay, and the profile's automatic range keeps the
  notice's band clear above the airfoil (`View::clear_below`), so it
  covers none of the curve. A view the user zoomed or panned (or Show the
  point) is theirs; its autoscale keeps the band clear. The plot's key
  takes a corner clear of the notice.
- **An adjustment note**: where the rules that keep the curve fittable
  change a field beyond the user's edit, a Micro pencil note under that
  field says so in the words of the edit, until the next edit: "Raised
  to 5 for G3", "Lowered to G2 for degree 2", "Raised the sweep's end to
  8 for G3" (`Settings::settle_noting`). The status line announces it
  too (the field may be scrolled out of view), as an ordinary message
  ("Continuity: lowered to G2 for degree 2"), which the message log
  keeps. Undo
  takes back the edit and its adjustment as one step, and the note with
  them. Bézier's pairing of the degree and the count is what Bézier
  means, not an adjustment, and has no note.

### Menus (`app.rs`: `MenuLayout`, `menu_items_style`)

- **The menu bar** (28, frame): File, Edit, Fit, Runs, View, Help, each
  with its access key underlined (Alt and the key opens it; the key alone
  chooses an item of the open menu). The version and a newer release
  stand at its right end.
- **A menu** is the level-1 surface (sheet, a rule outline, 4 corners,
  the level-1 shadow), 4 above and below its items. Items are 26 tall:
  a check column of 16 at the left, the text in Base ink, the shortcut
  right-aligned at one shared edge at least 32 from the longest text, in
  Base pencil; a submenu's chevron in the shortcut column. Under the
  pointer or with the keys an item is raised; pressed, selected.
  Separators are 1-point rules with 4 above and below.
- **Not available**: the text, shortcut and underline in `disabled`, and
  the reason in the tooltip ("Cancel the fit first (Esc)", "Select runs
  in the log first"; in a browser without folder access "Needs Chrome or
  Edge, which can open folders and files directly"). Items that change
  data are not available while a fit runs, Fit spline among them, with
  the same reason. View > Report column is not available where the
  window is too narrow for the column (its check keeps the choice for a
  wider window; the Report tab holds the report). The sizes are
  `theme::size::MENU_*`.
- **An item does what its shortcut does**: Fit > Load settings loads the
  run Enter in the log loads (the shown run's, else the one selected;
  `App::settings_row`). Ctrl+S and Ctrl+Shift+S save also from a field
  being typed in, which gives up the focus and commits its text first,
  as for Ctrl+Enter. While a fit runs, Ctrl+E is refused as File >
  Export CAD and the Export icon are, and says why on the status line
  (the fit kept is the one before, no longer the one on screen); so are
  the saves of the fit. The browser's menus name the shortcuts the page
  receives (Ctrl+Shift+S; Ctrl+F and Ctrl+R, which `web/fs.js` keeps from
  the browser, as it keeps F1 and F6), not those the browser keeps
  (Ctrl+N, Ctrl+Shift+N).
- **Access keys**: each item keeps its place and key, except where two
  items of a menu shared one: View's Sidebar keeps S, and Scrolling and
  zooming... takes Z.
- **Contents**: File as before, Save splines of the selected runs...
  after Save spline (not available with "Select runs in the log first",
  or in a browser without folder access; available while a fit runs, as
  it writes the runs the project holds), Save project as with Ctrl+Shift+S and,
  after it on the desktop, Export runs as Parquet... (not available
  without runs: "No runs yet: fit an airfoil first", nor while the last
  export still writes: "The runs are still being exported"; the browser's File
  menu leaves it out, as the page has no Parquet writer, rather than
  dimming it); Edit:
  Undo and Redo naming their step ("Undo control points 25 to 30"),
  Restore deleted runs with what it brings back ("Restore 3 deleted
  runs"), Copy selected runs (Ctrl+C), Delete selected runs (Delete),
  Paste airfoil, Remove airfoil from project; Fit: Fit spline
  (Ctrl+Enter), Fit all {n} airfoils and Fit the {k} selected airfoils
  (not available with "No project yet: open an airfoil first (Ctrl+O)",
  "The project holds one airfoil", "Select runs or airfoils in the log
  first", or while a fit runs), Cancel (Esc), Load settings (Enter),
  Restore default settings (R; not available with "These fields hold the
  default settings", or while a fit runs), Live preview
  (Minimal, Moderate, Detailed); Runs: Filter runs (Ctrl+F), Clear all
  filters, Invert filter, Next and Previous run that needs attention
  (F8, Shift+F8; disabled with "No run needs attention"), Rows, Columns
  and Chart (R, P, C; P pivots between Rows and Columns), Only
  differences (the Columns view's), Shown columns (the column heads' menu
  has it too); View: Fit report, Sidebar,
  Project explorer, Trace, Report column, Theme... and Scrolling and
  zooming... (both open Preferences at their section); Help: Keyboard
  shortcuts (F1), Check for updates, Check when the app starts (the
  desktop), About

### The log (`log.rs`, `profiles.rs`)

The design's section 7.4. What the rows are made from (the filter, the
sort, the counts, the lamps, the columns' widths and the ruler's ticks)
is worked out when they change (`App::table`, kept as `log::Table`), not
on every frame: a library has 12,407 runs. Each row's cells are written
once for what the row is made of (`log::RowCells`: the run and its
airfoil, a search with its fit, an airfoil with its best run, held
weakly, so a run put anew in its place is another) and measured once
(`log::CellMeasures`), so a filter typed, a sort, Only differences, a
hidden column or a run added writes and measures no other row again;
the ruler's ticks are worked out when the rows, the selection or the
track's height change. The chart's tooltips are written when hovered
(`plots::Labels`), its profiles drawn then. A batch's finished fit costs
the window one frame of about 20 ms with the library open, where it
cost 0.3 to 0.7 s (`perf_tests`, the frame times of the real window).

- **Top row** (30, frame): the project's name in Base Bold ("*" while
  unsaved; "No project"); the tokens, then the filter field, then the
  "not" icon (`Glyph::InvertFilter`, `widgets::named_icon_toggle`, named
  "Invert": raised while on, and a "Not" token leads the row); the count
  in pencil, "37 of 12,407 runs" (the "of" part while a filter is set),
  ", 12 missed" in alert (top-level rows with the missed lamp; the clause
  is a button, a hand under the pointer, that goes to the next as F8
  does), ", 3 selected" from two, the whole count saying in its tooltip
  what each part counts; [Rows | Columns | Chart], kept, each segment its
  label with 8 each side (`widgets::segmented_by_labels`); the flat icons
  Load settings, Delete and Copy; and, 8 apart at the right end, the
  chevron that hides the log ("Hide the project explorer
  (Ctrl+Shift+E)", kept from before: the design's section 13 does not
  take it away). Tooltips say what the icon does with its key, the detail
  on a second line ("Delete the selected runs (Delete)", then "Edit >
  Restore deleted runs brings them back."). The filter
  keeps `LOG_FILTER_MIN` (240): as the row narrows the name goes first,
  then the view becomes a dropdown, then the count drops its parts and
  goes, and only then do the first tokens fold into one "3 more" token
  (listing them on hover). View > Project explorer, Ctrl+Shift+E and the
  status line's chevron hide and show it too.
- **Tokens** (`widgets::token`): 26 tall on `raised`, their text and an ×
  (named "Remove ..."). Not first, then each column filter in the
  columns' order, then each bare comparison: a comparison in the field
  compares the RMS deviation, and Enter makes it a token that says so
  ("RMS deviation > 1e-05", its number with as many digits as say it
  exactly). A column token says the condition that set it ("Max
  deviation > 2e-06") while the filter is what it set: then the filter
  is the condition (`Filters::said`), applied to every run, those another
  filter hid when it was set and those added since. Else the token says
  the values it keeps (two at most, "Optimizer: VarPro LM") or leaves out
  ("Knots: not Free"), else "Degree: 3 of 5 values". A click opens the
  column's popup (a comparison token goes back into the field); with the
  keys, Backspace or Delete removes it.
- **Keys.** The log holds the keys by default (`log::table_focus`, not
  typing): after a click in it, at the start, after the filter's Enter
  or Esc, and after Esc anywhere a field gives them up; a click elsewhere
  leaves them there (a word selected in the report is what Ctrl+C copies)
  until Esc. R and C choose Rows and Chart, and P pivots the table, Rows
  to Columns and Columns back to Rows (from the Chart, Columns); Ctrl+F
  or / reach the filter
  (in the browser too: `web/fs.js` keeps Ctrl+F from its Find bar), where
  Enter keeps it and returns (the Enter is the field's alone), Esc
  empties the field and then returns, and Backspace at its start takes
  the last token back. Arrows, Page Up and Down, Ctrl+Home and Ctrl+End,
  Shift and Ctrl, Ctrl+Space, Right and Left on folders (searches and
  airfoils; Down and Up in the Columns view), Delete and
  Ctrl+C as before; Enter loads the shown run's settings (a closed
  search's row for its fit; without a shown run, the one selected);
  Ctrl+A selects every row. With the log hidden (Ctrl+Shift+E) its keys
  still do what the menu items that name them do (`log::hidden_log_keys`):
  R, P, C, Ctrl+F and / show it and act there, Delete and Ctrl+C act on
  the selected runs; Ctrl+A waits for the log. F8 and Shift+F8, from anywhere but a field,
  select and show the next or previous row with an alert lamp, wrapping,
  in the order of the rows with the fits of closed searches in their
  place (such a fit's search opens to show it); the status line says, as
  a problem with its lamp, what it needs and where it stands ("Run 23
  missed its tolerance: 1 of 2 that need attention"), or "No other runs need
  attention" ("No run needs attention" with none at all). A row revealed
  within a page of the view scrolls just into it with a row's margin;
  farther (F8, a chart click) it comes a third of the way down.
- **Heads** (34, frame): Base ink on up to two lines broken where the head
  is narrowest, left over text and right over numbers, ending where the
  numbers end (`NUMBER_RIGHT`, 22 in from the column's edge: left of the
  funnel's box, which never covers a head); two lines stand in the
  middle, one where the second would. A 1-point rule 16 tall
  (`HEAD_DIVIDER`) between heads; the sorted column's 7-point triangle
  after its name (over numbers, before it, on the last line); the funnel
  (`Glyph::Filter`) in an 18 box at the right under the pointer (the box
  `selected` under it), filled (`Glyph::FilterFilled`) and always shown
  while the column is filtered. Hover fills `raised` (heads stand on the
  frame; the Columns view's row names on the sheet take `hover`), pressed
  `selected`. With the keys a head has the focus border, Enter or
  Space sorts and Alt+Down opens its popup. A drag reorders (Run and Airfoil
  stay pinned); the menu adds Hide this column (never Run), Shown columns (all
  35, checkable) and Reset column order. Order and hidden columns are kept
  by name ("explorer/columns", "explorer/hidden").
- **Columns**: results first by default (`runs::DEFAULT_ORDER`: Run,
  Airfoil, Max deviation, RMS deviation, Tolerance, Control points, ...,
  Date; Control points reads as the count where the sections have it
  alike, "12" beside Sections, else each section's, "13, 12", and sorts by
  the total of the sections); a saved order wins, a column it lacks
  following the one before it in the first order. The gutter (12), Run and
  Airfoil are pinned. A column is as wide as its widest cell or its head
  with the triangle and funnel's room; numbers stand right, 22 in, under
  the end of their head. A cell that does not apply is a pencil en dash,
  "Not used by this run" on hover. The report's measures follow Time:
  Worst point ("0.570, upper", x/c along the chord, sorted by it),
  Curvature extrema, Inflections, Max curvature, Roughness, the largest
  Junction gap, Junction angle, Junction Δκ and Junction Δ dκ/ds, and
  Junction caution ("yes" where the report's junction block cautions), all
  read from what the run stores, every length in chords of the airfoil.
  A measure of an older project not measured yet is a blank cell (no
  dash: it will have a value), sorted last; the background
  measuring fills it in without a word, as the cells are remade. Widths
  are measured once per shape of text (digits as 0, B612's being tabular
  and not kerned).
- **The row menu** (a right-click on a row, in Rows and in Columns): Load
  settings (Enter), "Compare with run 9410" (a row outside the selection
  whose run is of the shown airfoil and not shown: Ctrl-click's adding),
  Copy (Ctrl+C: the selection when the row is in it, else that row), a
  rule, Delete... (Delete: the row selected first when it is not). A
  right-click leaves the selection as it is, so "Compare with" can add to
  it.
- **Rows** (22): banded in threes (`band` under rows 4 to 6, 10 to 12,
  ...), no rules; selected wins over hover, which wins over the band. The
  gutter has the shown run's 2-point ink bar at its left edge
  (`SHOWN_BAR`) and a 10-point lamp (`runs::Attention`): a filled
  triangle for a tolerance missed (a run's own, or a search's), a hollow
  one for not converged, a cross for failed, all in alert; a hollow
  pencil square for cancelled. A fit of a search is not judged by the
  search's tolerance. The shown run's number is bold; a closed search
  whose fit is shown stands for it. While the log has the keys the focus
  row (in Columns, the focus column) has the focus border: a 1-point
  outline in the edge grey inside it. Search rows read "Search 3"
  after a 12 chevron (`ROW_CHEVRON`); their runs stand 12 in
  (`SEARCH_INDENT`). An airfoil is a folder too, always (the project
  holds airfoil > runs and searches, search > fits, and these are its
  only containers; no setting turns it off): a row an airfoil, in the
  Rows and the Columns views (the Chart shows runs), a chevron, then
  "4 runs", "1 run" or "not fitted" in pencil (sorted as the count), its
  outline and name, and its best run's Max deviation and Control points
  (the smallest max deviation, the latest of ties); every other cell
  blank and the lamp its best run's. Open (the chevron, Right and Left),
  its runs and searches stand 12 in and a search's fits 12 more.
  Open or closed: a project opened from a file starts with its folders
  closed, but those that hold the run its opening shows open
  (`App::open_to`); an airfoil added in the session (opened, pasted,
  created) opens, so its first fit shows; a fit of the airfoil on screen
  opens its airfoil (a search's row stays closed, standing for its fit);
  a run shown from the chart or by F8 opens the folders that hold it.
  Selecting a closed folder's row does not open it. A filter shows an airfoil when
  one of its runs passes, one not fitted when its name does ("No airfoil
  matches these filters."); the count reads "37 of 12,400 airfoils,
  12,407 runs, 12 missed". Selecting an airfoil's row shows its best run,
  or the airfoil not fitted. Runs never take their airfoil along: an
  airfoil stays, with its points, when its last run goes, and goes only
  where the user asks to remove it. Delete on airfoils' rows asks one
  question for all of them, saying what each answer keeps ("Delete runs
  or airfoil": "Delete the 2 runs of naca0012 and keep the airfoil, or
  remove naca0012 from the project with its runs? 1 other run goes
  either way."): Delete 3 runs, the default, keeps the airfoils; Remove
  naca0012 (the name by `dialogs::button_object`; "Remove 2 airfoils"
  for several) removes them with their runs; Cancel. Airfoils without
  runs, nothing else selected, have no runs to delete: the question is
  only "Remove naca4415 from the project?" (`explorer::Removal`), with
  Cancel the default: Delete then Enter never removes an airfoil, also
  not one the last deletion emptied of runs and left selected. Edit >
  Remove airfoil from project asks the same with Remove first, the
  default, as it names it ("Remove naca0012", "Delete 2 runs", Cancel:
  the sentence says what goes with it, so the question keeps its 380). A Shift range covers what lies between its ends: an
  open folder's row there is passed over (its rows listed below it are
  what the range takes), a closed one's taken; an end is always taken.
  An airfoil not
  fitted is filtered by its name alone (`Matcher::shows_name`: the words
  of the text and the Airfoil column's filter, whose list holds it; a
  filter on a column it has no value in leaves it shown). Its row's Load
  settings is not offered. The Chart, which shows runs, turns an
  airfoil's row in the selection into its best run's. The open airfoils
  and searches are the project's: another
  project starts with them closed. Copying says the rows copied ("Copied
  2 airfoils", `rows_words`); while a fit runs a click on an airfoil's
  row says "Cancel the fit (Esc) to show another airfoil". The shown
  run's bar stands on the nearest row listed that holds it, not bold. Runs appended below the rows in view
  (a batch's the user scrolled away from, see While fitting, or a single
  fit's; in the Columns view, to the right of the columns in view) bring
  up the log's round button (see Following a batch; no ribbon across the
  rows' foot since 2026-12-10, the owner's request: one control), its
  arrow down (right), its tooltip and its name for a screen reader
  counting them, "248 new runs below. Ctrl+End shows them" ("... to the
  right ..." in the Columns view); a run inside a closed row (a search's,
  an airfoil's) is counted at that row, "12 new runs below, in 3
  airfoils" (`log::new_runs_text`). Outside a batch the view keeps its
  place (as before), a row (column) scrolled into view leaves the count,
  and a click on the button or Ctrl+End shows them.
- **Profiles** (`profiles.rs`): each airfoil's outline in a 64 x 18 box
  before its name, 1.5 times as tall as true, at its own scale: the
  largest at which it fits the box less `PROFILE_INSET` (half its line
  and half a pixel) all round, from the box's left, its height centred.
  So no outline is ever cut, however thick, cambered or spiked: a broken
  file shows as a shape squeezed small or a spike, not as a cut line.
  1-point pencil (ink in the shown row, the
  row whose number is bold: a closed search standing for its shown fit
  too, not an airfoil's row that only carries the bar);
  simplified once and kept by airfoil. "Each outline as large as its box
  holds, 1.5 times as tall as true" on hover. Also over the name in the Columns view (a 40 row),
  where the outline itself, not its box, is centred over the name,
  in the Airfoil column's popup and in the chart's tooltip (drawn when
  first hovered). Preferences >
  Runs > Profiles turns them off ("explorer/profiles").
- **The overview ruler** (`widgets::overview_ruler`, 12 wide) is the
  rows' vertical scroll bar: a 2-tall alert tick a row that needs
  attention (each row F8 stops at, a closed row once for those inside it
  that do: an airfoil's whose best run is fine but another missed), pencil ticks across the right half for the selected rows, a
  3-tall ink tick for the shown run, the thumb in `ruler_thumb` over them.
  The ticks are worked out into whole points of the track, those of a
  kind that touch merged into one (`widgets::ruler_marks`), so a cluster
  reads as a band and a ruler draws a few hundred at most. A click on a
  tick brings its row (of a merged tick, the row at the click) to the
  middle; elsewhere it pages.
- **The Columns view**: a run a column (its widest cell, 12 apart,
  `size::RUN_COLUMN_GAP`), a row a column of the log, the rows' names
  as heads. It was named Pivot until 2026-12-09; its key P pivots the
  table, to Columns and back to Rows, and a choice kept under the old name ("explorer/pivot") is read until the
  next choice replaces it with "explorer/columns_view". The view's
  name is Columns as a whole; a column of the table is a column, and the
  menu that shows and hides them is Shown columns, so the Runs menu has
  no two entries of one name. Rows that agree in every run
  shown are pencil, rows that differ ink; Only differences, in the
  corner, hides the first (kept). The shown run's column has the ink bar
  along its top and its number in bold; lamps sit in the run's head.
  Folders are columns: an airfoil's ("2 runs" in pencil) and a search's
  have the 12 chevron before their name in the head ("Show the runs of
  this airfoil (Down)"; Down and Up open and close, as Right and Left do
  in Rows, the runs going across here), their runs and searches as
  columns after them while open; a closed folder whose run is shown
  wears the bar, not bold.
- **Chart**: "Plot [y] against [x]" in pencil around two searchable,
  grouped dropdowns (`widgets::searchable_combo`: Results, Fairness,
  Junctions, Curve, Method, Identity, and Sorted for x). Up to 500 runs,
  6-point ink dots with a 1.5 sheet halo; past that, 3-point `dense_dot`
  dots. Exceptions (the alert lamps) in alert on top; selected runs a
  9-point pencil ring, the shown run an 11-point ink ring (the run shown
  now, however it came to be), the point under the pointer a 9-point ink
  ring with its tooltip. Lines (1.5 pencil) join only the runs that differ
  in the setting along x alone (a sweep's series) or the fits of one
  search; along a result nothing is joined, and Sorted is one line (a
  distribution). Empty: "Each run is a point here. Fit the airfoil to plot
  the first."; without a project, the no-project sentence of the other
  views. Shift-drag draws a box (a 1-point pencil dashed border, 4 on 3,
  over ink at 6 %) in place of panning; on release it selects the runs
  inside it (a closed search's fits by its row), Ctrl+Shift adding to the
  selection, and the status line says "Selected 14 runs" ("Selected 2 runs
  and 1 search"); a box with no run inside leaves the selection as it was
  ("No run is inside the box: the selection stays"). The box belongs to
  the drag that drew it: a release the chart did not see drops it, and the
  view does not pan under it. The sweep's own chart has no box.
- **The sweep in the chart**: while a sweep is switched on (an airfoil
  open, no other fit running) and while it runs, the chart follows it on
  its own axes: RMS deviation, on a log axis, against the swept setting
  with the most values, every run of the project with the sweep's other
  settings a point. The sentence names those axes with both dropdowns
  disabled and adds ": the sweep"; their tooltip says "The chart follows
  the sweep and returns to your columns when it ends", and it does when
  the sweep is switched off (a finished sweep switches itself off). Its
  plan runs along the bottom: a thin dashed pencil baseline 12 above the
  plot area's bottom, a 6-point hollow pencil ring on it at each value
  along x the sweep fits, and a 5-point pencil cross (1 point) at each
  value it only leaves out (too few control points for the degree and
  junctions; a value with a fit keeps its ring). An automatic range keeps
  the points clear of the baseline, and before the first run the y axis
  has no values. A ring fills (a pencil dot) when every fit at its value
  has been made, one that failed too; each cross stands on a sheet square
  so the baseline's dashes do not run through it; the best fit so far is
  ringed in ink (11, 1.5) and labelled "lowest RMS deviation" in Micro
  ink on a sheet halo, 8 to its right (to its left at the frame's edge).
  A sweep stopped before its end keeps its chart, rings filled as far as
  it got, until a setting changes.
- **The column popup**: 300 wide, level 1, under its head. The column's
  name in Base Bold with Sort ascending, Sort descending and, at the top
  right, Clear filter (`Glyph::ClearFilter`, dimmed while unfiltered);
  Condition, with the keys as it opens (asked again after the popup's
  sizing frame), with "for example >1e-5, <=12, =5 or !=3" in Micro
  pencil under it; Keep matching (Enter) and Add matching (Shift+Enter);
  "All values" (tristate) with its count; then the values in rows of 22,
  ten before it scrolls, each with how many rows hold it, "Not used"
  among them, profiles in the Airfoil column's. Esc or a click outside
  closes it.
- **Empty**: without a project "Every fit is kept here as a run, to
  compare, reload and save as a project."; with an airfoil and no runs the
  heads, then "Fit naca2412 (Ctrl+Enter) and its run appears here.";
  where the filters hide every run "No run matches these filters." and
  Clear all filters.
- **While fitting** the log stays usable, but picking a run says "Cancel
  the fit (Esc) to show another run" rather than showing it, and loading
  one's settings "Cancel the fit (Esc) to load a run's settings".
- **Following a batch** (`log::Follow`): while a sweep or Fit all adds
  runs one after another, the log follows them as a chat follows an
  answer being written. Each new run's row (the nearest row listed that
  holds it: its closed search's, its airfoil's) is brought into view as it
  is added, by as little a scroll as does it, with a row's margin: at the
  end where new runs are listed last, wherever the sort puts it otherwise
  (at the top, newest first). In the Columns view the new runs are new
  columns, followed sideways. A scroll of the user's (the wheel, the
  ruler or scroll bar, the keys, a row revealed) that leaves the newest
  run's row out of view stops following: the view stays where they put
  it, and the round button (`widgets::round_icon_button`, 26, on the frame
  in a rule border) shows: at the middle of the rows' foot, 12 up from it
  (in the Columns view at the middle of the right edge of the runs'
  columns, 12 in from it; in a box too short for that inset, as near
  its edge as the box leaves room, and none in one shorter than the
  button). It is the log's one control for runs out of
  view (`log::new_runs_button`): it shows while new runs are past the
  view's end (as above) or a batch's newest run is out of view, and its
  arrow points the way to them: to the newest run where that is away
  (`Glyph::ArrowDown`, up where the sort puts it above, left and right in
  the Columns view), else down (right). Its tooltip, and its name for a
  screen reader, counts the new runs where there are any
  (`log::new_runs_text`), else says "Show the newest run and follow the
  runs as they are added"; a click, or Enter or Space with the keys
  (Shift+Tab from the rows reaches it), brings the newest run into view
  and follows again where it is away, else scrolls to the end (as
  Ctrl+End), clears the count and gives the keys back to the log. Where
  the newest run is away the other way (up, or left), the button is for
  it alone: the follow tip, and the new runs below stay counted, the
  button showing them once the newest is in view. A batch's runs that
  come while the log follows them are not counted: each is brought into
  view as it comes, and the button never flashes up for the frame before
  the view reaches it. A scroll that brings the newest run's
  row back into view (to the end) follows again too. The batch over, its
  last run in view, new runs leave the view where it is. The chart
  follows by its range, which takes in each new point (during a batch it
  is plotted run by run while it is the log's view): zoomed or panned by
  the user it stays so while the batch adds points on the same axes, and
  its autoscale button (or a double-click) shows every point again and
  follows them. A tolerance search on its own adds its fits at its end, at
  once, as one closed row: it is no batch.

### The line grammar (`theme::Line`)

The weight says what a line is, and a dash always means "not the
product". Every pattern is drawn by `Line::draw`, which keeps a pattern's
phase along a line so it does not crawl as the view pans.

| Line | Pattern | Weight | For |
|---|---|---|---|
| `Thick` | solid | 2 | The fitted curve; the current tab's underline |
| `Medium` | solid | 1.5 | Comb envelope, curves in charts, icon strokes |
| `Thin` | solid | 1 | Rules, axes, grid, borders, comb teeth, data rings |
| `Dotted` | 1 on, 3 off | 1 | Levels rather than lines |
| `Dashed` | 4 on, 3 off | 1 | Construction: the control polygon, the camber line |
| `LongDashed` | 8 on, 5 off | 2 | Provisional: the curve while a fit runs |
| `Chain` | 12, 3, 2, 3 | 1 | Reference: the chord line |
| `Phantom` | 12, 3, 2, 3, 2, 3 | 1 | Limits and alternatives: the tolerance |

Grids and axes are never dashed; patterns appear only on plots.

### Radii and elevation

| Radius | For |
|---|---|
| 0 | Things you read: plots, tables and their rows, the report, bars, progress tracks |
| 2 (`CONTROL_RADIUS`) | Things you press or type into: buttons, fields, dropdowns, segmented choices, checkboxes |
| 4 (`MENU_RADIUS`) | Things that come and go: menus, dropdown lists, popups, tooltips |
| 6 (`DIALOG_RADIUS`) | Dialogs drawn inside the browser window (and under test) |

Level 0 is the window, without shadows. Level 1 (menus, popups, tooltips)
has a 1-point rule border and one tight shadow (`popup_shadow`, offset 2,
blur 8); a popup of the app's own takes it from the style
(`visuals.popup_shadow`), never writes its own. Level 2 (dialogs in the browser) has `dialog_shadow` (offset 8,
blur 24) over the scrim.

### Motion (Preferences, View > Scrolling and zooming...)

The wheel glides with smooth momentum rather than jumping: 350 ms for
scrolling and horizontal panning, 650 ms for zooming a plot about the
cursor, each from 0 (off) to 1000, saved. Consecutive turns carry velocity
and coast smoothly to rest, focused or not, on every mouse. A glide starts
with the wheel event and excludes earlier idle time. Pinching zooms directly
about the fingers. On Windows, vertical scrolling and zooming follow the
system's lines per notch and horizontal scrolling follows its characters
per notch, permanently whether the window has focus or not. Both keep
fractional steps, as in Chrome. The Project Explorer scrolls over pinned
names and headers as well as over cells. A horizontal wheel pans the
profile, standalone charts and the zoomed trace. Charts inside a scrolling
page leave horizontal movement to the page.
Motion also offers **Logitech wheel**. Its **Use high-resolution input**
checkbox is off by default. With a compatible Logitech mouse, the main
wheel and thumb wheel preserve their native high-resolution steps over the
window in either focus state, matching Windows' scroll direction. A number
field steps after a full physical notch of the main wheel.
The settings sections open and close with a 120 ms cubic ease-out, or at
once where the browser asks for reduced motion. Nothing else animates.

---

## 5. Glyphs (`theme::Glyph`)

No emoji and no icon font. Glyphs are paths on a 16 grid (the check and
the dash of a checkbox on its 14 box), stroked 1.5 in the current colour
by `Glyph::paint`, so a theme change recolours them all; the sort arrows
are filled.

- **Chevrons**: a disclosure chevron (a folder or search row, a section
  of the report or a dialog) points right closed and down open. Sideways
  chevrons fold a side panel toward the edge it folds into; a number
  field's step chevrons, a submenu's and the log's sort and filter glyphs
  are their own. A **drop-down's chevron** (a control that opens a menu
  or list of its own: Fit spline's chevron part, a dropdown, the
  curvature channel's title, a legend strip arrow) points by where its
  menu stands (`Glyph::drop_down`): closed, the way the menu will open,
  down for a menu below the control and up for one above; open, back
  toward the control, the way the menu folds away (up for a menu below,
  down for one above). Not available, it shows where it would open. The
  side is where egui really places the menu (`widgets::menu_above`):
  open, where it stands; closed, the side the popup's place picks for the
  size the menu had when last shown (for a searchable list, the size of
  the whole list, as it opens again unfiltered), or about its size before
  it ever was, so the closed chevron never disagrees with the menu that
  opens.
- **The funnel filters**: hollow (`Filter`) where a filter can be set,
  filled (`FilterFilled`) where one is; with a slash (`InvertFilter`) it
  inverts, with a cross (`ClearFilter`) it clears.
- **Lamps** say what needs the user: a filled triangle (missed), a hollow
  one (not converged), a cross (failed), in alert; a hollow square
  (cancelled) in pencil.
- **The sweep toggle is a dimension line** (`Glyph::Sweep`, |←→|).
- **An arrow points to the newest run** (`ArrowDown`, `ArrowUp`,
  `ArrowRight`, `ArrowLeft`), in the log's round button while a batch's
  newest run or new runs are out of view.
- **Three lines are the message log** (`Glyph::Messages`), at the status
  line's right.
- Text symbols are limited to → (from one value to the next), Greek
  letters for maths (κ, dκ/ds) and × between numbers ("2 × 10").

---

## 6. Components

Every component is a function in `widgets.rs` (or a view in its module)
that takes the `Palette`; none sets colours of its own.

| Component | How |
|---|---|
| Section head | `widgets::caption`: Base Bold, ink, sentence case. `widgets::section_head` is a settings section's: a bar row with the chevron, the title and, closed, its values |
| Form row | `widgets::form_row` (label in ink, in disabled grey when the row is off or locked) and `widgets::labelled_row` (its label column given: a dialog's is 112); the settings column's `Form::row` and `Form::note` (section 7.1 above) |
| Continuity matrix | `widgets::continuity_matrix`: two rows of four cells as a segmented choice, one chosen |
| Chip | `widgets::chip`: 26 tall, its text and 8 each side in a rule border, raised under the pointer; a 1.5 ink border where it is set apart |
| Derived value | `widgets::derived_value`: a value set by a rule, in pencil with no fill |
| Primary button | `widgets::split_primary_button`: ink fill (ink hover, ink pressed), its label Base Bold in the sheet colour 12 in from the left, its shortcut ("Ctrl+Enter") at the right in `key_hint`; at its right a chevron part 26 wide, ink too, that opens a menu of more ways to take the action, divided from it by a 1-point line in the labels' colour (`sheet`), 4 short of each edge; each part with its own hover, press, Tab stop and focus border in the edge grey over the ink; not available, raised with the label in `disabled` and the reason in its tooltip (Fit spline without an airfoil; the chevron without a project). **One per view**: Fit spline. Busy, `widgets::busy_button` takes its place: Cancel in Base Bold on a raised track, the progress at its right in pencil, an ink fill for the share of a sweep or of several airfoils done (the label drawn twice, sheet over the ink; the focus border, edge, over both), "Cancelling..." dimmed once cancelled |
| Secondary button | `widgets::push_button` (`push_button_sized` for a given width): no fill, a rule border; raised with an edge border under the pointer, `selected` pressed; with the keys the edge border alone, as a field's (not drawn as pressed) |
| Icon toggle | `widgets::named_icon_toggle`: a flat icon button, raised while on, named by its action ("Invert") |
| Token | `widgets::token`: 26 tall on `raised`, its text and an × part (named "Remove ..."); with the keys, the focus border (the × part, a Tab stop of its own, its own), and Backspace or Delete removes it; the log's filters |
| Searchable dropdown | `widgets::searchable_combo`: a dropdown whose list has a search field at its top and its items under Base Bold group captions, a check at the current one |
| Overview ruler | `widgets::overview_ruler`: a 12-wide scroll bar that maps its rows with ticks, worked out once by `widgets::ruler_marks` (the log, section "The log") |
| Segmented choice (2 to 4 options) | `widgets::segmented`: equal cells in an edge outline, the chosen one ink with a sheet label. Locked or not available: a rule outline, labels in `disabled`, the chosen cell in `edge` with a sheet label, at full strength |
| Field | `widgets::number_field`, `int_field`, `scientific_field`, `text_field`, `clearable_field`: field fill, rule sides, an edge bottom, step chevrons only under the pointer or with focus. With the keys, the edge all round and the caret, no focus ring, so nothing beside a field is covered (a note under it, as the example under the column popup's Condition) |
| Dropdown | `widgets::named_combo`: drawn as a field with a drop-down's chevron (down closed, up open; up closed, down open where egui places the list above for want of room below), named by its label; with the keys, Space, Enter or Alt+Down opens it (`widgets::alt_down_opens`, also for the searchable one and the curvature channel's title) |
| Checkbox | `widgets::checkbox`: a 14 box with an edge border; checked it is ink with a check in the sheet colour; with the keys, the box's own border shows it: ink round an empty box (as under the pointer), the edge grey round a checked one. Named, with its state, for a screen reader |
| Focus | Shown as a field shows it, and nothing else: with the keys a control's own border, whole, 1 point (`Line::Thin`), in the edge grey, on the control's edge and inside it, so it covers nothing in the control or beside it; never a ring. `widgets::focus_border` draws it for a control without a border of its own (the primary and busy buttons, over their ink too; icon buttons, the legend strip's toggles and split arrow, tokens and their ×, a number field's chevron and a clearable field's ×, section heads, the report's group heads, the log's heads, the log's focus row and column, rows of the Points table, of the recent files and of the read report, links and disclosures, the message log's button; the report's and the sheet's caption tabs, each a control's height round its word with room either side; a log row's disclosure chevron; the ribbon's misses ("1 missed") and the trace's curvature title, their words with room). The trace's side names and Whole outline, words of its axis under the tick labels, have no room for a border round them: with the keys a 1-point line in the edge grey runs under the word, the border's foot. A control with a border of its own draws that one so: a secondary button, a key button, a chip, a dropdown (as a field: the field fill and the edge all round), the plots' autoscale button, the log's round button. Where the border is the edge grey already it turns ink (a check box's empty box, a segmented choice's and the continuity matrix's outline); where it is ink already the control is raised instead (a chip set apart). A dialog's focused button is its default and shows it by the default's 1.5 border. The temperature slider's handle takes the edge grey for its border. The profile and the trace show none (their keys are their own); the edge of the settings column (egui's grab) shows them by its edge line in the edge grey. What the keys cannot work is not a Tab stop: the scroll bars and the ruler, the rules between regions, the size grip, the log's click areas under its rows and columns. A control Tab reaches in a scrolled column (the settings, the report, a junction popover) is scrolled into view by as little as shows it (`widgets::keys_into_view`); menu items are raised, as under the pointer; egui's own buttons left in the menu bar and the context menus show the keys as pressed |
| Not available | the control keeps its place: no fill, a rule outline, its value, labels and glyphs in `disabled`; a checked box in `disabled` |
| Locked (a fit runs) | `widgets::lock_form` around the settings: the labels in `disabled`, fields and dropdowns with no fill and no border and their values in pencil, so they stay readable and nothing looks editable; a checked box in pencil; choices as not available |
| Icon button | `widgets::icon_button` (can be on) and `flat_icon_button`: 26 square, the glyph in ink, raised under the pointer. Always with a tooltip, and named for a screen reader by it. `named_icon_button` keeps an action's old name ("Load settings", "Delete", "Export") and dims with the reason in its tooltip |
| Round button | `widgets::round_icon_button`: a 26 circle that floats over a list (the log's, back to a batch's newest run or to the new runs), on the frame in a 1-point rule border, the glyph in ink; raised under the pointer, `selected` pressed; with the keys its border in the edge grey, as a field's. Always with a tooltip, and named by it |
| Tool of a block | `widgets::copy_button`: a flat glyph at the block's top right, never a worded button under it; a check shows for 1.5 s after a copy |
| Tabs of a block | `widgets::caption_tabs`: Base text, pencil or ink, a 2-point ink underline under the current tab |
| Report facts | `report.rs`: a group head (chevron, Base Bold name, its values in pencil while closed), then label (Base pencil, 112 wide) and value (Base ink, selectable) rows; a value that needs attention in alert with a 3-point bar, and a Micro pencil note under it. A block head (a junction's: "Junction at the nose, fitted G3") is a Base ink line across the width over its facts; a cautioned junction's begins with the hollow-triangle lamp in alert, and says what was found on hover. Closed, a group with a caution inside begins its values with that lamp and says it on hover: "1 junction, fitted G2, jumps", "3 junctions, fitted G3; 1 jumps" |
| Draggable rule | `widgets::drag_rule`: a 1-point rule with a 6-point grab and the resize cursor; the edge grey under the pointer. Left of the report column, between the sheet and the log and above the trace, each drawn after what it borders so its grab wins |
| Progress | `widgets::progress_bar`: a raised track filled in ink |
| Plot | `plots::show_plot` with its `Axes`; items painted through the `Canvas` in palette colours and the line grammar, in drawing order |
| Table | no grid lines; rows 22 (the log's) banded in threes; the row under the pointer in `hover`, selected rows or cells in `selected`; numbers right-aligned; captions in sentence case |
| Dialog | `dialogs.rs`, one kit (section "Dialogs" below): a sentence, a form with 112-wide labels, the buttons right-aligned, default first |

**Values are labels of the toolkit's**, never painted text, so they can be
selected and copied; the words beside them are not.

### Dialogs (`dialogs.rs`)

The design's section 7.7. Every dialog is built from one kit:

- **Where.** On the desktop a dialog is a window of its own, its title in
  the system's title bar; its first frame measures it hidden, then it
  shows centred on the main window and takes the keys. While a modal one
  is open the main window lies under the scrim and takes no input
  (`App::paint_scrim`); told to close then (its X, the taskbar, Alt+F4),
  it stays and the dialog comes to the front (`App::answer_close`). A
  dialog window has no taskbar button of its own, hides while the main
  window is minimized, is placed in its own monitor's points, and on
  closing hands the keys back to the main window. A native file picker
  that a dialog's answer opens (Save fitted airfoil, Export CAD) waits
  until the dialog's window is gone (`App::after_dialog`). In the browser, and under test, it is an
  `egui::Modal` over the scrim: the sheet, a rule border, radius 6, the
  level-2 shadow, its title as the first line (Title Bold, left), 8 above
  the body. A click on the scrim does nothing.
- **Placed once.** A dialog is centred as it opens; from then on its top
  stays where it is and it grows or shrinks downward as its content
  changes (moving up only as far as it must to stay over the window), so
  nothing moves under the caret or the pointer. What changes above a
  field keeps its room: New NACA airfoil's sentence keeps two lines, and
  the line of a disabled default's reason is kept while the default is
  available.
- **Body.** A sentence that says what happens or is asked (Reading, ink,
  at most 440 wide, about 64 characters a line), then a form (labels 112
  wide in Base ink, then the control column; a note under a control in
  Micro pencil, alert for what stands in the way), then the buttons;
  12 between the groups.
- **Buttons** 26 tall, at least 72 wide, 8 apart, right-aligned in
  Windows order: the action asked for (the default) first, then the
  alternatives, then Cancel or Close. A question before files are
  replaced keeps Replace first but makes the safe answer the default:
  Cancel (Save project as), or Skip existing (Save splines). No fill and a rule border, the
  hover fill under the pointer (raised on the frame); the default has a
  1.5 border, ink, or alert on a destructive one. Destructive ones
  (delete, remove, replace, convert, Don't save) are alert, the alert
  tint under the pointer. A label names the action and its object
  ("Delete 3 runs", "Remove e387", "Convert python.asfproj", "Create
  NACA 2412"), its noun where the name is longer than 16 characters
  ("Save project" for library.splineairfoil, "Replace file"), or where
  the buttons with the name would not fit the question's width
  (`Confirm::named`: "Remove airfoil" beside "Delete 12 runs"). One exception, as the design's section 7.7 names it:
  "Don't save" stands beside "Save wing.asfproj" (or "Save project"),
  which names the project for both. A label that
  changes keeps the width of its longest form. Not available, a button
  says why in Micro pencil over the buttons and in its tooltip, in a few
  words; what is wrong is said once, under the form.
- **Long text.** Sentences wrap. On one line a path is cut from the left
  at a separator ("…\Temp\airfoils\uiuc"), a file name in the middle,
  keeping its extension and the last 8 characters of its stem
  ("Reading airfoil_libr…26_final.splineairfoil"); the whole is in the
  tooltip.
- **Keys.** The first control takes the focus (a question without a form
  gives it to its default button) and shows the focus (a field by its
  caret and edge border, every other control by its own border as a
  field's: "Focus" in section 6); Enter
  presses the default, or the focused button; Esc and closing the window
  cancel.
- **Not modal.** Preferences and Keyboard shortcuts leave the main window
  live, so the theme is judged on the window itself: no scrim. Their keys
  are theirs only while they have them: Enter presses Close and Esc
  closes them then (Esc before it cancels a running fit), while Enter in
  the main window, or in a dialog over them, is not theirs. Asked for
  again while open (View > Theme..., View > Scrolling and zooming...,
  F1), a window comes to the front and its section's first control
  takes the keys. F1 gives Keyboard shortcuts the keys, opening it if it
  is closed; F1 in it closes it; F1 does nothing while a field is typed
  in. The browser keeps F1 from opening its own help (`web/fs.js`).

| Dialog | Width | What it holds |
|---|---|---|
| New NACA airfoil | 320 | the digits decoded as typed ("NACA 2412: 2% camber at 40% chord, 12% thick."), in two lines at most, whose room is kept; the 280 x 60 profile drawn as the log's profiles with the chord (the chord alone without four digits); Digits, Points per side with its total, Trailing edge; Create waits for four digits |
| Export CAD | 420 | Format and Units as segmented choices, the format in full under it, Scale (the chord of the exported airfoil, in those units) with what it multiplies the coordinates by ("The coordinates are multiplied by 0.25" for a chord of 1000 in the file), the two checkboxes |
| Save fitted airfoil | 380 | Points per side with its total, then the file dialog (Choose file...) |
| Preferences | 440 | Appearance (Mode, Temperature, the reset icon Neutral), Motion (Scrolling, Zooming, Logitech wheel on Windows, the reset icon Default), Runs (Profiles); applied as they change; Close only. The temperature slider steps 5 with Left and Right, 25 with Page Up and Page Down, goes to its ends with Home and End and to neutral with 0 |
| Questions | 380 | the sentence and destructive buttons that name their object |
| Save splines | 380 | asked once where spline files of the selected runs are in the folder already: "2 of the 12 spline files are already in C:\splines. Replace them, or skip them and save the others?"; Replace 2 files (destructive), Skip existing (the default, which Enter presses), Cancel |
| Cancel fitting, Cancel sweep, Cancel search | 380 | Cancel (the busy button, Esc, Fit > Cancel) of a job of several fits: how far it is and what cancelling keeps ("12 of 1,600 airfoils are fitted. Cancelling stops the others; the runs fitted so far are kept.", with a sweep on its runs: "40 of 36,000 runs ..."), its count following the job; the title's action (not destructive: what was fitted stays), then Keep fitting, the default, which Enter and Esc press, so a second Esc does not end the job. The job goes on behind it; its end closes it. A single fit is not asked about |
| Open airfoil, Paste airfoil (the load window) | 640 | every airfoil read alone (opened, dropped, pasted) waits here, several read together in Open airfoils below: what was read ("e387.dat holds 61 points, written with 5 decimals."), the preview of the points where they load (as tall as the window leaves, 104 to 280; x/c and y/c only at unit chord and level), Points with the checkboxes "Normalize to unit chord" and "Align the chord with the x axis" (the user's last choice, off at first) and a note on the chord that loads ("The chord is 250 long and level."); Load, Cancel. Normalize takes the keys first; Enter on a checkbox loads |
| Open airfoils (the load window for several files) | 876 | several files opened together (Open airfoil, Open folder of airfoils, a drop): at the left the list of them, 224 wide (`size::LOAD_LIST`) and as tall as the tallest column shown beside it, its head on the frame in Base Bold ink ("File", "Points", "Mistakes", as the mistakes table's), a row of 22 per file with its name (cut in the middle), its points and the count of its mistakes in alert where it has any (alert there only), "Not read" in pencil for a file that could not be read, banded in threes, the selected row in the selection fill, a rule round it; the list takes the keys first (Up, Down, Page Up, Page Down, Home, End). Beside it the file selected as the load window shows one (what was read, or its mistakes table with its own checks, the preview), or why it was not read ("No coordinates in c.dat: ... It is not loaded; the other files are."); Points with the two checkboxes, which place every file; Load {n} airfoils (default; not available where none was read: "None of the files could be read"), Cancel. Enter loads, also on a checkbox |
| Mistakes in the airfoil file | 640 | the load window where the reader found mistakes: the file as subject, the table (x and y right-aligned with the file's decimals, the head on the frame in Base Bold ink, as the log's) above the preview, which rings the points the checked corrections remove; Load corrected, Load as read, Cancel |
| Open and save (Open project, Save project, Opening airfoils, Save splines) | 380 | work on files that takes over a second: shown where its first 100 ms neither finished it nor did a tenth of it (else what is left is done at once). What it is doing, a long name cut in the middle ("Reading library.splineairfoil", "Writing library.splineairfoil", "Reading 12,407 files", "Writing 12,407 spline files to C:\splines"), a bar with its percentage (99% at most until done), what Cancel leaves ("Cancel leaves the open project as it was.", "Cancel leaves library.splineairfoil as it was.", "Cancel leaves the project as it was.", "Cancel keeps the files written so far."), Cancel (Esc). The window is drawn meanwhile and the bar moves ten times a second: airfoil files are read and spline files written by threads on the desktop, the rest a slice of 100 ms a frame. Behind it the main window takes no input, as behind any modal dialog, so nothing starts twice; the status line says what goes on ("Opening library.splineairfoil", "Opening 12,407 files", "Saving 12,407 splines to C:\splines") and then how it ended. Airfoil files, read, go on to Open airfoils, which opens anew in their place; Cancel there loads none ("Cancelled: the airfoils were not loaded") |
| Update (the desktop) | 560 | what changed, the download with its bar; a failure inside it with Try again and Open the release page |
| About | 440 | the version (copied by the icon at the right, centred on the version line; its tooltip says what it copies), the one line, the licence, the source, the fonts and their licence |
| Keyboard shortcuts | 560 | every key, grouped by where it works (`keys.rs`), with a field that finds a key or an action; a test keeps it in step with the menus |

---

## 7. Copy rules

- **Sentence case** everywhere ("Fit spline", "Optimization runs"); only
  the product name, SplineAirfoilDesigner, keeps its capitals and is one
  word, never shortened. Captions are sentence case too, never set in
  capitals.
- **Spelled out**: "Control points", not "Ctrl pts"; "points", not "pts".
  The only abbreviations are RMS, LSQ, NACA, CAD, STEP, IGES, DXF, mm and
  units, and the field's own "Max deviation".
- **Never cut to fit.** Labels, choices and notes in the settings column
  are written out in full, never truncated or abbreviated to fit a width:
  the grid is derived from them, and a note wraps.
- **No trailing colons** on labels. Menu items that open a dialog that
  asks for more before it acts end with an ellipsis ("Export CAD...",
  "Theme..."); one that only shows a window (Keyboard shortcuts, About)
  does not.
- **No emoji, no bullets or middle dots** as separators: use a comma.
- Every icon button has a tooltip saying what it does, with its shortcut in
  brackets.

---

## 8. Adding to the GUI: checklist

1. Need a colour, size or font? Take it from `theme.rs`. If none fits, add
   a **named** token there (named by role, not hue) and document it here.
   A new grey is a lightness pair in `GREY_LIGHTNESS`.
2. Check it in light and dark, cool and warm (View > Theme...), and that it
   follows a switch while the window is open.
3. A new widget look is a function in `widgets.rs` drawn from the palette,
   26 tall.
4. Drawing in a plot? Decide what the item is (product, construction,
   data, reference, limit) and give it its line from the grammar and its
   token.
5. Run `cargo test -p spline-airfoil-designer-gui`. `tests/design_language.rs`
   checks the sources, all of each file but its module of tests
   (`the_checks_read_all_the_code`): colours only from `theme.rs`, sky and
   earth only on plots and the junction chain, no monospace face, the copy rules, control heights
   and radii from tokens, dashes only through `theme::Line` and only on
   plots, icon buttons with tooltips and names, and the sidebar's rows
   measured by the grid. The window tests check what only the running
   window shows: every control 26 tall and every button and checkbox
   named (`every_control_is_control_height`), every settings control on
   one right edge (`every_settings_control_ends_on_one_right_edge`), Fit
   spline the last control, a choice that is not available drawn at full
   strength, the tabular digits and the settings grid. They can save screenshots of each step (`SPLINE_AIRFOIL_DESIGNER_SHOTS`).

The licence of B612 travels with every copy: beside the app in the
packages, and in the app itself (Help > About, Show the licence), so a
lone executable carries it too.
