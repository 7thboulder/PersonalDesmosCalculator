# Screenshot tests

`graphcalc --screenshot-test screenshots OUT` draws every graph in
`cases.json` offscreen and compares it with the saved picture in
`screenshots/<platform>/<name>.png` (`windows`, `linux`; labels use each
system's fonts, so each keeps its own). CI runs it on Windows after the
window smoke test, on the software adapter (WARP); it takes a few seconds.

A picture fails when more than 0.1% of its pixels changed. A pixel counts
as changed only when no pixel next to it in the other picture has nearly
the same colour, so a line one pixel over is fine but a missing, moved,
recoloured or blank graph is not. Each drawing goes to `OUT/<name>.png`,
with `OUT/<name>-diff.png` (changes in red) beside each failure; CI uploads
`OUT` in the `test-images` artifact.

## Adding a graph

Add `{"name", "size", "args"}` to `cases.json`. `args` are what
`--render-png FILE SIZE` takes after the size: LaTeX rows plus flags such as
`--3d`, `--view=X,Y,W`, `--range=`, `--settings=JSON`, `--select=N`,
`--hover=X,Y`, `--polar`, `--geometry`, `--camera=YAW,PITCH`. Keep sizes
small (about 400x300): WARP draws every pixel on the CPU.

## When a change is meant to look different

CI fails and prints each new picture into the step's log as base64. Save
them over the old ones, look at them, and commit:

    python3 tools/screenshots.py JOB_ID            # job id from the step's link
    python3 tools/screenshots.py JOB_ID --only explicit-curves

For the Linux pictures (a cloud session with `mesa-vulkan-drivers`):

    graphcalc --screenshot-test screenshots /tmp/shots            # check
    graphcalc --screenshot-test screenshots /tmp/shots --update   # save all
