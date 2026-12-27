# Changelog

Every change to the app, newest first: one entry per merged pull request.
The app shows this list under Updates → Changelog. CI adds an entry for any
pull request missing here (tools/changelog.py), and entries can be edited
by hand.

## #112 · 2026-12-27 · Fetch daily problems automatically as soon as they come out
- The app saves each day's dailyintegral.com problems as soon as they come out: midnight in Sydney, which is 6:00 AM in Denver now (8:00 AM in the northern summer). It checks the clock once a minute, so it also catches up after the computer wakes from sleep.
- When the app opens and today's 10 problems aren't all saved, it fetches them straight away.
- If a day doesn't all come (site slow to post, or offline), it tries again after 2, 5, 10 and 30 minutes, then every hour or two, for about 8 tries, then waits for the next day.
- The checkbox "Fetch when the app opens" becomes **Fetch new problems automatically**, and it is on (also for existing archives). The Daily view shows "Next problems tomorrow at 6:00 AM." in local time, and the Daily view button gets a red dot when new problems arrive while you…
- Only runs while the app is open (no background service).

## #111 · 2026-12-27 · Fail a hung window smoke test in minutes
- Windows: waits 60 s past the 14 s screenshot (the app closes itself at 20 s). If it's still open, it takes a second screenshot (`window-hung.png`, uploaded with the test images), prints whether the window still answers, its title, CPU used in the last 5 s (busy loop vs deadlock)…
- `timeout-minutes: 3` on the Windows and Mac smoke steps as a backstop.

## #108 · 2026-12-27 · Live PDE simulation: heat, waves and any u_t = … row play out on the graph
- The right side can read u, u_x … u_xxxx, u_y … u_yyyy, u_xy, ∇²u, x, y, t and sliders.
- Condition rows (the same ones Solve uses): `u(x,0)=f` start (0 without one), `u_t(x,0)=g` starting speed, `u(a,t)=…` held end (can move with t), `u_x(a,t)=…` slope, `u(-π,t)=u(π,t)` joined ends. An axis with no ends runs -10..10 with free ends.
- u(x,t) draws as a moving curve; u(x,y,t) as a blue–red color map in 2D and a moving surface in 3D.
- Simulations wait for **Play**. Under the row: Play/pause, ⟲ back to the start, speed 0.05×–100×, the time, and a **time slider** from the start to a typed end (10 by default) that goes to any moment. Going back restores the nearest saved state (200 per line, 40 per plane) and…
- Moving a slider in the equation works out the same moment again under the new value. A second row for the same start, speed or end is marked as unused. Graphs open with simulations paused.

## #105 · 2026-12-27 · Export GIFs and videos: slider sweeps, 3D spins, fractal zooms, live recording
- **Slider**: sweeps any slider from one value to another, optionally there and back (loops smoothly).
- **Spin** (3D): turns the box round N times from where it is, looping without a seam.
- **Zoom**: zooms into the middle of the view at a steady rate, from a width you type to the view as it is (or out). With Extreme zoom on it goes as deep as the view is, so fractal deep zooms work (tested to 1e-22 wide).
- **Record**: records the graph as you use it (drags, playing sliders, turning the box, scrolling). A red pill with a timer and **Stop** sits above the status bar; the corner buttons are hidden while recording.

## #104 · 2026-12-27 · Add a command palette (Ctrl+Shift+P)
- **Commands:** everything in the + menu, each calculus tool and fractal, 2D/3D/Geometry, the geometry tools (in geometry mode), My graphs, open/save/import/export/CSV, undo/redo, Solve, keypad, help tabs, reference, updates, daily problems, and the document's own commands (live…
- **Settings:** every option in the wrench menu, with its current value (On/Off/Current): grid, axes, polar, degrees, log axes, 3D views, spin, clip to box, the normal distribution helper, fractal smoothing, the Python rounding option, plus the update settings, the daily…
- **Symbols:** Greek letters, Desmos's typed words (sqrt, sum, int, abs, floor…), and every typing shortcut (;pd, ;R, your own). Enter types the symbol at the cursor. Templates put the cursor in the first box, as when you type them.
- **Functions:** the function list from the help box, typed in as its example.
- **Reference:** jump to any section, or "Search the reference for …".

## #110 · 2026-12-26 · Cut the slowdowns across the app, including fractal zooming
- Cuts every slowdown from the slowdown list, plus fractal zooming. Each case is now within 20x of the least work it can do (fractals within 30x). Before, after and floor for each case: Speedups and how close each is to its floor.
- **Documents**: layout writes first, then reads; cached LaTeX; undo compares strings. 600 lines: 119 → 6.4 ms a key (a bare text box in the same page: 5.6 ms).
- **Subscripted rows**: PDE notes only parse rows that could be PDEs. 200 `f_i(x)`: 280 → 3.6 ms a key.
- **Lists and tables**: table cells, domain and seed boxes start as plain text and become MathQuill fields when used; the first focused row skips big previews. 5,000 points 7.3 s → 70 ms; 2,000-row table 2.1 → 0.14 s.
- **MathQuill** (`vendor/mathquill`): `MQ.deferReflows` batches bracket reflows across many fields (reads, then writes); option processing memoized.

## #109 · 2026-12-26 · Practice mode: daily-style problems, marking and a record of misses
- **Pick a kind and level**: integrals, derivatives, differential equations, or any; beginner to hard. **New problem** (Ctrl+Enter), or **Set of 10** for one of each daily slot.
- **Type an answer**, exact (`\frac{\pi}{4}`, `2\ln 3`) or decimal. It is marked to 4 decimal places like the site, and a leading `y(2)=` is ignored.
- **Two hints**, **Show answer**, **Show worked solution** (exact steps, one line per step), and **Open in a document** (goes to library/Practice).
- **Record** (practice.json in the settings folder): accuracy by topic, weakest first, with a Practise button per topic. The list of missed problems has **Try again** (the same problem), **Similar one** and **Try them all again**. A miss is any wrong check, or the answer or…
- **Focus on what I miss** weights the choice toward templates with recent misses and toward ones you haven't tried yet.

## #107 · 2026-12-26 · Curve analysis: domain, extrema, asymptotes and implicit tangents
- Domain (from the function as typed, so (x² − 4)/(x − 2) keeps x ≠ 2 and shows its hole) and range
- Symmetry (even/odd) and period
- Intercepts
- Increasing / decreasing intervals (sign chart of f′), local and absolute extrema, including corners and cusps
- Concave up / down (sign chart of f″) and inflection points
- Vertical, horizontal and slant asymptotes (with their one-sided limits), holes and jumps

## #106 · 2026-12-26 · Chaos tools: Poincaré sections, Lorenz-style systems, Lyapunov exponents, map orbits
- **Systems in x, y and z**: `x'=…, y'=…, z'=…` (also `(x',y',z')=(…)` and `dx/dt` forms). In a 2D graph the axis menus pick any two of t, x, y, z (the third starts from its box). In a 3D graph each start `(x, y, z)` draws its path through space over `0 ≤ t ≤ 50` (editable under…
- **Poincaré sections**: a new menu under every differential equation row: *solution curves*, *Poincaré section, every T* (stroboscopic, for forced equations like Duffing) or *Poincaré section, where …* (upward crossings of a surface such as `z=27`, written in the row's own names…
- **`lyapunov(f)`**: the Lyapunov exponent of x → f(r, x) for each r across the view (worked out per pixel column, in parallel, cached per view), lining up with a bifurcation diagram. `lyapunov(f, x_0)` with f(x) shows one number.
- **`orbit(F, P_0, n)`**: orbits of a map of the plane `F(x,y)=(…,…)` as small dots (lists of starts too: standard map); with f(x) it gives the points (n, xₙ).
- **+ → chaos** menu with 9 ready examples, and a **Chaos** section in the reference panel.

## #103 · 2026-12-26 · Speed up the GitHub checks
- **Benchmarks** (about 16 of the 26 min): on a software adapter (WARP on the runner) each frame spent ~350-390 ms on per-pixel shading that the pass/fail never judged. They now draw 10 frames there; the slider benchmark still times all 600 slider positions without drawing. Real…
- **Tests in their own job** (`test`) beside the release build: formatting, `cargo test --workspace`, Solve with Giac, and the Python Stop tests (now with the bundled Python unpacked by `tar`, as the app unpacks it).
- **Swatinem/rust-cache** instead of caching the whole 2.8 GB `target` folder.
- **Publishing**: pull requests still wait for their tests; on main a failing test shows red but doesn't hold the build back from the Update menu.

## #102 · 2026-12-25 · Stack piecewise functions in a tall brace, and Solve them
- Typed the Desmos way, `{x<0:-x,x}`, shown the textbook way: one piece per line in a tall brace, `−x, if x<0` and `x, otherwise` last.
- The first `:` typed after a comparison turns the brace into the stacked layout, with the cursor in the value. Restrictions with no colon (`x^2{x>0}`) and sets (`{x : x>0}`, `{x∈ℝ : …}`) stay inline.
- `,` starts a new line, Up/Down move between lines, Backspace at the start of a line undoes the `:` or `,` that made it, and typing `}` steps out. Enter is unchanged.
- The LaTeX written is still `\left\{x<0:-x,x\right\}`, so the engine, saved files and Export to Desmos are untouched; old graphs and documents open stacked. `\begin{cases}` is read too (pasted), and document **Copy as LaTeX** writes `\begin{cases}`, plain text writes `{−x if x<0`…

## #101 · 2026-12-25 · 3D: Clip to box setting with an open-world view
- No box: a grid floor (square or polar) and the x/y/z axes run out to the horizon.
- Graphs are drawn out to 8 box widths from the centre. They fade into fog past the centre (away from the camera) and fade out at the rim, so the world has no hard edge.
- Axis numbers sit on the axes themselves and follow the camera. Only the ones on screen and in front of the camera are drawn, and the axis names sit at the farthest on-screen spot.
- The x/y/z ranges still set the zoom. Shift+drag still slides the view.

## #100 · 2026-12-23 · Record naga in Cargo.lock
- PR #98 added naga as a graph-render dev-dependency (used by the WGSL validation tests) but its Cargo.lock entry wasn't committed. This adds that one line so builds don't rewrite the lockfile.

## #99 · 2026-12-23 · Solve this week's daily calculus problems with steps
- **Maximum and minimum** (new choice for one-letter functions and `\max(…)` / `\min(…)`): f′ = 0, second-derivative test, overall max/min from sampling, periodic families split by kind. Replaces the 2×2 Hessian path that crashed on every 1-D function.
- **Parametric derivatives**: rows x(t), y(t) and `d²y/dx²` (any order, optional `|_{t=a}`) via dy/dx = y′/x′ and d/dt(prev)/x′.
- **Inverse functions**: `f(x)=g^{-1}(x)` or `f(g(t))=t`, with g given by a formula or by value rows g(3)=2, g′(3)=4; f′, f″, f‴ by the inverse-function formulas. g⁻¹ is no longer read as division.
- **M dx + N dy = 0 rows** become dy/dx = −M/N everywhere (rows feeding y(a), document lines).
- **ODEs in t** (y′ with t and no x) are solved in t; **lim conditions** like `lim_{x→0⁺} y(x)=1` pin the constant.
- **Integrals**: |u| split at sign changes; √(1−sin²x) → |cos x| (Pythagorean root); integrand that is a constant × derivative of one part (x^x(1+ln x) → x^x); step-function pieces where the general formula disagrees with the piece itself (k = 0 piece of ⌊x⌋⌈x⌉/x²) are worked out…

## #98 · 2026-12-22 · 3D fractal mode (Mandelbulb, Mandelbox, quaternion Julia) + fractal reference
- `p_{n+1}=p_n^8+c` is the **Mandelbulb**: `p^d` on a 3D point is the triplex power. With c undefined, c is each point of space and p starts at the origin (or a `p_0=` row). Define `c=(a,b,c)` for a Julia bulb. A slider power works too.
- New functions on 3D points: `boxfold(p[, L])` and `spherefold(p[, r_min, r_fixed])` (the **Mandelbox**: `s·spherefold(boxfold(p_n))+c`), and `qpow(p, d)` (a point as the quaternion x+yi+zj, for **quaternion Julia** sets).
- Any formula in `p_n.x`, `p_n.y`, `p_n.z`, `x`, `y`, `z`, `n` works. The burning-ship bulb is one example.
- Drawing: the GPU marches rays through the box using distance estimates. `p^d+c` uses its exact derivative; other formulas estimate it from a second orbit. The fractal is trimmed to the box, writes depth (so surfaces and lines hide it, or are hidden by it), is lit like surfaces…
- Colors: the same style-menu gradient editor. 3D adds **Orbit trap** (the default) and **Escape** coloring, and keeps iterations and bailout. Iterations rise automatically as you zoom. Detail holds to a box about 1e-4 wide (f32).
- + → fractal: Mandelbulb, Julia bulb, Mandelbox, Quaternion Julia and Burning ship bulb (each switches to 3D and sets the box).

## #97 · 2026-12-18 · Add a fractal mode: type recurrences and color them with gradients
- `z_{n+1}=z_n^2+c` draws the Mandelbrot set. If no row defines `c`, then `c` is each point of the plane and z starts at 0. A row `z_0=…` changes where z starts, and it can read `c`, `x` and `y`.
- If `c` is defined (for example `c=-0.8+0.156i`, or `c=a+bi` with sliders), z starts at each point instead, which gives a Julia set.
- A formula that doesn't use `c` (Newton's method, `z_{n+1}=z_n-\frac{z_n^3-1}{3z_n^2}`) starts at each point.
- Formulas can use `z_{n-1}`, `n`, sliders and any function the GPU can run. Any letter works (`w_{k+1}=…`).
- `z^d+c` with a whole d from 2 to 12, and its Julia sets, use the existing perturbation renderer, which is now generalised past d = 2.
- Every typed formula now zooms as deep as f64 allows (about 1e-13 wide), trig, exp and Newton included. Past about 1e-5 per pixel, each pixel follows its difference from a reference orbit worked out on the CPU. The delta forms avoid cancellation (for example sin(A+d) − sin(A) =…

## #96 · 2026-12-18 · Fix bugs and rough edges from the run-through
- `a+1 with a=2` (lists too), `15%`, `15% of 80`, `L.sort`, `L.max`, `L.mean`…, `cdf(D, x)`, `pdf(D, x)`, `signum`.
- `c = rgb(255,0,0)` / `hsv(120,1,1)` rows show swatches; a row's style menu has **Color from** to take a named colour.
- `tone()` explains that sounds aren't played.

## #95 · 2026-12-18 · Fourier transforms in Solve and the reference panel, forward Laplace everywhere, transform symbols
- Fourier transforms in the reference panel and in Solve, the way Laplace works, plus forward Laplace on every row, typeable transform symbols, and a few other transforms.
- **Fourier transforms**: definition, inverse, other conventions (2π placement), table (e^{-a|x|}, one-sided decays, Gaussians, box, triangle, sinc, Lorentzian, sech, 1/√|x|), δ/step/waves (δ, 1, e^{iax}, cos, sin, sgn, u, 1/x, xⁿ, Dirac comb), properties, derivatives and…
- **Other transforms**: Z-transform (definition, table, properties), Mellin, Hilbert, Hankel.

## #94 · 2026-12-17 · Build the Mac app only when asked
- a pull request whose title contains `[mac]`
- a push to main whose commit message contains `[mac]` (a squash merge carries the PR title, so a `[mac]` PR also gets a Mac build when merged)
- a manual run (Actions → Run workflow) with **Also build the Mac app** ticked; a manual run on main now publishes a `build-N` release like a push does

## #93 · 2026-12-17 · Speed up Python scripting: instant big rows, warm Python, precompiled bundle
- **Preview for big rows:** a row whose LaTeX is longer than 3,000 characters and holds a list shows the first three items, …, and the last item, to two decimal places, with "5,000 points · click to edit" under it. The graph, saving and undo still get the full LaTeX through…
- **MathQuill:** all brackets and roots are measured first and resized after, in `finalizeInsert`, `reflow()` and a new `resize()` that app.js's sizeMath now calls. Child walks use the linked list directly. In formulas with more than 300 brackets, brackets around one line keep…
- **Python warm-up:** the app starts Python in the background as soon as a graph has a script row. The runner imports `scipy.integrate`, `optimize`, `interpolate`, `special`, `linalg` and `fft` while it waits.
- **Precompiled bundle:** `pack.py` compiles everything with unchecked-hash `.pyc` files (unpacking resets file dates, so dated ones would look stale) and requires 3.12. This adds about 15 MB to the zip. `PYTHONDONTWRITEBYTECODE` is gone.
- **One analysis cache per run:** `calc.eval` and `calc.function` share it. A run also leaves out the generated rows its own script made last time.
- **Wrench menu → Python → Round script data:** saved per graph as `roundScriptData`. Script rows are written with 6 significant figures.

## #92 · 2026-12-17 · Draw curves through 3D point lists: spline(P) and curvefit(P, n)
- `spline(P)`: a smooth cubic spline through every point of P, in list order. When the last point equals the first, the curve closes up smoothly (periodic spline).
- `curvefit(P, n)`: the degree-n polynomial curve closest to the points (least squares), for points with noise. The row shows `(x(t), y(t), z(t))` and the RMS error. If you leave n out, it picks the degree itself (Bayesian information criterion), so noisy points along a line get a…
- Both are traced by t from 0 to 1, spaced by distance along the points. Table columns work as `spline((x_1, y_1, z_1))`. Points typed inside the row are drawn too.
- + → calculus tool → **Curve through points (3D)** adds a sample list and its spline. Also added to the ? help list and the reference panel (Calculus tools section).

## #91 · 2026-12-17 · Make 3D graphing easier: zoom buttons, 3D settings, polar grid, click to trace, draggable points
- **Zoom +, − and Home buttons** in the graph's top right, in 2D and 3D. Home appears once the view has moved; in 3D the camera glides back.
- **3D wrench menu**: Default / Top / Front / Side view buttons, **Spin** with a speed slider, **x/y/z range fields** (accept expressions such as `2\pi`, and follow the box as it moves), **Box**, **Translucent surfaces**, **Z-Axis** and its numbers. 2D-only items (minor gridlines…
- **Polar grid in 3D**: the grid button's polar choice draws circles and 30° spokes on the floor, labelled in π or degrees.
- **Click to trace**: clicking a surface, curve or point selects its row and shows its (x, y, z); Esc hides it. Points and curves hidden behind a surface are not picked. The selected row's 3D curves and points are drawn wider.
- **Draggable 3D points**: a point made of sliders, like `(a, b, c)` (or `(a, b)` on the floor), drags across the plane at its height; Shift+drag moves it up and down. Values round to about a pixel.
- **One-axis zoom**: the scroll wheel zooms about the box's centre as before. Shift+scroll stretches z alone, Alt+scroll x and y alone.

## #90 · 2026-12-16 · Fix typing lag in the graph list and docs
- **Each key no longer re-checks every formula on the page (main fix, graph and docs).** A body-wide MutationObserver (`sizeMath` in app.js, from PR #44) ran on every key, since MathQuill adds nodes as you type. It then walked all ~2,100 `.mq-math-mode` elements, most of them in…
- **Reference panel typesets in small slices.** Its 2,128 formulas were typeset in one ~1.2 s block 2.5 s after startup, which froze typing. They are now typeset 6 ms at a time, and opening the panel finishes the rest at once.
- **Only the latest rows are analyzed.** A `rows` message now just marks the rows pending. The engine reads them once the event queue is empty (`about_to_wait`), or before any other message or window event that needs fresh results. Keys typed while the engine is busy no longer…
- **Autosave writes on a background thread.** The write runs once a second while typing, and the disk or a virus scanner can make it slow. Writes are numbered, so an older one can't overwrite a newer one. Closing and restarting still save on the main thread.
- **Status line shows the last edit's time** (`Last frame: … ms (…), last edit: … ms`), so a slow graph can be spotted.
- **`graphcalc --bench-typing [FILE]`** times each key of typing a new row into the bench graphs (and FILE). Here on CPU: under 1 ms per key for most graphs, about 5 ms mean / 14 ms worst for `curves`.

## #89 · 2026-12-14 · Let segments and other geometry rows change color
- geometry objects (segment, line, ray, circle, arc, angle, perpendicular, parallel…)
- 3D vector fields, 3D solids (facets), heat maps (div F) and slice planes, which had the same missing circle (so they can now be hidden too)

## #88 · 2026-12-14 · Make Stop interrupt running Python scripts
- **Updates are paced to the window.** Rust sends one progress update at a time. The panel acks each one (`scriptShown`), and updates that arrive in between are merged (latest output/rows, all slider sets kept), so nothing is lost and the queue can't grow.
- **Stop interrupts instead of killing.** Each run is numbered and gets a stop file in the temp folder. Stop creates that file; a watcher thread in `runner.py` sees it within 20 ms and raises `KeyboardInterrupt` in the script (`_thread.interrupt_main`; sleeps are taken in 50 ms…
- The reply says `stopped`: the row shows "Stopped after 3.1 s" with no error, and the output and rows so far stay.
- **Shortcuts:** Esc in the editor stops a running script (pressed again, it leaves the editor). Ctrl+Enter while running stops and re-runs with your edits.
- Deleting the row or opening another graph stops its script. A run that's waiting behind another script and gets stopped never starts.
- The Python guide in the reference panel mentions Stop/Esc.

## #87 · 2026-12-14 · Solve: initial conditions typed on document lines
- `y(0)=1` and `y'(0)=2` on live lines (or `y(0)=1, y'(0)=2` on one line, either side of `=`) become the equation's starting point, in whatever letters it's typed (`x(0)` for `x''=-9x`, `f(0)` for `f'(x)+f(x)=x`, `θ(0)` for `θ''=-θ`).
- Values at different points (`y(0)=0`, `y(π/2)=2`) are boundary conditions: `ode::Conditions` now carries which derivative and where for each value, with steps saying "Use the conditions to find the constants" / "Put each condition in".
- A system `x'=y`, `y'=-x` takes `x(0)=1`, `y(0)=0` lines.
- A line asking `y(1)` uses the ODE line with its condition lines.
- Works in the calculator too, when the ODE row has no start point. PDE conditions in documents already worked.

## #86 · 2026-12-14 · Add Python scripting with numpy and scipy
- **+ → python script** adds a script row: Python 3.12 with numpy and scipy, built into the exe (about +96 MB) and unpacked to the app's data folder the first time a script runs.
- Sliders, lists, points and function rows are Python names; `calc` reads and writes the graph: `calc.eval`, `calc.solve` (Solve with `.steps`), `calc.row`, `calc.define`, `calc.point(s)`, `calc.curve`, `calc.polygon`, `calc.set` (moves a slider).
- Rows a script writes appear under it, marked, and are replaced on the next run. Ctrl+Enter / Run; Stop; **Auto** re-runs when the graph changes; **Ticker** runs on each tick (`calc.tick`). Errors name the line and select it. Scripts and generated rows are saved in .gcalc.
- Reference panel: new **Python scripts** section (also the **?** on each script row) with a guide and five examples that add themselves to the graph (numpy plot, integral with a slider, pendulum with solve_ivp, curve_fit, spinning star on the ticker).
- `python/pack.py` builds the bundle from python-build-standalone (sha256 checked) plus numpy 2.2.6 / scipy 1.16.3 wheels. CI packs it for Windows and the Apple-chip half of the Mac app; Intel Macs say scripts aren't part of their build. Each build runs a scipy script inside the…
- `graphcalc --run-python [IN.json [OUT.json]]` runs a script row headlessly.

## #76 · 2026-12-14 · Solve keeps factored and partial-fraction answers in that form
- Solve's last pass (`tidy::final_form`, added in #70) puts every answer in its "simplest" form, and one of its rules keeps the shorter of factored and expanded. LaTeX brackets make `(x-2)(x-3)` longer than `x^2-5x+6`, so **Factor** found the factors and then a final "Collect like…
- `symbolic::polish` now looks at the operation. For **Factor**, **Expand** and **Partial fractions** (Rust or Giac) it calls the new `tidy::final_form_in`, which simplifies each factor (keeping its power) or each term on its own and puts them back in the same shape. Each step…
- Giac writes partial fractions as a fraction over a fraction, like `\frac{\frac12}{x-1}`. These are now rewritten as `\frac{1}{2(x-1)}`, shown as a step called "Write each fraction with a single fraction bar".
- Every other operation keeps the existing simplest-form rules.

## #85 · 2026-12-13 · Solve this week's daily calculus problems with steps
- **f′(a) at a 0/0 point** (the simplified derivative has a cancelled factor there): the value is the limit as x → a, by L'Hôpital with steps; a recognized-value fallback if the rules don't reach it. An exact answer that the numeric check rejects is no longer shown (it was shown…
- **Euler**: e^{iπq} = i^{2q}, so e^{iπ} = −1 inside equations.
- **Exact numeric roots**: roots found numerically that are simple numbers (1, 1 + √2, 8√5/5, (√5 − 1)/2) are written exactly when putting them in gives 0.
- **Telescoping arctan sums**: Σ c·arctan(α/(1 + f(n)f(n+1))) with f linear sums to c(±π/2 − arctan f(m)), with the telescoping shown.
- **Σ y^{(n)} = g** (sum of derivatives): (1 − D) turns it into D^K y = g − g′. y^{(n)} is never read as a power any more.
- **Unknowns of unsolved differential equations** (y(1/2), y(e^{π/2}), u(x)) give a clear error instead of being read as a letter or a product (y/2, e^{π/2}y, a Giac limit of 0).

## #84 · 2026-12-13 · Geometry mode: toolbar like desmos.com/geometry, geometry functions in every graph
- PR 7 of 8 in the feature batch: **geometry mode**, plus the geometry functions in every graph.
- A **Geo** button beside 2D and 3D, saved in the file as `"mode": "geometry"`. Like desmos.com/geometry it starts with plain paper (no grid or axes) and angles in degrees. Leaving it brings the grid and axes back. The wrench menu still changes either.
- A toolbar under the top bar, grouped as Desmos does it: **Select**. A hint line says what to click next, and Esc goes back to Select.
- Clicks on the graph go to the panel along with whatever point or object is under them. They become rows such as `A=(1,2)` and `s_1=segment(A,B)`.
- Point names show beside points. Points written with plain numbers drag (only in geometry), and gliders drag along their object.

## #83 · 2026-12-13 · Vector calculus in Solve: products, fields, Jacobians, Hessians, Lagrange, line and flux integrals
- **Typing vectors:** `(a,b,c)`, `⟨a,b,c⟩` (type `langle`) or `aî+bĵ+ck̂` (type `ihat`). Answers come back in the form typed; **Add to graph** adds a point. Named vectors and fields live on other rows: `v⃗=(1,2,3)`, `F(x,y,z)=(P,Q,R)`.
- **Vector operations:** Dot product `·` (type `*`) and cross product `×` (type `cross`).
- **Fields:** `∇f`, `∇·F`, `∇×F` and `∇²f`, each with its working.
- **Functions of x, y (and z):** new **Laplacian**, **Hessian matrix** and **Critical points** choices. Critical points are classified by the second derivative test.
- **Directional derivative:** `D_u f(1,2)`. The direction u is made a unit vector first.
- **Jacobians of a change of coordinates:** `∂(x,y,z)/∂(ρ,φ,θ)`. The maps come from rows or from the usual polar, cylindrical and spherical formulas.

## #82 · 2026-12-13 · Complex Solve: equations in z, residues, Laurent series, contour integrals, complex letters menu
- **Complex letters**: z and w are complex by default. The wrench menu has a *Complex letters* field and an *every letter complex* toggle, saved per graph; the last choice becomes the default for new graphs. Documents get the same setting from a ℂ button in the doc bar.
- `{x∈ℝ}` marks a letter real; `w∈ℂ` marks it complex for one row.
- **Equations in z**: polynomials (De Moivre roots, quadratics, rational roots), exp/log/powers/trig with every branch (k∈ℤ) plus the principal answer, and equations with z̄, Re, Im or |z| through z = x + iy.
- Answers as a+bi, then re^{iθ}, then ≈ decimals.
- **Functions of z**: Laurent series, singular points, residues, Cauchy–Riemann.
- **Contour integrals**: `∮` (type `oint`) over |z−a|=r circles or a curve C(t) defined in another row, by the residue theorem, checked numerically.

## #81 · 2026-12-13 · Check my work: name the likely mistake, carried errors, show correct step, calculator step rows
- The first wrong line turns red, and the check names the likely mistake (sign slip, dropped factor, wrong power rule, and so on).
- Lines after a wrong one that follow correctly from it are marked as carried, not wrong.
- A hidden **Show correct step** reveals what that line should have been, and can replace it.
- Works on calculator rows too: rows that start with `=`, `<` or `>` are steps of the row above.

## #80 · 2026-12-13 · Calculus tools: Taylor, Riemann, secant, Newton, epsilon-delta, revolve
- New row functions: `taylor(f,a,n)`, `riemann(f,a,b,n)`, `secant(f,a,h)`, `newton(f,x0,n)`, `epsilondelta(...)` (typed with ε δ) and `revolve(...)`.
- **+ → calculus tool** menu inserts each one already wired to sliders.
- Taylor: exact polynomial shown as the row value, with the remainder band shaded.
- Riemann: left / right / midpoint / trapezoid / Simpson / upper / lower from the row menu, with the sum shown against the exact integral. `riemann(f,a,b,c,d,n)` stacks boxes under z = f(x,y) in 3D.
- Revolve (3D mode): any horizontal or vertical axis, an angle slider, disc / washer / shell slices, and the exact volume.
- Reference panel: new **Calculus tools** section.

## #79 · 2026-12-13 · Vector fields and flow lines
- A point-valued row in x and y, such as `(y,-x)` or `F(x,y)=(P,Q)`, draws a vector field.
- The row's colour menu chooses arrows, flow lines or both. It also sets density, true or equal arrow length, colour by magnitude, and streamlines through draggable points. Animated particles are off by default.
- `div(F)` and `curl(F)` plot as a blue-to-red colour map.
- In 3D, `(P,Q,R)` fields draw arrows and streamlines, curl is a field of its own, and div is shown on a movable slice plane.
- New "Vector fields" section in the reference panel.
- Note: `(x,2)` is now drawn as a vector field. The golden test is updated.

## #77 · 2026-12-13 · Logarithmic axis scaling
- Logarithmic axis scaling in 2D, like Desmos's graph settings: the wrench menu now has **Linear | Logarithmic** under X-Axis and under Y-Axis (either or both).

## #78 · 2026-12-12 · Struve, incomplete elliptic and Jacobi functions; Mellin integrals; one-character n̂ x̄ v⃗
- All checked against mpmath in `special::tests`. `sn`/`cn`/`dn` are only functions when called, so `dn/dt` still reads as d·n/(d·t).

## #75 · 2026-12-11 · Stop Solve unit tests timing out on CI
- `symbolic::tests::answers_come_out_in_simplest_form` failed twice on the Windows runner (on PR #73 and on the main build after it merged) with "This took too long, so Solve stopped" for ∫₀¹ ln(1+x)²/x dx. The main failure skipped `publish`, so no build-N release came out.
- That case takes about 0.8 s alone in a debug build. Under `cargo test --workspace` on a 2-core runner it ran past Solve's 2 s budget. The unit tests now get a 30 s budget (`#[cfg(test)]` only). The app and the integration tests such as `solve_fuzz` keep 2 s.
- `cargo test -p graph-expr --lib`: 141 passed.

## #74 · 2026-12-10 · Delete graphs and math documents; My graphs list
- **Math documents:** hover a document in the sidebar and a trash button appears on its row, as in Desmos's graph list. There is also a **Delete…** button at the bottom of the sidebar for the open document. Deleting the open document leaves a new, empty one, and nothing more is…
- **Graphs:** ☰ now opens a Desmos-style **My graphs** drawer: **+ New blank graph**, a search box, and every graph file opened or saved in the app (plus the other graph files in those folders), newest first, with the open one highlighted. Click a graph to open it (it offers to…
- The confirmation box ("Delete “Integrals”?") opens with Cancel focused. Esc or a click outside cancels, Tab moves to Delete.

## #73 · 2026-12-10 · Reference panel: Laplace transforms
- **Definition**: 𝓛{f(t)} = F(s) = ∫₀^∞ e^{−st} f(t) dt, the limit form, exponential order, F(s) → 0.
- **Inverse transform**: 𝓛⁻¹, the Bromwich integral (1/2πi)∫_{γ−i∞}^{γ+i∞} e^{st}F(s) ds, the residue form, linearity, and how to invert in practice.
- **Table of transforms**: 1, tⁿ, tᵃ (Γ), √t, 1/√t, e^{at}, tⁿe^{at}, sin/cos/sinh/cosh, damped sin/cos, t·sin, t·cos, the resonance pairs, 1−cos bt, bt−sin bt, two-exponential pairs, sin(bt)/t, ln t, erf√t, each with where it exists.
- **Unit step and delta**: u(t−c), both second-shift forms, δ(t), δ(t−c), sifting, box functions, periodic f.
- **Properties**: linearity, first and second shifting, scaling, multiplying and dividing by t.
- **Derivatives and integrals**: f′, f″, f‴, f⁽ⁿ⁾ (written out in grey), ∫₀ᵗ f.

## #72 · 2026-12-10 · Restrictions: and / or words; fix rows stuck while dragging
- `f(x,y)=sin(x)e^{-t}{0≤x≤2π, y≥0}` showed the surface in the −x,+y and +x,−y quadrants. 3D clipping itself was fine: separate braces `{0≤x≤2π}{y≥0}` already clip exactly. The comma is the issue: a comma in one set of braces is a piecewise fall-through (`{a:1, b:1}`), so it means…
- `and` / `or` words in restrictions, as Desmos has them: `{0≤x≤2π and y≥0}` needs both, `{x<0 or y≥0}` either. Works in 2D, 3D, documents and Solve (lexer maps `\operatorname{and}` / `\operatorname{or}` to ∧ / ∨).
- Typing `and` / `or` in the editor makes the operator names.
- Vendored MathQuill: autocommands now see letters that are already part of an operator name, so `floor` still fires after its `or` becomes the operator name `or`.
- Keyboard help: new line about joining restrictions.

## #71 · 2026-12-06 · Solve this week's daily calculus problems with steps
- **Differential equation rows feed other rows.** `y(2)`, `y''(e)`, `lim y(x)` and `f(5)` now use the solved equation on another row: in any letters (`x''=-9x` in t, `3f'(x)+f(x)^2=f(x)`), with Giac's general solutions fitted to the row's point natively, and a checked numeric…
- **Implicit rows:** `y^5+y=x` then `y''(2)`: implicit differentiation with steps, y found from the equation at that x.
- **Spurious constants dropped:** after squaring, a constant that fails the equation is dropped with a step ("Drop C=−62").
- **Cauchy–Euler with forcing** via x=e^t, then t=ln x back. **Forced 2×2 systems** x'=ax+by+p(t), y'=cx+dy+q(t) by elimination, checked in both equations.
- **Floor/ceiling integrals** split at whole numbers and added with power sums (333300, not ≈333293).
- **Improper integrals:** numeric areas must settle (with an x=e^t log substitution for slow tails), so no more false "diverges" or confident wrong numbers; x^k e^{ax} limits at ∞; Si/Ci/Ei antiderivatives with their limits; ln(x^b)=b ln x.

## #70 · 2026-12-06 · Solve: simplest exact answers, with every simplification shown
- Cancel common factors, including shared exponentials (e^{3t}/e^{t}) and polynomial gcds: (x⁵−1)/(x−1)
- Rationalize denominators (conjugates and roots)
- Combine logs into one: 2 ln 2 + 2 ln 5 − 2 ln 6 → 2 + 2 ln(5/3)
- 1/tan u → cot u with exact values: 1/tan(π/2) → 0
- Undo inverse functions of function values: arccosh(e/2 + 1/(2e)) → 1
- Γ(a+1) = aΓ(a) and the reflection formula; factor when shorter

## #69 · 2026-12-06 · Add a Mac version of the app
- **Window:** the same winit + wry code as Windows. On a Mac the panel is a WKWebView over the graph's Metal surface. Mac-only pieces live in `crates/app/src/gui/macos.rs`: AppKit open/save panels and alerts, a menu bar (an Edit menu so ⌘C/⌘V/⌘X/⌘A work in the panel, Quit closes…
- **Keys:** ⌘ wherever Windows uses Ctrl, as Desmos does on a Mac. The panel already accepted ⌘; `ui/mac.js` (Mac build only) reads ⌘⌥ shortcuts from the physical key (Option changes the letter typed) and shows ⌘ ⌥ ⇧ in tooltips, menus, help and the reference panel.
- **Giac:** built for arm64 and x86_64 with Xcode's clang and GeoGebra's prebuilt macOS GMP/MPFR, embedded in each half of the app, and written to `~/Library/Application Support/graphcalc` when first needed. App data (autosave, settings, Daily archive) lives there too.
- **Daily view:** unchanged code; the hidden page loads in WebKit instead of WebView2.

## #68 · 2026-12-05 · Daily view: label days by the local date
- `ui/daily.js`: new `localParts()` turns the site's date into the local date at Sydney noon of that day (01:30 UTC), the local day the problems are up for most of. Day headings and document titles use it.
- The archive still stores the site's own day number and Sydney date, so fetching and old archives are unchanged; old entries just display with the new date.
- Documents already made keep their names.

## #67 · 2026-12-01 · Keep half-open intervals like [n, n+1) when typed
- Typing `[n, n+1)` showed `[n, n+1)` on screen, but closing a `[` with `)` (or a `(` with `]`) only swapped the bracket's character. The vendored MathQuill never told the field it was edited in that case (its `reflow` call sat inside the "move things out" branch). So the…
- `Bracket.createLeftOf` now always bubbles `reflow` after closing an opposing bracket, as upstream MathQuill does. The editor, saved documents, undo and re-renders all keep `[)` and `(]`.
- The engine already reads half-open intervals in sets (`x\in[0,1)`, restrictions, ∀/∃). Added Solve tests: `sin x=0, x∈[0,2π)` leaves out 2π, `(0,2π]` leaves out 0, and `x^2=4` with a row `x∈(-2,3)` gives `x=2`.

## #66 · 2026-11-30 · Fix x(12-2x)^2, add sgn(x), and update the app from GitHub
- Three changes in one PR, as asked.
- `x(12-2x)^2` was read as `(x(12-2x))^2` in the graph engine and Solve, so `V(x)=x(12-2x)^2` gave `V(2)=256` instead of 128 (from the 2026-12-01 daily solver run). The parser reads `x(...)` as one call before it sees the `^`. Only later, once the rows are known, does `x` turn out…
- `Expr::product_power` rewrites `a(b)^n` and `a(b)!` into `a·(b)^n` and `a·(b)!` when `a` isn't a function. Every reader that turns `a(b)` into a product checks this first: graph lowering, undefined tracing and fast sums, Solve, the Giac writer, matrices (`A(B)^2` is A·B²) and…

## #65 · 2026-11-30 · Solve this week's daily calculus problems with steps
- `f'(a)`, `f''(a)` and `f^{(n)}(a)` with a number `a` now differentiate first and put `a` in after. Before, Solve differentiated the constant f(a) and returned 0. The steps show f⁽ⁿ⁾(x), then the value, then a finite-difference check.
- `f^{(5)}(2)` is read as the 5th derivative. It used to be read as 2f⁵.
- For orders above 12, an n-th derivative pattern handles sines, cosines, exponentials and polynomials. Products of sines and cosines go through product-to-sum first. Big powers like 2²⁰²⁵ stay exact.
- `d⁵/dx⁵ f(x)` was wrong because multiplying out (x−2)ᵏ factors made huge coefficients that cancelled. `nice` now rejects a form whose value is lost to rounding.
- Polynomial families defined by a recurrence are unrolled: `P_0`, `P_1`, `P_{n+1}(x)=2xP_n(x)-P_{n-1}(x)`, and Laguerre-style forms with the index in the coefficients.
- `x^9+x^8+\dots+x+1` is accepted. A bare `x` ends a run of powers.

## #64 · 2026-11-29 · Daily view: show problems written with \,dx instead of a blank box
- MathQuill can't read the thin-space commands `\,` `\;` `\:` `\!`. When it hits one, it leaves the whole box empty and doesn't throw an error. `tidyMath` in `daily.js` removed them only when no letter came next, so `\,dx` got through, and any problem that ends `\,dx` showed up…
- Across the archive this blanked four problems: 30 Nov Integral Easy, 29 Nov Integral Hard, 28 Nov Differential Hard and 27 Nov Differential Medium.
- `tidyMath` now strips spacing commands everywhere. It skips a `\\` so its second backslash isn't mistaken for one of them.
- A control space (`\ `) at either end of a math run is dropped. Before, 27 Nov Integral Beginner got a stray `\` between "Let f(x) = …" and "Evaluate …", plus an empty math piece.
- `staticMath` now checks whether MathQuill typeset anything. If it didn't, the LaTeX is shown as monospace text with a tooltip, so a future command MathQuill doesn't know can never blank a problem again.

## #63 · 2026-11-25 · Add a Daily problems archive for dailyintegral.com
- **Fetch today's problems** gets all ten free problems: Integral Beginner/Easy/Medium/Hard, Derivative Easy/Medium/Hard, Differential Easy/Medium/Hard, with the site's two hints each. They are saved in `daily.json` beside the autosave, so they stay after the site moves on (its…
- **Fetch when the app opens**: a setting, **off by default**, so a fresh install never goes online by itself.
- Hints and solutions are hidden until **Reveal**. The site's worked solutions are paid, so **Reveal solution** runs the app's Solve and shows its steps. It works on the integral, the value the problem asks to find (with the given definitions), or the differential equation (with…
- **Open day as a document** makes a new document titled `Daily Integrals 11-25` (month-day) in a `Daily Integrals` library folder, with every problem under a `Problem n: Kind (Level)` heading.
- **Add to a document…** (one problem, or the ticked ones) appends to the bottom of a chosen document. The open document takes them as one undoable step; another one is written and then opened.

## #62 · 2026-11-21 · Keep k̂ on the line beside fractions and subscripts
- Follow-up to #61. The hat box used `vertical-align: bottom`, so in any row with something hanging below the line (a fraction, a subscript), k̂ dropped to the bottom of the line, below the rest of the text. It now uses `baseline`, so the letter under the hat sits on the line like…
- Measured in headless Chromium on the real panel, `y=2\hat{k}+\frac{1}{2}`: before, k sat 12.6px below the 2; after, they share a baseline. Same for `a=\hat{\theta}+x_1`.

## #61 · 2026-11-20 · Add hat accents: type hat for k̂
- **Editor**: new `\hat` command in the vendored MathQuill (with `\widehat` read as the same), `hat` added to autoCommands. Once the hat holds a letter, the next key steps out of it, so `hat k+1` types as k̂+1 and `hat k_1` as k̂₁. Letters that could still spell a Greek name stay…
- **Engine**: the lexer reads `\hat{k}`, `\hat k`, `\hat{\theta}` as a name of its own (stored as `k` + U+0302), separate from `k`. It can be defined, used in functions, graphed, given a slider, subscripted. Anything but one letter under a hat gives "A hat goes over one letter…
- **Solve / Copy as LaTeX**: all name-to-LaTeX paths now share `format::letter_latex`, which writes `\hat{k}` back. Giac names map the hat to `QH`.
- **Copy as text**: `\hat` and `\vec` become combining accents (k̂, v⃗).
- **Desmos export**: Desmos has no hats, so `\hat{k}` exports as `k_{hat}` and `\hat{k}_1` as `k_{hat1}`.
- Functions reference (Ctrl+/) lists it under Graphing.

## #60 · 2026-11-19 · Add Series and Convergence tests to the reference panel
- Two new chips in the reference panel (Ctrl+Alt+R), after Integrals:
- **Series**: geometric (finite, infinite, Σnrⁿ, Σn²rⁿ), arithmetic, sums of powers (Σk … Σk⁴, odd numbers), p-series and harmonic (Basel, π⁴/90, odd squares), alternating (ln 2, Leibniz, error bound), telescoping, sums for e and π, Taylor series (general, Maclaurin, Taylor…
- **Convergence tests**: divergence, geometric, p-series, integral (with error bounds), comparison, limit comparison, ratio, root, alternating series, absolute vs conditional, and a "choosing a test" list.
- Each Taylor/Maclaurin and named series shows its expanded form (1 + x + x²/2! + …) underneath in grey, which is for reading and never inserted (new `ex` field on an item). Where each series converges is in the grey note.

## #59 · 2026-11-19 · Drag the expression list's edge to resize it
- The graph resizes live while you drag.
- Limits: the list is at least 250 px wide, and the graph always keeps at least 200 px (rechecked when the window is resized).
- The width is remembered across restarts (`panelWidth` in the app's `documents.json` state, not in graph files).
- Double-clicking the divider resets it to 380 px.
- The reference panel (Ctrl+Alt+R) keeps its 400 px and sits beside the widened list. Hidden in Document view.
- Long expressions still scroll sideways inside a row.

## #58 · 2026-11-17 · Real analysis proof symbols: number systems, logic, sets, proof blocks
- Number systems: `;N ;Z ;Q ;R ;C ;P ;A ;I ;H ;O ;F ;eR`. Variants are typed as ℕ_0, ℤ^+, ℝ^n, ℤ_n and so on.
- Logic: `;fa ;ex ;nex ;uex ;not ;and ;or ;xor ;=> ;<== ;<=> ;-> ;top ;bot ;tf ;bec ;qed ;eqv ;:=`
- Sets: `;in ;nin ;owns ;sub ;sbe ;psub ;nsub ;nsbe ;spr ;spe ;cup ;cap ;bcup ;bcap ;sm ;es ;cmp ;pow ;cart ;card ;set ;mid ;nmid`
- Analysis: `;sup ;lub ;glb ;lsup ;linf ;ap ;cong ;ll ;gg ;mt ;comp ;cl ;itr ;bd`
- MathQuill renders all of these and round-trips them (`\mathbb{R}`, `\nsubset`, …). Pasted Unicode (∀ ∈ ℝ ∖ ℚ …) becomes math.
- `;proof ;thm ;lem ;defn ;cor` start a block. Proof shows an italic *Proof.* and ends in a right-aligned ∎.

## #57 · 2026-11-17 · Add statistics tools and line the normal helper's y axis up with the mean
- Desmos-style statistics, plus clearer axes in the wrench menu's normal distribution helper.
- **Summaries:** stdev, stdevp, var, varp, mad, quantile, quartile, cov, covp, corr, spearman, count, tscore.
- **Distributions:** normaldist, tdist, binomialdist, poissondist, uniformdist, chisqdist, fdist, expdist, geodist, gammadist and betadist, with `.pdf`, `.cdf` and `.random`, plus quantile/mean/stdev. A distribution row draws its curve. Discrete distributions draw bars. The Find…
- **Random draws:** random and shuffle, with a seeded ⚄ re-randomize button. The seed is saved in the file.
- **Plot rows:** histogram, dotplot and boxplot, with Desmos's bin alignment, count/relative/density heights, offset and box height options.
- **Tests and intervals:** stats, ttest, ittest, ztest, proptest, 2proptest, chisqtest and chisqgof, with t, z, proportion and two-sample confidence intervals. There is a tail picker (<, ≠, >).

## #56 · 2026-11-16 · Axis steps and a normal distribution helper in the wrench menu
- X-Axis gets **Step** and **Center** fields, Y-Axis gets **Step**. Empty reads "auto" (the zoom picks, as before). They take LaTeX, so `\pi/2` or a slider name like `s` works; π steps are labelled π/2, π, 3π/2…
- **Normal distribution** helper: μ and σ fields (numbers or slider names, followed live as sliders move). It centres the x axis on μ in steps of σ.

## #55 · 2026-11-13 · Plot differential equations in phase space
- for an equation of order n: the independent variable, y, y', …, y⁽ⁿ⁻¹⁾
- for a system: t, x, y
- The **through** points then give the two plotted quantities, so (1, 0) means θ = 1, θ' = 0. A box under the row holds each starting value the axes leave off, and t₀ only shows when the equation reads t.
- When you change the axes, the points are rewritten so every solution keeps its start.
- You can now write the unknown as a Greek letter that depends on t: `θ''`, `\frac{d^2θ}{dt^2}`, `ω' = …`. It's read as y(x), and the menus show θ, θ′ and t. Solve writes its working in θ and t too. The answer row it adds stays in y and x so it lines up with the default plot.
- Solve reads initial points by the row's axes, so a phase-space point still gives the right initial conditions.

## #54 · 2026-11-12 · Solve partial differential equations (heat, wave, Laplace, first-order)
- **Heat equation**: by default, the separated solution `u = e^{-αλt}(A cos √λ x + B sin √λ x)`. With rows for both ends and the start (`u(0,t)=0`, `u(1,t)=0`, `u(x,0)=f(x)`), you get the Fourier series. Its coefficients are exact where possible (`x(1-x)` gives…
- **Wave equation**: `F(x-ct)+G(x+ct)`. With only start rows it uses d'Alembert's formula, and with end rows it gives a Fourier series that uses `u_t(x,0)=g(x)` for the starting speed.
- **Laplace's equation**: the separated general solution. It can't fit boundary conditions yet.
- **First-order** (`a u_t + b u_x + c u = 0`): solved by characteristics. A row `u(x,0)=f(x)` gives the exact solution.
- **General solution** is offered whenever condition rows exist, and it ignores them.
- Every answer is put back into the PDE (and checked against its conditions) before it is shown. Nonlinear, inhomogeneous, variable-coefficient and other unsupported PDEs each get an error that says why.

## #53 · 2026-11-12 · Read ∂f/∂x with the function on top
- The parser now takes whatever follows the ∂ (or d) on top as the thing to differentiate: `∂f/∂x`, `∂²u/∂x²`, `∂²f/∂x∂y`, `df/dt`.
- A bare `f` that a row defines as a function means f at its own variables, both in the calculator (`g(x,y)=∂f/∂y`, then `g(1,2)` gives 12 for f = x²y³) and in Solve.
- A letter nothing defines (as in `∂u/∂t = ∂²u/∂x²`) used to be quietly treated as a constant. Solve now says the row is a PDE it can't solve yet, and Giac isn't handed it.

## #52 · 2026-11-10 · Partial derivatives, and infinite bounds for sums, products, integrals and limits
- Type `partial` for ∂ and `nabla` for ∇ (also on the keypad under Calculus). Parses `∂/∂y`, mixed `∂²/∂x∂y`, `∂³/∂x²∂y`, higher `d²/dx²`, and `∇f` as a point of partials. Mismatched orders give a clear error.
- They graph and evaluate like `d/dx` (the engine's derivative already holds other variables fixed).
- Solve shows the working with ∂ and says what is held constant. A row in several variables also offers ∂/∂ for each variable, **Gradient ∇** and **Total differential** (`df = 2xy dx + x² dy`).

## #51 · 2026-11-09 · Expand Solve: degree mode, new problem types, exact answers, limits with steps
- Every answer is still checked numerically before it is shown.

## #50 · 2026-11-09 · Let functions call themselves, as Desmos does
- New `graph-expr/src/recursion.rs`. A function that calls itself, or a group of functions that call each other, gets lowered once into a `Recursion`, and its calls are worked out when the program runs. They aren't inlined forever anymore.
- `Low::Recur` / `Low::SelfCall` and `Op::Recur` in compile.rs. `y = F(x)` graphs on the CPU (WGSL turns it down, the same way it does for integrals). Interval bounds treat it as unknown, and derivatives use central differences.
- Calls with lists broadcast: `f([1,2,3])` gives `[1, 2, 6]`.
- These walks over function bodies were exponential on Fibonacci-style calls, so they now visit each name once or skip recursive functions: units.rs, `reads_whole_lists`, the undefined trace, and the fast scalar and compile paths.

## #49 · 2026-11-08 · Show undefined values, add a polar grid and Desmos-style graph settings
- A value row that is undefined now shows what caused it: `f(π/2)` with `f(x)=tan x` shows `= 1/0 = undefined`. It used to show 1.633×10¹⁶. Likewise `1/0`, `0/0`, `ln(0)`, `√(-4)`, `arcsin(2)`, `Γ(-2)` and `0^{-2}`, and the cause follows through variables and functions.
- sin, cos, tan, sec, csc and cot are exact at their zeros and poles, so `sin(π) = 0` and `tan(π/2)` is undefined. A plain overflow such as `e^{1000}` still shows ∞.
- The ⚙ placeholder in the top bar is now a wrench menu with these options: Cartesian or polar grid, Grid, Minor Gridlines, X-Axis/Numbers, Y-Axis/Numbers, and Radians or Degrees.
- The settings are saved in the .gcalc file (only when they aren't the defaults), autosaved, and carried through Desmos import and export (`polarMode`, `degreeMode`, `showGrid` and so on).
- Polar grid: circles at the major and minor spacing, spokes every 15°, and angle labels every 30° (π/6 … 11π/6, or 30° … 330°) just inside the edge of the graph.
- Degree mode: trig functions take degrees, inverse trig functions return degrees, and θ is in degrees in polar rows (default domain 0–2160°) and in regions.

## #48 · 2026-11-04 · Reference panel (Ctrl+Alt+R), one-sided limits, and ⌊x⌋ / ⌈x⌉ brackets
- This PR has three parts, each in its own commit.
- **Graph view:** it opens beside the expression list, over the left edge of the graph. The window widens the WebView strip while the panel is open (`reference` message → `panel_bounds`).
- **Document view:** it opens on the right of the page.
- **Search and navigation:** typing filters as you go, and the section chips jump to each section.
- **Inserting:** clicking one side of a formula types that side at the cursor. The **+** button types the whole formula. Nothing is inserted unless you click.
- **Contents:** Everything on the Lamar trig cheat sheet, plus triple angle, power reducing, a sin + cos combination, the tangent half-angle substitution, and Euler's formula and De Moivre.

## #47 · 2026-11-02 · Allow expressions in subscripts, like H_(2n-1)
- `(` typed straight after `_` stays in the subscript, so `H_(2n-1)` gives `H_{(2n-1)}`. The subscript ends where that bracket closes, so `H_(2n-1)+1` and `H_(2n-1)x` put the rest after it.
- Arrow keys step into a subscript that holds an expression so it can be edited. Plain ones like `a_1` are still skipped, as in Desmos.
- `a_n+1`, `t_rack=2` and `J_n(x)` type exactly as before.
- A row `H_n = …` with a one-letter subscript also says what H is at any subscript: `H_{2n-1}`, `H_5`, `H_{3m}` and `H_m` are that row worked out at 2n-1, 5, 3m and m. If a row sets that exact name (`H_4 = 7`), that row wins.
- This works in the calculator, Solve (built-in and Giac) and document line checks.
- `J_{n+1}(x)` is a Bessel function of order n+1.

## #46 · 2026-11-02 · Show absolute value as |x| bars, as in Desmos
- Typing `abs` turns into `|▢|` with the cursor inside, like Desmos (new `abs` autocommand in the vendored MathQuill; `abs` removed from the operator names).
- The `abs` button in the keypad's functions menu inserts bars.
- Rows and document lines saved with `abs(x)` open as `|x|`, including nested ones.
- The functions reference lists only `|x|`.

## #45 · 2026-11-02 · Read ψ(2), Γ(5) and the other letter functions as functions in Solve and documents
- The calculator already reads Γ(x), ψ(x), ζ(s), B(a,b), W(x), K(k), E(k) and J_n(x) as special functions. Solve, which documents also use, has its own converter, and that converter read them as a letter times its argument. So ψ(2) became 2ψ, Γ(5) became 5Γ, K(0.5) became K/2, and…
- `symbolic/convert.rs`: an `Apply` whose name is one of these letter functions now becomes a call, the same way `analyze` handles it. If another row sets the letter (for example `K=3`), it is still a product. `Defs` now records names that other rows set.
- Special-function values with a fractional part are now shown as decimals. Without this, K(0.5) would show as 421437588703149/250000000000000.
- `check.rs`: step checking no longer treats ψ(2), J_0(x) and the other letter functions as unknown letters.

## #44 · 2026-11-02 · Fix small, high-sitting brackets in documents
- MathQuill scales `( )`, `[ ]`, `| |` and roots from the measured height of their contents when the math is typeset. Document lines (opened documents and lines added by **Insert steps**) were typeset before the line was attached to the page, and documents opened while the graph…
- `app.js` now re-sizes any math the first time it is actually on screen (a MutationObserver plus one animation frame), and re-sizes all visible math when the view switches between graph and document. It runs the bracket reflow on the math's contents only, not the field's root…

## #43 · 2026-11-02 · Check each step of a document (Phase D7)
- **F9**, or the **Check steps** button, checks every group of steps.
- **Check as I type** is a toggle in the bar. When it's on, leaving a changed line rechecks that line's group. It's off by default, and the setting is remembered.
- Editing a line clears its mark.

## #42 · 2026-11-01 · Read "..." outside lists, and solve n-fold integrals written with it
- **The count is a number:** the chain is written out. `1+2+...+10` = 55, `2\cdot4\cdot...\cdot8` = 384, and `x_1x_2...x_3` uses x₁, x₂, x₃ from other rows.
- **The count is a letter:** the chain becomes a Σ or ∏ over an index the row doesn't use. `1+2+...+n`, `1^2+2^2+...+n^2`, `2+4+...+2n` and `\frac{1}{1\cdot2}+...+\frac{1}{n\cdot(n+1)}` all follow a slider for n.
- **n-fold integrals and the rest:** rows like `I_n=\int_1^2\int_2^3...\int_n^{n+1} f(x_1x_2...x_n)dx_1dx_2...dx_n` give no warning. So does `\int_0^1\int_0^1...\int_0^1`, which takes its count from the differentials. Lists still use `...` as before.

## #41 · 2026-11-01 · Graph blocks in math documents (Phase D6)
- **Graph button**: a live line that draws a curve gets a **Graph** button (or Ctrl+Shift+G). It puts the line in a graph block under the line, or under its group of steps. More lines can go into the same block.
- **Drawn by the calculator's engine**: the page sends `docGraph` with the block's rows, view and size. Rust draws it offscreen with the window's GPU (`headless::block_png`) and sends back a PNG. It renders at 2× or more, so it stays sharp on screen and in the PDF.
- **Stays live**: rows that came from a document line follow that line. The live definitions above the block also apply (`a = 2` above sets `a`).
- **Pan and zoom in the page**: drag to pan, scroll to zoom. The current picture moves with the view while the next one is drawn. Only one request is in flight at a time, and nothing is redrawn when nothing changed.
- **Open in graph view** (or Shift+Enter, or a double-click): The block's rows and view replace the calculator's graph, with a "Graph in *document* · Done" bar.
- **File format**: `.gcdoc` keeps each block's rows, view and height (`docs.rs` validates them), so documents stay self-contained.

## #40 · 2026-11-01 · Strong solver: embed Giac (Phase D5)
- **Giac worker** (`giac/`): a small C++ program built from GeoGebra's Giac mirror (pinned commit) with MSYS2 clang64 and static GMP/MPFR. It reads one command per line and answers each with Giac's text and its LaTeX. The worker is 18.3 MB, and CI caches it.
- **Embedded in the exe**: when `GIAC_WORKER` is set, `build.rs` builds the worker into graphcalc.exe. On first use the app writes it out to `%LOCALAPPDATA%\graphcalc` and keeps it running between problems. The exe is now 31.7 MB and still a single file.
- **Cancelling**: the worker runs in its own process, so Esc in a document really stops it, and it also stops itself after 30 s.
- **`graph-expr/src/cas.rs`**: Writes a row and the definitions from other rows as Giac commands. Names get a `QQ` prefix, because Giac reads `_t`, `_s` and similar as units.
- **Order**: Rust is tried first and Giac is the fallback. Giac's choices (factor, partial fractions, series, Laplace/inverse, integrate, differentiate) are added after Solve's own.

## #39 · 2026-11-01 · Live math in documents and special functions (Phase D4)
- Phase D4 of the math document plan.
- **Ctrl+L** (or the dot beside a line) makes a document line live. A live line is worked out like a Desmos row, and its value shows on the right. This covers units, matrices, lists and complex numbers. Every other line stays typeset.
- **Ctrl+Shift+L** makes a whole group of steps live.
- `a = 3` defines `a` for the live lines below it. Defining a name again starts over from that line, so each problem can have its own `x` and `f`. The live lines are sent to the engine in chunks for this.
- A step that starts with `=` is worked out from its right side.
- Errors and undefined names show as a small `!` with a tooltip.

## #38 · 2026-11-01 · Export math documents as PDF (Phase D3)
- **Export PDF dialog** (button in the document bar, or Ctrl+P). The choices are remembered in `documents.json`. It asks for: your name for the header
- **Engine side:** a save dialog suggests the document's own name, then `ICoreWebView2_7::PrintToPdf` writes the PDF.
- **Print styles** (`@media print` in `doc.css`) show only the title and the lines. They leave out the app chrome, empty lines, separators, the focus bar and the cursor, keep equation numbers, keep lines whole across pages, and add the optional page breaks.
- **New dependencies:** `webview2-com 0.39` and `windows-core 0.62`, the same versions wry already uses, so no new crates are compiled.

## #37 · 2026-10-31 · Document speed tools: steps, references, shortcuts (Phase D2)
- This is Phase D2 of the document plan.
- **Steps:** pressing Enter after a line with a top-level relation (`=`, `<`, `≤`, `⇒`, `\to`, ...) makes the next line a step. Steps line up on the first relation of each line. Lines are measured in the DOM and the math is padded so the relations sit in one column.
- **Equation numbers:** every group that contains a relation is numbered, and the number shows as (n) in the gutter.
- **Problem headings:** Ctrl+Alt+P inserts the next "Problem N" heading with a math line under it.

## #36 · 2026-10-31 · Add a math document view (Phase D1)
- **Switching views:** a **Doc** button in the expression panel's top bar or Ctrl+Alt+D opens the document. **Graph** or Ctrl+Alt+G goes back. In the Document view the WebView fills the window and the graph stops drawing.
- **Lines:** every line is a MathQuill math line with the calculator's Desmos settings, the size of a Desmos row (19px).
- **Undo and redo:** typing in one line is one step, and a new or removed line starts the next one.
- **Files:** documents save as you type (400 ms after you stop) to `.gcdoc` JSON files in `Documents\Graph Calculator`. The folder is found with `SHGetKnownFolderPath`, so it still works when OneDrive has moved Documents.
- **Restart:** the app reopens the last view and the last document.
- **Code layout:** `crates/app/src/docs.rs` checks, names and lists files and has unit tests. `crates/app/ui/doc.js` and `doc.css` are the editor. While the document shows, the graph panel's own shortcuts in `app.js` do nothing.

## #35 · 2026-10-29 · Let actions set matrices, and type matrices in place
- Parser/lexer read `\begin{bmatrix}` as the same `[[...],[...]]` literal the matrix layer already handles (empty cells are 0).
- MathQuill is now vendored unminified with the matrix command added near the end; the header notes the modification.
- Matrix entries only show as fractions when they really are one (7651.9069… was showing as 2219053/290).

## #34 · 2026-10-29 · Drag rows by their tab to reorder them
- Press a row's left tab (number or color icon) and drag: the row lifts with a shadow, the others slide aside to show where it will land, and releasing drops it there. Works for expressions, notes, tables and matrices.
- A press that moves less than 4 px stays a click, so the icon still hides/shows the graph and a long press still opens the style menu.
- The list auto-scrolls when dragging near its top or bottom edge.
- Each move is its own undo step (Ctrl+Z / Ctrl+Y).
- The app has no folders yet, so there is nothing folder-specific to handle.

## #33 · 2026-10-29 · Solve differential equations and harder integrals; graph integrals without bounds
- **First order:** direct integration, integrating factor, separation of variables (it solves for y and folds constants together, e.g. ±e^C becomes C, and logs are combined), Bernoulli, exact equations (with a μ(x) or μ(y) integrating factor when needed), and homogeneous equations…
- **Higher order:** repeated integration, constant coefficients via the characteristic equation (real, repeated and complex roots; letters like ω allowed; exact roots for even quartics), undetermined coefficients (including resonance), variation of parameters, Cauchy–Euler, and…
- **Systems:** `x' = ax + by, y' = cx + dy` solved by eigenvalues (distinct, repeated, complex).
- **Initial conditions:** the row's initial point and derivative boxes pick out the constants, so **Add to graph** draws the exact curve over the numerical one. A **General solution** chip keeps C, C₁, C₂, and these become sliders.

## #32 · 2026-10-29 · Type any Greek letter and use it as a variable
- Every Greek letter Desmos spells out now autocompletes in all fields: `omega` → ω, `Delta` → Δ, and so on.
- MathQuill turned the `psi` inside `epsilon`/`upsilon` into ψ before the word finished; that `i` is now written plainly so the whole word becomes ε / υ.
- A Greek keyboard's characters become the same commands, and the lexer reads raw Greek characters (e.g. pasted `ω`) as the same letters.
- π, τ, e stay constants; θ stays the polar angle, and ρ, φ, θ stay spherical coordinates in 3D, as before.
- Help box lists the Greek shortcut. Golden tests cover Greek sliders, functions, pasted characters and 3D.

## #31 · 2026-10-28 · Lift the 10,000-element list limit
- Ranges, list comprehensions and `join()` no longer stop at 10,000 elements. A list too big for memory (e.g. `[1...10^{15}]`) shows "There isn't enough memory for a list of … elements" instead of crashing.
- Sums and products keep Desmos's 10,000-term limit (unchanged).

## #30 · 2026-10-28 · Fix variable sliders that stopped moving
- Sliders for rows like `a=1` showed up but dragging them did nothing.
- The matrix tools (#26) put the transformation view's hidden `t` slider into every expression row, ahead of the slider box. `row.range` was found with `el.querySelector('input[type=range]')`, so it grabbed that hidden input and the visible slider had no handler. The lookup now…
- Checked in the panel harness with Playwright and `graphcalc --analyze`: on main, clicking near the right end of `a`'s slider leaves `a=1`; with this change it becomes `a=8.12`. `cargo test -p app` passes.

## #29 · 2026-10-28 · Type infinity for ∞ in integrals and bounds
- Typing `infinity` or `infty` becomes ∞, as in Desmos (MathQuill autoCommands).
- ∞ key in the keypad's **functions** panel, under Calculus.
- Help box and README mention it.

## #28 · 2026-10-28 · Higher-order, implicit and system differential equations
- **Any order up to 6.** You can write `y''=-0.3y'-y`, `y'''=…`, or `\frac{d^2y}{dx^2}=…`. The row gets a box for each of y'(x₀) through y⁽ⁿ⁻¹⁾(x₀) next to the **through** points. Each box takes a number for every point, or a list with one value per point, and starts at 0.…
- **Not solved for y'.** Equations such as `(y')^2+y^2=1`, `xy'+y=0` or `y''+y=0` are solved numerically for the highest derivative. Newton's method keeps each curve on its own root. Every root at the starting point gets its own curve, and the slope field shows a mark for each…
- **Systems.** `x'=f,y'=g`, `(x',y')=(f,g)` and `\frac{dx}{dt}=…,\frac{dy}{dt}=…` all work, in x, y and t. A system draws a direction field of arrows when it doesn't use t. Each point gets a trajectory from t = 0, run both ways. A trajectory stops when it closes a loop, reaches a…
- Mistakes give clear messages: `x'` on its own, an inequality, order 7 or higher, and a 3D graph each say what's wrong. `y'` is never offered as a slider.
- Initial derivatives are saved and undoable like the points. The help box lists the new forms.

## #27 · 2026-10-28 · Add a Solve button that works rows out symbolically, with steps
- **Equations** (any letter): isolate by undoing operations, clear fractions, factor, quadratic formula (complex roots noted), rational root test and division, x² substitution, u-substitution (e^{2x}−3eˣ+2, 2cos²x−cos x−1), squaring radicals and dropping extraneous roots, general…
- **Inequalities**: sign chart, answer as intervals (single interval is addable as a shaded row).
- **Expressions**: exact simplify (fractions, √12 = 2√3, sin²+cos²=1, cancelling common factors), expand, factor over ℚ, roots for `y=` / `f(x)=` rows (added as x-axis points).
- **Derivatives** with each rule (sum, constant multiple, product, quotient, power/chain, exponential, logarithmic differentiation, function table), including higher order and f'(x).
- **Integrals**: table, linearity, u-substitution (with back-substitution for linear u), partial fractions (repeated linear and irreducible quadratic), integration by parts (LIATE), odd powers of sin/cos, eˣ·sin/cos; definite via FTC, checked against quadrature, with…
- Functions defined in other rows are expanded; other letters are treated as constants (`ax+b=0` gives x = −b/a).

## #26 · 2026-10-28 · Add matrix tools: matrix rows, det/inv/rref/eigen, transformation view
- **Matrix rows**: + then **matrix**, or type `matrix` in an empty row. A name (A, B, ... picked automatically) and a 2×2 grid to start. Cells can use sliders. Enter moves to the next row of the grid, and buttons under the active matrix add or remove rows and columns (up to 20×20).
- **Using matrices in other rows**: `\det(A)`, `A^{-1}` / `inv(A)`, `A^T` / `transpose(A)`, `AB`, `2A`, `A+B`, `A^3`, `rref(A)`, `rank`, `trace`, `A[2,1]`, `identity(3)`, `B = A^{-1}`, and `[[1,2],[3,4]]` written out. Matrix results show under the row as a bracketed grid, with…
- **Eigen**: `eigenvalues(A)` gives a list, including complex ones (computed with shifted QR on the Hessenberg form). `eigenvectors(A)` gives them as columns and draws each as an arrow on its dashed span.
- **Points and curves**: `A(1, 2)` moves a point, and `A(\cos t, \sin t)` moves a curve.
- **Transformation view**: a 2×2 matrix gets **Show transformation**. The grid, the unit square (whose area is det A) and the arrows for (1,0) and (0,1) animate from the identity to A, 3Blue1Brown style, with a play button and a t slider. The eigenvector lines show as dashed. It…

## #25 · 2026-10-28 · Draw Mandelbrot and Julia sets, cobwebs and bifurcation diagrams
- `mandelbrot()`: the Mandelbrot set in the row's colour. `mandelbrot(n)` sets the iteration count. Without it, the count rises with zoom (250 at the default view, a few thousand when deep).
- `julia(c)`: the Julia set of z² + c. `c` can be complex (`-0.8+0.156i`), a point, or sliders (`julia(a+bi)`). `julia(c, n)` sets the iterations.
- `cobweb(f, x_0, n)`: with `f(x) = …` defined, draws the cobweb staircase from x₀ for n steps (20 by default). It's drawn as lines, and a list of starts draws one path each.
- `bifurcation(f, x_0)`: with `f(r, x) = …` defined, shows where x settles for each r along the x axis. Orbits start at x₀, which defaults to 0.5.

## #24 · 2026-10-27 · Plot complex functions of z: domain coloring and a warped grid
- A bare expression in **z** (`z^2+1`, `\sin z`, `f(z)` for a defined f, `[1,2]z` for one plot per element) is a complex function plot, with z = x + iy. A row that defines `z` turns it back into an ordinary variable, and a z bound by a comprehension or sum isn't free.
- **Colors** (the default) is domain coloring on the GPU. The hue is the angle of f(z), red where f is a positive real. Zeros go dark and poles go light, and there are faint steps where |f| doubles, faded out where they crowd together. The coloring sits over the grid and under the…
- **Grid** (in the row's style menu, next to Colors) draws the view's minor grid lines carried through f. Lines of constant real part are drawn in the row color, and lines of constant imaginary part are drawn fainter. A function the GPU can't run, such as a factorial, falls back…
- `sin cos tan csc sec cot sinh cosh tanh ln log` now take complex numbers, for constants (`\sin i`) as well as plots.

## #23 · 2026-10-27 · Slope fields for y' = f(x, y) with draggable solution curves
- `y'=f(x,y)` or `\frac{dy}{dx}=f(x,y)` draws a slope field across the view. The marks sit on a 1-2-5 lattice so they line up with the grid and don't move while you pan.
- A new **through** box under the row takes initial points, such as `(0,1)` or `[(0,1),(2,-3)]`. The first time a row becomes an ODE, the box starts at `(0,1)`. Each point gets a dot and a solution curve in the row's colour and line style.
- You can drag the dots. A point written as plain numbers is moved by rewriting the box. A point made of sliders, such as `(a,b)`, moves those sliders like any other draggable point.
- Solutions use adaptive Dormand-Prince 5(4), accurate to about a tenth of a pixel. Each one is followed both ways until it leaves the view, becomes undefined, or turns vertical (the circles of `y'=-x/y` stop at the x-axis). Each seed is integrated on its own thread.
- Undefined names in the slope or the points get **add slider** buttons. Bad points underline the box in orange without hiding the field. In 3D the row says slope fields are 2D only.
- Seeds are saved in `.gcalc` files and undo history. The help box lists `y'=x-y`.

## #22 · 2026-10-27 · Add units and physical constants
- **Type `$`** to start or end a unit (a MathQuill text block): `5$m/s$ · 3$h$` shows `= 54000 m`.
- **Convert** by ending the row with `$in km$` (or `to km`): `= 54 km`.
- Units combine with spaces, `*` and `/`: `m/s^2`, `kg m^2/s^2`, `J/(mol K)`. SI prefixes work on SI units (km, µs, MeV, kWh).
- **Units carry through variables and functions**: `v = 5$m/s$`, `t = 2$min$`, `vt` shows `600 m`. `f(t) = 9.8$m/s^2$·t`, `f(2$s$)` shows `19.6 m/s`.
- **Mismatches are row errors**: `2$m$ + 3$s$` gives "Can't add m and s". Converting to the wrong kind of unit and passing units to `sin` are errors too.
- **Constants** are written the same way: `$c$`, `$G$`, `$g0$`, `$planck$`, `$hbar$`, `$e$` (charge), `$kB$`, `$NA$`, `$R$`, `$me$`, `$mp$`, `$mn$`, `$eps0$`, `$mu0$`, `$sigma$`, `$phi$`. π, τ, e and ∞ stay as they are in Desmos.

## #21 · 2026-10-27 · Export graphs to Desmos
- **☰ → Export to Desmos…** opens a box with the graph as `Calc.setState({...})`, a Copy button, and which site to open (desmos.com/calculator, or desmos.com/3d for a 3D graph). Paste it into that page's browser console (F12) and the graph loads.
- `files::to_desmos` is the inverse of the existing import: expressions with colour, hidden, line style/width/opacity, point style/size, fill opacity, sliders (bounds, step, loop mode, speed), parametric domains, notes, tables and the ticker. The 2D viewport comes across, and in…
- Settings that are already Desmos's defaults are left out, and a curve never gets `lines: false` (which would hide it in Desmos).
- **App-only features are skipped with a warning** shown in the box: a row setting `to_desmos` doesn't know (e.g. a future slope-field or matrix row kind) is dropped, a row with no latex is left out, and `\operatorname{...}` names Desmos may not know are kept with a warning.
- `graphcalc --export-desmos FILE` prints the same state from the command line; warnings go to stderr.

## #20 · 2026-10-27 · 3D: shaded solids, Desmos 3D import, 3D speed suite
- An inequality (`x^2+y^2+z^2<25`, `z<\sin x`) or a chain (`-1\le z<1`) in a 3D graph is a see-through solid. The boundary surface comes from marching tetrahedra, and marching-squares caps on the box walls close it off with clean edges.
- Translucent meshes draw in their own pass after the opaque surfaces and lines, without writing depth, so what's behind them shows through.
- `desmos.com/3d/…` links are fetched like calculator links.
- A state with `graph.threeDMode` (or a viewport with a z range) opens in 3D with Desmos's box range. The camera angle isn't carried over yet, because I haven't seen a real Desmos 3D state to confirm the rotation field.
- `graphcalc --bench-suite-3d` times five graphs in `bench/3d/` (surface, gyroid, torus, solids, curves and points) on open, slider, turn and zoom.
- `bench/desmos-3d-bench.js` times open and slider in Desmos 3D. A test keeps it in sync with the suite.

## #19 · 2026-10-27 · 3D: implicit, spherical and u,v surfaces
- Any 3D equation that isn't `z = f(x, y)` is drawn where both sides are equal (`x^2+y^2+z^2=25`, `y=x^2` as a wall). It's meshed by marching tetrahedra on a 72³ grid with gradient normals, in parallel.
- Cylindrical and spherical coordinates follow Desmos 3D: r and θ are measured around the z axis, ρ is the distance from the origin, and φ is the angle from +z. In 2D, ρ and φ stay ordinary names.
- A 3D point that reads u and v, such as `(cos 2πu, sin 2πu, v)`, is a parametric surface over 0 ≤ u, v ≤ 1. A row that defines u or v fixes it.
- A bare expression in z, and inequalities, give clear errors for now. Shading comes in slice 4.
- The compiler gains a z argument (`Arg::Z`, `eval3`).

## #18 · 2026-10-27 · Draw points and curves in 3D graphs
- **3D points.** `(a, b, c)` parses as a 3D point. It works in lists, variables (`p = (1, -2, a)`), `p.z`, adding and subtracting points, and scaling by numbers.
- **3D curves.** A point that reads `t`, such as `(cos t, sin t, t)`, is a curve with the usual editable t domain.
- **Flat rows in 3D.** In a 3D graph, flat points and flat parametric curves sit on the z = 0 plane.
- **3D rows in 2D.** A flat graph says "Points with three coordinates need a 3D graph" instead of drawing them.
- **Drawing.**
- **Lighting.** Surfaces are now lit mostly from the camera, so the outside of a bowl is no longer dark.

## #17 · 2026-10-27 · Add 3D graphs: the box, z = f(x, y) surfaces and a 2D/3D switch
- **One mode per graph.** Ezra chose this to match Desmos. A **2D / 3D** switch sits at the top of the expression list. Switching keeps the rows and reads them again for the new mode. The mode and the box's view are saved in `.gcalc` files and in the autosave, and switching counts…
- **Surfaces.** In 3D, `z = f(x, y)` (either way round) and bare expressions in x and y become surfaces. r and θ are measured around the z axis, so `z = r` is a cone. A list gives one surface per element. In 3D, `z` is a graph variable rather than a definable name.
- **Not drawn in 3D yet.** Other relations, points and curves get a "can't draw this yet" warning instead of being drawn. Values and sliders still work.
- **Drawing.**
- **Camera.**
- `graphcalc --render-png out.png 900x700 --3d 'z=x^2-y^2'` renders a 3D graph offscreen.

## #16 · 2026-10-27 · Notes in the expression list
- Add a note with + then **note**, Ctrl+Alt+O, or by typing `"` in an empty expression, as in Desmos.
- Enter starts a new expression below and Shift+Enter breaks the line. Up and Down leave the note from its first and last lines, and Backspace in an empty note deletes it.
- Notes are sent to the engine as empty rows, so they draw nothing. They save and load with the graph, take part in undo, and come across from Desmos's `text` items when importing.
- The shortcut list and README mention them.

## #15 · 2026-10-27 · Phase 4d: faster sliders on shaded regions and long lists
- **Implicit and shading sliders (123 and 148 ms a frame on Iris Xe):** every number in a relation was written into its WGSL, so each slider value compiled a new pipeline. Numbers now go to the shader in a uniform array (up to 256), and only the code picks the pipeline. A test…
- **Points slider (40 ms):** `(n/500 cos(an), ...)` over 5000 values of `n` built one symbolic item per element. Arithmetic on lists of 64 or more numbers now runs through the compiled sum program element by element. Whole-list functions (`total`, `max`...), indexing and complex…
- Long list values were formatted in full before all but the first few were dropped. Now only the shown elements are formatted.
- The suite also prints its times less an unchanged frame, which is what `bench/desmos-bench.js` takes off every Desmos time, so the two tables line up.

## #14 · 2026-10-26 · Phase 4c: benchmark suite vs Desmos, faster curve drawing
- Phase 4 speed work: a benchmark suite to compare against Desmos, and faster curve drawing. Stacked on #13.
- Seven graphs in `bench/` (curves, sums, implicit, shading, points, parametric, polar), each with a slider `a`.
- `graphcalc --bench-suite [FRAMES]` times opening, playing the slider, panning and zooming. `GRAPHCALC_SUITE=curves,points` runs a subset.
- `bench/desmos-bench.js` (generated by `graphcalc --desmos-script`) times the same graphs in Desmos from the Chrome console. A test keeps it in sync with the suite.

## #13 · 2026-10-26 · Phase 4b: integral bound fix, list filters, compiled sums
- MathQuill keeps an integral's bounds in a subscript and superscript, and `+ - = < >` stepped out of them (MathQuill's own rule, plus the subscript break-out added for `t_rack=`). Inside `\int`'s bounds those characters are now written into the bound. Plain subscripts still break…

## #12 · 2026-10-26 · Phase 4a: regressions, keypad, shortcuts, Desmos paste, help
- First slice of Phase 4. Stacked on #11 (base `phase-3g`), so merge #11 first.
- `y_1 \sim m x_1 + b` (type `~`) fits every name not defined elsewhere, with Levenberg-Marquardt and a Gauss-Newton polish.
- The row shows the parameters and R² rounded to 10 significant figures. The fitted names can be used in other rows, and the residuals are stored as `e_1`, `e_2`, ...
- The fitted curve is drawn when the model reads one list, which is swapped for x.
- Any model works, for example `y_1 \sim a e^{k x_1}`. Golden test `regressions` covers linear, exponential and noisy fits.

## #11 · 2026-10-26 · Finish Phase 3: undo/redo, slider play modes, trace any curve
- **Undo and redo:** Ctrl+Z undoes; Ctrl+Y or Ctrl+Shift+Z redoes. The toolbar arrows are now enabled.
- **Slider play modes:** while a slider plays, it shows − / speed / + and a loop button.
- **Trace any curve:** parametric, polar and implicit curves can be pressed and traced.
- **Points of interest:** parametric and implicit curves show their axis crossings and where they meet y = f(x) curves. Selecting the explicit curve shows the same intersections from its side.

## #10 · 2026-10-26 · Phase 3f: complex numbers, polygons, actions, ticker, Desmos import
- **Complex numbers, always on:** `i`, arithmetic and powers (`e^w` handled directly), plus `real`, `imag`, `conj`, `arg`, `abs`, `exp`, `sqrt`, `total` and `mean`.
- **List tools:** `polygon(...)`, `join`, `sort(L, keys)`, `unique`, `distance` and `midpoint`, and comprehensions written `body for n = L`.
- **Polygons:** filled by nonzero winding, with an outline. The style menu has a new **Fill** slider (default 40%).
- **Actions:** `a \to b` (type `->`), named actions like `l = a \to 1`, and combined ones like `l_1, l_2`.
- **Desmos import:** Ctrl+O opens a `Calc.getState()` JSON/TXT file.
- **Panel:** long values (lists) show their start and are cut off on the right.

## #9 · 2026-10-26 · Phase 3e: save and open
- **Graph menu (☰, top left):** New graph, Open…, Save and Save as…. The shortcuts are Ctrl+O, Ctrl+S and Ctrl+Shift+S, and they work whether the panel or the graph has focus.
- **`.gcalc` files:** JSON holding the panel's rows and the view. Rows include styles, slider ranges, domains and tables, but not their ids. The view is stored as a centre and a width, so a graph opens showing the same paper in a window of any size.
- **Autosave:** the session is saved to `%APPDATA%\graphcalc\autosave.json` one second after each change and on close. The next launch restores it, unsaved changes included.
- The panel now sends its first rows before `ready`, so a graph loaded at startup replaces the default rows cleanly.

## #8 · 2026-10-26 · Phase 3d: points of interest, trace and draggable points
- **Points of interest:** when a row is selected, its curves show grey dots at zeros, the y-intercept, maxima, minima, and intersections with the other curves. Hovering a dot or clicking it shows a label such as `(1.571, 1)`, rounded to the current zoom the way Desmos rounds it.
- **Trace:** press on a curve and drag to trace it with a labelled point that snaps to points of interest. Pressing a curve also selects its row in the panel, and clicking empty paper deselects it.
- **Draggable points:** a point written as `(a, b)` or `P = (a, 3)`, whose coordinates are slider variables, can be dragged on the graph. Dragging moves the sliders, rounded to about a pixel and snapped to the slider's step if it has one. The mouse pointer changes over anything…
- The mouse logic lives in a platform-independent `interact.rs`, so it is unit tested on Linux. `gui.rs` only forwards events.
- `--render-png` gains `--select=N` and `--hover=X,Y`, and the CI render now shows labelled points of interest.

## #7 · 2026-10-26 · Phase 3c: tables
- **Tables:** the **+** button now opens Desmos's menu with *expression* and *table*. A new table starts with headers `x_n`, `y_n`, using the next free n.
- **Editing:** Enter moves down, the arrow keys move between cells, and there is always a blank row at the bottom. Moving right from the last column adds a new one, and Backspace in an empty header removes an empty column.
- **Style:** every column has its own color circle. Click it to hide the column, or hold it to open the style menu.
- **Points and Lines toggles:** the style menu has new *Points* and *Lines* toggles that join the points in order. Point-list expressions get them too.

## #6 · 2026-10-26 · Phase 3b: derivatives, sums, products and integrals
- **Derivatives:** `d/dx sin(x^2)`, `f'(x)`, `f''(x)`. Differentiation is symbolic, with a numeric fallback for builtins like factorial.
- **Sums and products:** type `sum` or `prod` as in Desmos (`n=` is filled in). Expanded symbolically, up to 10,000 terms.
- **Integrals:** type `int`, as in Desmos. They are compiled to sub-programs and evaluated with adaptive Gauss–Kronrod 7/15. This covers infinite bounds, nested integrals, curves like `y=∫_0^x sin(t²)dt`, and `d/dx` of an integral (Leibniz rule).
- **Speed:** expensive curves such as integral curves are now sampled in parallel strips and stitched back together. On 4 cores, `y=∫_0^x sin(t²)dt` went from 38 ms to 15 ms per frame. Ordinary curves are unchanged.

## #5 · 2026-10-26 · Phase 3a: points, lists, parametric and polar curves, piecewise
- **Points:** `(1, 2)`, `p = (1, 2)` (drawn, like in Desmos), `p.x`, `p.y`, `2p`, `(1,2)+(3,4)`, and lists of points. Point rows get Desmos's point styles (filled, open, cross) and a point size in the style menu.
- **Parametric:** `(cos t, sin t)`, with an editable `0 ≤ t ≤ 1` domain under the row, as in Desmos. Defining `t` as a slider turns the same row back into a point.
- **Polar:** `r = θ`, `r = 2 sin(3θ)`, domain `0 ≤ θ ≤ 12π` by default. `r` and `θ` also work in relations: `r < 2`, `r < 2 + sin(5θ)` shades a flower.
- **Lists:** `[1, 2, 3]`, `[1...10]`, `[1, 3, ..., 11]`, `L[2]`, `L[[1, 3]]`, `[n^2 for n = [1...5]]`, `total`, `mean`, `median`, `min`, `max`, `length` and `L.length`. Arithmetic broadcasts element by element, and `y = [1, 2, 3]x` draws three curves.
- **Piecewise:** `{x < 0: -x, x}`, restrictions `y = x^2 {x > 0}` and `y = x {0 < x < 2}`, which also work on inequalities, and chains such as `-1 < y < x`.

## #4 · 2026-10-26 · Phase 2: implicit equations and inequalities
- `x^2 + y^2 = 25`, `x^2 - y^2 = 4`, `(x^2+y^2)^2 = x^2-y^2`, `\sin(xy) = \cos(x)` — any equation in x and y.
- `y > x^2`, `x^2 + y^2 \le a^2`, `\sin(x) < \cos(y)` — shaded at Desmos's 0.4 opacity, with the boundary drawn on top.
- Colour, thickness, opacity and hiding work on these rows like any other, and so do sliders they depend on.

## #3 · 2026-10-26 · Phase 1: graph what you type, with sliders, styles and axis numbers
- **Expression engine (`crates/graph-expr`)**: a LaTeX parser that follows Desmos's rules (implicit multiplication, `\sin^2`, `\sin^{-1}`, `\log_b`, nth roots, `|x|`, `!`). It resolves variables and functions across rows in any order and compiles curves to a small stack program.…
- **Graphing**: `y=f(x)`, `x=g(y)`, bare expressions in x, and `f(x)=…` rows are drawn in the row's color, line style, thickness and opacity.
- **Panel**: warning triangle with Desmos-style wording on hover
- **Axis numbers** drawn the way Desmos draws them, with a white halo. Glyphs come from Arial in the Windows fonts folder via a fontdue atlas.
- **Faster curves**: Douglas–Peucker simplification and bevel joins cut curve vertices about 35×. Step functions such as `floor` no longer get vertical risers.

## #1 · 2026-10-26 · Phase 0 spike: MathQuill panel beside a native wgpu graph
- **Left:** a Desmos-style expression list using MathQuill, set up the way Desmos configures it (`/` makes a fraction, `^` an exponent, `sqrt` and `pi` convert automatically, numbers after a letter become subscripts, Enter adds a row, arrow keys move between rows).
- **Right:** a wgpu graph (DirectX 12 on Windows, software fallback if there's no GPU) showing y = sin(x) on a Desmos-style grid, with drag-to-pan and scroll-to-zoom around the cursor.
- **Between them:** every edit is sent to Rust over IPC. Rust sends the graphics card name and frame times back to the panel footer. Graphing what you type is Phase 1.
