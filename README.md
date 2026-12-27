# Personal Desmos Calculator

A native Windows and Mac graphing calculator that looks and types like Desmos, but does
its math and drawing with the machine's own CPU and GPU instead of a browser.
Private, personal-use project. The full plan lives in the
[plan doc](https://claude.ai/artifact/DZCzUyaNRYjCzz5fdBDS7n).

**Status: Phases 1 to 4 merged; 3D graphing under way.** The window opens with a Desmos-style expression
list on the left (the same MathQuill editor Desmos uses) and a GPU-drawn graph
on the right. What you type is graphed as you type it:

- Curves `y = f(x)`, `x = g(y)`, and bare expressions in x such as `x^2`.
- Implicit equations such as `x^2 + y^2 = 25` or `sin(xy) = cos(x)`, however
  densely they fold.
- Inequalities such as `y > x^2` or `x^2 - y^2 < 4`, with Desmos's shading on
  the side that satisfies them, and chains such as `-1 < y < x`.
- Points `(1, 2)`, point variables `p = (1, 2)` with `p.x` and `p.y`, and
  lists of points.
- Parametric curves `(cos t, sin t)` and polar curves `r = 2 sin(3θ)`, with an
  editable domain under the row (Desmos's defaults are 0 ≤ t ≤ 1 and
  0 ≤ θ ≤ 12π). `r` and `θ` also work inside relations, as in `r < 2`.
- Lists: `[1, 2, 3]`, ranges `[1...10]` and `[1, 3, ..., 11]`, indexing
  `L[2]`, filters `L[L > 0]`, comprehensions `[n^2 for n = [1...5]]`, and `total`, `mean`,
  `length`, `min`, `max` and friends. A list in a curve draws one curve per
  element, as `y = [1, 2, 3]x` does in Desmos.
- Differential equations `y' = f(x, y)` (or `dy/dx = f(x, y)`): a slope
  field over the view, and a solution curve through each point in the
  **through** box under the row, such as `(0, 1)` or `[(0, 1), (2, -3)]`.
  Drag a point on the graph to move its solution; points written with
  sliders, such as `(a, b)`, move those sliders. Solutions are integrated
  with adaptive Runge-Kutta (Dormand-Prince) to a tenth of a pixel.
  Higher orders work up to 6, such as `y'' = -0.3y' - y` or
  `\frac{d^3y}{dx^3} = -y`, with a box for each of y'(x₀) to y⁽ⁿ⁻¹⁾(x₀)
  (a number, or a list with one per point). Equations not solved for the
  highest derivative, such as `(y')^2 + y^2 = 1` or `x y' + y = 0`, are
  solved for it numerically, drawing every branch. Systems
  `x' = f, y' = g` (or `(x', y') = (f, g)`, or with `dx/dt`) in x, y and t
  draw a direction field and the trajectory through each point from t = 0.
- Phase space: the **horizontal** and **vertical** menus under a
  differential equation pick what each axis shows, from the independent
  variable, y and its derivatives up to y⁽ⁿ⁻¹⁾ (or a system's t, x and y).
  The pendulum `θ'' = -\frac{g}{L} \sin θ` (a Greek letter and its
  derivatives in t work as y does in x) with θ across and θ' up draws its
  phase portrait: closed swings, the separatrix and runaway spins, with
  arrows wherever the two axes fix the whole state (an autonomous
  second-order equation, or a system without t). The **through** points
  are then (θ, θ') pairs, and a box under the row holds each starting value
  the axes leave off. Changing the axes keeps where each solution starts.
- Vector fields: a point that reads x and y, such as `(y, -x)`, or a
  named field `F(x, y) = (P, Q)`, draws arrows over the plane and a flow
  line through each **through** point (drag them). Hold the colour circle
  for arrows, flow lines or both, density, equal or true length, colour by
  size (blue weak, red strong), streamlines spread evenly over the view,
  and particles that drift along the lines. `div(F)` and `curl(F)` (or of
  a point written in place) colour the plane: red above 0, blue below. In
  a 3D graph `F(x, y, z) = (P, Q, R)` draws arrows through the box (flow
  lines with Streamlines on), `curl(F)` is a field of its own, and
  `div(F)` shows on a slice plane moved by the row's **slice** control.
- Calculus tools, each a row of its own (or **+ → calculus tool**, which
  adds one wired to sliders): `taylor(f, a, n)` draws the Taylor
  polynomial, shown exactly, with the error shaded; `riemann(f, a, b, n)`
  draws the strips (hold the colour circle for left, right, mid,
  trapezoid, Simpson, upper or lower) and shows the sum, the integral and
  the error; `secant(f, a, h)`; `newton(f, x_0, n)`; `epsilondelta(f, a,
  ε)` (typed as ε δ) draws the ε band and the widest δ band. In 3D,
  `revolve(f, a, b)` or `revolve(f, g, a, b)` turns the region about an
  axis y = k or x = k (row menu: axis, angle, disc/washer or shell slices)
  and shows the exact volume, and `riemann(f, a, b, c, d, n)` stacks boxes
  under z = f(x, y). f is a function defined on its own row or an
  expression in x.
- Geometry, as desmos.com/geometry: the **Geo** switch beside 2D and 3D
  turns a graph into a geometry graph (plain paper, angles in degrees, point
  names shown) with a toolbar: Select, Point (glider on an object),
  Midpoint, Intersection, Segment, Line, Ray, Vector, Parallel,
  Perpendicular, Angle bisector, Circle, Compass, Arc, Angle, Directed
  angle, Polygon, Translate, Reflect, Rotate and Dilate. Each tool takes
  clicks on the graph and writes rows such as `A = (1, 2)` and
  `s_1 = segment(A, B)`; points and gliders drag. The functions work in any
  graph: `segment line ray vector circle arc angle directedangle parallel
  perpendicular anglebisector intersection glider area perimeter vertices
  segments angles directedangles radius center reflect rotate translate
  dilate coterminal supplement`, plus `length(s)` and `midpoint(s)`. Angles
  act as numbers (2θ, sin θ).
- Python scripts: **+ → python script** adds a row of Python 3.12 with
  numpy and scipy. Ctrl+Enter (or Run) runs it. Sliders, lists, points and
  function rows are Python names (`a`, `L`, `P`, `f(xs)`), and `calc` reads
  and writes the graph: `calc.eval`, `calc.solve` (Solve with its steps),
  `calc.row`, `calc.define`, `calc.point(s)`, `calc.curve`, `calc.polygon`
  and `calc.set` (moves a slider). Rows a script writes appear under it,
  marked, and the next run replaces them. **Auto** re-runs when the graph
  changes; **Ticker** runs on each tick of a ticker (`calc.tick`). Each `time.sleep` (or `calc.update()`) shows the script so far, so a loop can animate. The
  reference panel's *Python scripts* section (the **?** on a script row)
  is the guide, with five examples that add themselves to the graph.
  Python is inside the exe and unpacks (about 300 MB) the first time a
  script runs. On a Mac it comes with Apple-chip builds only.
- Piecewise definitions `{x < 0: -x, x}` and restrictions `y = x^2 {x > 0}`.
- Recursive functions, as in Desmos: `f(n) = {n = 0: 1, n f(n-1)}` or
  Fibonacci `F(n) = {n ≤ 1: n, F(n-1) + F(n-2)}`, and functions that call
  each other. A piecewise takes only the branch its condition picks, so a
  base case stops the calls; results are remembered, so `F(80)` is
  instant. Calls may go 10,000 deep; a function with no base case says so.
  `y = F(x)` graphs too, worked out on the CPU.
- Calculus: `d/dx sin(x^2)`, `f'(x)` and `f''(x)`, sums and products
  (type `sum` or `prod`, as in Desmos), and integrals such as
  `∫ from 0 to x of sin(t^2) dt`, including infinite bounds. Type `infinity`
  or `infty` for ∞ (or use ∞ under **functions** on the keypad), as in
  `∫ from 0 to ∞ of e^-x dx` or a restriction `{x < ∞}`. Derivatives are
  exact (symbolic); integrals use adaptive Gauss-Kronrod quadrature.
  An integral without bounds, such as `y = ∫ x e^x dx` or
  `f(x) = ∫ sec^3 x dx`, graphs its antiderivative (with the constant
  taken as 0), found exactly the same way the Solve button finds it.
- Partial derivatives: type `partial` for ∂, as in `∂/∂y x^2y^3` (other
  letters are held constant), `∂²/∂x∂y` for mixed partials and `d²/dx²`
  for higher derivatives. `nabla` gives ∇, so `∇(x^2+y^2)` is the
  gradient, a point. They graph and evaluate like `d/dx`.
- Infinite sums and products: `Σ from n=1 to ∞ of 1/n^2`, `∏ from n=2
  to ∞`, and bounds from -∞. Up to a million terms are added (compiled,
  so it takes moments) and the rest estimated from how the partial sums
  settle; a series whose terms don't shrink, or whose partial sums keep
  growing (1/n), is ∞ or undefined rather than a wrong number.
  `y = Σ from n=0 to ∞ of x^n/n!` graphs too. Limits at ∞ that keep
  oscillating, such as `sin x`, are undefined.
- 3D graphs: the **2D / 3D** switch at the top of the list turns the graph
  into Desmos 3D's box. `z = f(x, y)` (or a bare expression in x and y) is
  drawn as a lit surface, trimmed to the box, with r and θ measured around
  the z axis. Drag to turn the box, Shift+drag to slide it, and scroll to
  zoom. Each graph is either 2D or 3D, as in Desmos, and its file remembers
  which. Points `(1, 2, 3)` (and lists of them, with `p.z`) are drawn as
  dots and `(cos t, sin t, t)` as a curve; flat points and parametric
  curves sit on the z = 0 plane. Any other equation, such as
  `x^2 + y^2 + z^2 = 25` or `y = x^2`, is drawn where both sides are
  equal, with ρ (distance from the origin) and φ (angle from +z) as in
  Desmos 3D, so `ρ = 5` is a sphere and `r = 3` a cylinder. A point that
  reads u and v, such as `(cos 2πu, sin 2πu, v)`, is a surface over
  0 ≤ u, v ≤ 1. An inequality such as `x^2 + y^2 + z^2 < 25` or
  `-1 < z < 1` is a see-through solid, closed off by the box's walls where
  it meets them; restrictions such as `\{0 ≤ x ≤ 1\}` cut it, and bounds
  that are numbers on x, y and z make exact boxes (one per list element, as
  in a 3D Riemann sum). `f(x, y) = …` is drawn as a surface, and `polygon`
  takes 3D points.
- Notes (+ then **note**, Ctrl+Alt+O, or typing `"` in an empty row): a row
  of plain text between expressions. Shift+Enter breaks the line; Enter
  starts a new expression below.
- Tables (+ then **table**): each column after the first is plotted against
  it, a column named `y_1` defines that list for other rows, and a column
  headed by a formula such as `x_1^2` fills itself in. Enter moves down,
  arrow keys move between cells, and moving right from the last column adds
  one. Each column has its own color circle and style, including **Points**
  and **Lines** toggles (point lists in expressions get them too).
- Matrices (+ then **matrix**, or type `matrix` in an empty row): a name
  and a grid of entries, which can use sliders. Enter moves to the next
  row of the grid, and the buttons under it add or remove rows and columns.
  Other rows use a matrix by name: `\det(A)`, `A^{-1}` (or `inv(A)`),
  `A^T`, `AB`, `2A`, `A^3`, `rref(A)`, `rank`, `trace`, `A[2, 1]`,
  `identity(3)`, and `[[1, 2], [3, 4]]` written out. Typing `matrix`
  anywhere else in an expression puts a grid there, such as
  `B = 2[grid] + A`: Enter goes to its next row (and out from the last),
  Shift+Enter adds a row, Shift+Space a column, and Backspace in an empty
  row or column takes it away. Matrix results show
  under the row, with simple fractions as fractions. `eigenvalues(A)` lists
  them (complex ones too) and `eigenvectors(A)` gives them as columns and
  draws each as an arrow on its dashed line. `A(1, 2)` moves a point and
  `A(\cos t, \sin t)` a curve. A 2×2 matrix has **Show transformation**:
  the grid, the unit square and the arrows for (1, 0) and (0, 1) move from
  where they are to where the matrix sends them, with a play button and a
  t slider, and the eigenvector lines dashed.
- Points of interest: select a row and its curve shows grey dots where it
  crosses the axes, turns, and meets other curves; hover or click one for
  its coordinates. Press and drag on any curve (explicit, parametric, polar
  or implicit) to trace it, and drag a point such as `(a, b)` to move its
  sliders.
- Solve with working (the **Solve** button at a row's top right, or
  Ctrl+Alt+S): exact algebra that runs only when asked, never while you
  type. An equation or inequality is solved for x (or any other letter),
  with each step written out: undoing operations, clearing fractions,
  factoring, the quadratic formula, rational roots, general solutions of
  trig equations with k, sign charts for inequalities, and a check that
  drops answers squaring added. An expression can be simplified (exact
  fractions and roots such as 5√2), expanded, factored, differentiated
  (each rule shown) or integrated (substitution, partial fractions, by
  parts, trig identities and reduction formulas for powers of sin, cos,
  tan and sec, trigonometric substitution for √(a² - x²), √(x² + a²) and
  √(x² - a²), completing the square, the t = tan(x/2) substitution,
  definite integrals and improper ones); `y = …` and `f(x) = …` rows also
  offer their roots. Every antiderivative is checked by differentiating
  it before it is shown. **Add to graph** puts the answer in a new row,
  and functions from other rows can be used.
- **Curve analysis** (the Solve panel's **Curve analysis** chip, or
  Ctrl+Alt+A on a row or document line): everything about a function's
  graph at once, listed one finding per line with the working below in
  sections that open when clicked. Domain (from the function as typed,
  so (x² − 4)/(x − 2) keeps its hole) and range, symmetry and period,
  intercepts, where it increases and decreases from a sign chart of f′,
  local and absolute extrema (corners and cusps included), concavity and
  inflection points from f″, vertical, horizontal and slant asymptotes
  with their limits, and holes and jumps. Periodic functions are worked
  over one period and written with k (sin x: zeros at x = kπ). Letters
  with sliders take their slider values. An implicit curve such as
  x³ + y³ = 6xy gets its symmetry, intercepts, dy/dx, horizontal and
  vertical tangents, local tops and bottoms and singular points; with
  |…| and symmetry it works in the first quadrant and reflects, and a
  letter without a value stays in the answers (|xyⁿ| = x² + |y| has
  horizontal tangents at (±4^{n/(2n−1)}/2, ±4^{1/(2n−1)})). A **+** beside
  a line adds its points or asymptotes to the graph.
- Solve also solves differential equations exactly, with steps:
  first order by direct integration, integrating factors, separating the
  variables, Bernoulli, exact (with an integrating factor if needed) and
  homogeneous substitutions; higher order by repeated integration,
  characteristic equations (real, repeated and complex roots, letters
  such as ω allowed) with undetermined coefficients or variation of
  parameters, Cauchy–Euler equations and reduction of order; and linear
  systems `x' = ax + by, y' = cx + dy` by eigenvalues. With the row's
  initial point (and initial derivatives) it finds the constants, so
  **Add to graph** draws the exact solution over the numerical one; the
  **General solution** chip keeps C, C₁, C₂, which become sliders. Each
  solution is checked in the equation before it is shown.
  Conditions can also be typed as rows (or live document lines) of their
  own: `y(0)=1` and `y'(0)=2`, or `y(0)=1, y'(0)=2` on one line; values
  at two points, `y(0)=0` and `y(π/2)=2`, are boundary conditions; a
  system takes `x(0)=1` and `y(0)=0`.
- **Transforms.** Solve offers the Fourier transform, its inverse and the
  cosine and sine transforms (worked by rules, each step naming its rule:
  the table, linearity, shifts, modulation, duality, partial fractions in
  iω, and integration over pieces, so steps `{x≥0: e^{-x}, 0}`, boxes,
  `u(x)` and `δ(x−a)` work), the Hilbert and Mellin transforms, and the
  Laplace (from any variable, and from `f(t) = …` rows) and Z-transforms.
  Typing `;ft`, `;ift`, `;fct`, `;fst`, `;lt`, `;ilt`, `;zt`, `;izt`,
  `;mt`, `;hil` or `;hank` gives 𝓕{ }, 𝓛{ }, 𝒵{ }, ℳ{ }, ℋ{ } and the rest,
  and Solve works out the inside. The reference panel has Fourier and
  Other transforms sections.
- When Solve's own algebra can't do a row, it hands the row to **Giac**, a
  computer algebra system built into the exe: limits (`\lim_{x\to0^+}`),
  infinite sums, series, Laplace and Z-transforms and their inverses, harder
  integrals and ODEs, and answers in terms of special functions such as
  erf, Γ, Si or Bessel functions. Giac's choices (factor, partial
  fractions, series, Laplace and so on) appear after Solve's own. Every
  Giac answer is checked numerically at several points before it is
  shown, and the last step says whether it passed. Giac runs in its own
  process: Esc stops it, and it gives up after 30 seconds.
- More problems Solve takes to Giac, each checked numerically too:
  - Systems: `x+y=3, x-y=1` in one row, or **Solve with the other
    equations** on a row like `x^2+y^2=25` with `y=x+1` elsewhere. In x
    and y, **Add to graph** marks the solutions as points where the graphs
    cross.
  - Inequalities, including chains (`-1<2x+1<5`) and ones Solve's own
    algebra can't do, with the answer also in interval notation, such as
    `x ∈ (-∞, -2) ∪ [1, ∞)`.
  - Recurrences: a recursive function `f(n) = {n=0: 1, 2f(n-1)+1}` or a
    sequence `a_{n+1} = 3a_n` (with `a_0 = 2` in another row) gets a
    closed form, checked against the recursion itself.
  - Matrices: Solve on a row such as `A` (a matrix row) offers exact
    eigenvalues, eigenvectors (`A = PDP⁻¹`), inverse, determinant, row
    reduction and the characteristic polynomial, also with letters in
    the entries.
  - Fourier transforms `F(ω) = ∫ f(x) e^{-iωx} dx`.
  - Assumptions, written as a Desmos restriction: `\sqrt{x^2} {x > 0}`
    simplifies to x, and `x^2 = 4 {x > 0}` gives only x = 2.
- Exact answers where they exist, decimals marked ≈ where they don't:
  cubics with no rational root get Cardano's formula or, with three real
  roots, the trigonometric form (`x^3-3x+1=0` gives `2cos(2π/9)` and
  friends); when Solve's own answer is only numeric, Giac is asked for an
  exact one (`e^x+x=5` gives `5-W(e^5)`); and integrals with no closed
  form are worked out numerically. **Simplify** also asks Giac for
  several equivalent forms and shows the tidiest one that checks out
  numerically (`1/x+1/(x+1)` becomes `(2x+1)/(x^2+x)`).
- Limits with working: Solve puts the point in where the function is
  continuous, factors and cancels or uses L'Hôpital's rule for 0/0 and
  ∞/∞, divides by the highest power at ∞, and says which way a c/0
  limit runs off. Each answer is checked against the numeric limit;
  limits it can't do with steps (or whose sides disagree) go to Giac.
- Partial derivatives in Solve show the working with ∂ and say what is
  held constant; a row in several variables also offers ∂/∂ for each,
  **Gradient ∇** and **Total differential** (`df = 2xy dx + x^2 dy`).
- Partial differential equations in Solve, typed with ∂ fractions or
  subscripts (`u_t = α u_xx`), linear with constant coefficients:
  first-order ones by characteristics (`u_t + 3u_x = 0` gives
  `F(x - 3t)`), and the heat, wave and Laplace equations by separating
  the variables. Conditions go in their own rows: `u(0,t)=0` and
  `u(L,t)=0` for ends held at a value (or `u_x(0,t)=0` for insulated
  ends), `u(x,0)=f(x)` for the start and `u_t(x,0)=g(x)` for a wave's
  starting speed. With them Solve gives the Fourier series that meets
  them (a steady line first when the ends aren't at 0), its coefficients
  worked out exactly when it can; with only a start, d'Alembert's
  formula for waves and the heat kernel for an infinite rod. **General
  solution** ignores the rows. Every answer is put back into the PDE and
  its conditions before it is shown. Laplace's equation and other PDEs
  with no time derivative show a grey note in the graph instead of an
  error.
- Live PDE simulation: any equation that gives a time derivative of u,
  `u_t = …` or `u_tt = …` (also as ∂ fractions), plays out on the graph
  when you press Play under it, linear or not, including ones Solve can't do:
  heat and waves, damped waves (`u_tt = c^2 u_xx - 0.2u_t`), Burgers
  (`u_t + u u_x = 0.05u_xx`), KdV (`u_t + 6u u_x + u_xxx = 0`), beams
  (`u_tt = -u_xxxx`), reaction–diffusion (`u_t = 0.1∇²u + u - u^3`). The
  right side can read u, u_x to u_xxxx, u_y to u_yyyy, u_xy, ∇²u, x, y,
  t and sliders; moving a slider works the same moment out again under
  the new value. The same condition rows set it up: `u(x,0)=f(x)` is the
  starting shape (from 0 without one), `u_t(x,0)=g(x)` a wave's starting
  speed, `u(a,t)=…` holds an end (it may move with t), `u_x(a,t)=…` sets
  its slope, and `u(-π,t)=u(π,t)` joins the ends in a ring. The ends
  given set the region; an axis without them runs from -10 to 10 with
  free ends. u(x,t) draws as a moving curve; u(x,y,t) (any y, or `∇²`)
  colors the plane blue to red in 2D and is a moving surface in 3D. Under
  the row: Play/pause, ⟲ back to the start, speed 0.05× to 100×, the time
  (with "slowed to keep up" when the grid is too much for real time), and
  a time slider from the start to an end you type (10 by default) that
  goes to any moment; playing stops at the end. Going back starts from
  the nearest saved moment, so it is quick. On
  321 points along a line or 121 × 121 in the plane, with Runge–Kutta
  steps, or Runge–Kutta–Chebyshev ones when diffusion makes the grid stiff;
  big grids use every core. A solution that blows up stops with a message.
- Infinite sums and products in Solve: Giac's exact value when it has one
  (`Σ 1/n! = e`), or the partial sum or product up to N and its limit as
  N → ∞ (`∏ (1 - 1/n^2) = (N+1)/(2N) → 1/2`); a numeric value otherwise.
  Divergent series say so and why (the terms don't approach 0, or the
  partial sums grow without bound). Every answer is checked against the
  numeric value.
- Improper integrals in Solve take the antiderivative's limit at each
  infinite bound or point where the integrand blows up: `∫ 1/x^2` from 1
  to ∞ is 1, `∫ 1/x` from -1 to 1 diverges, and `∫ sin x` from 0 to ∞
  diverges because -cos x keeps oscillating. A limit that oscillates for
  ever, such as `sin x` at ∞, does not exist.
- In degree mode, Solve works with trig in degrees (sin x = 1/2 gives
  x = 30 or 150), through Giac.
- `...` (or `\ldots`, `\cdots`) for repetition outside lists, as on paper.
  The terms before the dots set the pattern and the one after ends it:
  `1+2+...+10` and `x_1x_2...x_3` are written out, and `1+2+...+n` or
  `1^2+2^2+...+n^2` become Σ (`2\cdot4\cdot...\cdot2n` becomes ∏) so they
  follow a slider. An n-fold integral such as
  `\int_1^2\int_2^3...\int_n^{n+1} f(x_1x_2...x_n) dx_1dx_2...dx_n` (or
  `\int_0^1\int_0^1...\int_0^1`) gives no warning, and Solve works it out
  when the integrand depends only on the product of the variables, built
  from powers and its logarithm: it splits the integral into one-variable
  ones and finds the product and sum in closed form (factorials, sums of
  powers, logarithms that telescope). The answer is checked against the
  integral worked out numerically for n = 1, 2, 3.
- Undo and redo: Ctrl+Z, Ctrl+Y (or Ctrl+Shift+Z) and the arrows at the top.
- On-screen keypad: the keyboard button at the bottom left (or Ctrl+Alt+K)
  opens Desmos's keypad, with its 123, ABC and functions panels. Its keys
  type into the field you were last in.
- Desmos's keyboard shortcuts: Ctrl+Alt+X adds an expression, Ctrl+Alt+T
  (or typing `table` in an empty row) a table, Ctrl+Shift+D deletes the
  current row, and Ctrl+Alt+E jumps to the list.
- Help: the **?** button at the top (or Ctrl+/) lists every keyboard
  shortcut and every function, with an example of each.
  A burst of typing or a slider drag undoes as one step.
- Saving and opening: the ☰ menu (or Ctrl+S, Ctrl+Shift+S, Ctrl+O) saves
  graphs as `.gcalc` files with their view, and `graphcalc FILE` opens one.
  The session is autosaved, so the next launch carries on where you left
  off, unsaved changes included; New and Open ask before dropping them.
- Fractals and iteration: `mandelbrot()` draws the Mandelbrot set and
  `julia(-0.8+0.156i)` a Julia set (sliders work: `julia(a+bi)`), in the
  row's colour, on the GPU. They stay sharp zoomed in as far as the view
  goes (about 10¹³ times): the GPU's floats run out of digits much sooner,
  so the app iterates one point exactly and the GPU only each pixel's
  offset from it (perturbation). The iteration count rises with the zoom;
  `mandelbrot(5000)` or `julia(c, 5000)` sets it. With `f(x) = 3.7x(1-x)`
  defined, `cobweb(f, 0.2, 30)` draws the cobweb of 30 steps from 0.2 (add
  `y = f(x)` and `y = x` to see it against the curve); with
  `f(r, x) = rx(1-x)`, `bifurcation(f)` draws where x settles for each r
  along the x axis (`bifurcation(f, x_0)` starts the orbits at x_0).
- Complex numbers, always on: `i`, `e^{iθ}`, `3+2i` arithmetic and powers,
  `real`, `imag`, `conj`, `arg` and `abs`, and `sin`, `cos`, `tan` (and
  their reciprocals), `sinh`, `cosh`, `tanh`, `ln`, `log`, `exp` and `sqrt`,
  in lists too.
- Complex function plots: a row in z, such as `z^2 + 1`, `\sin z` or
  `f(z)` for a function f, colors the plane by its value at z = x + iy
  (domain coloring, drawn by the GPU). The hue is the angle of f(z), red
  where it is a positive real number, and the shade goes dark at zeros and
  light at poles, with faint steps where |f(z)| doubles. Hold the row's
  circle and pick **Grid** to see instead where the view's grid lines go
  under f, with the lines of constant real part brighter than those of
  constant imaginary part. A row that defines z makes it an ordinary
  variable again.
- List tools: `sort(L, keys)`, `join`, `unique`, `distance`, `midpoint`,
  comprehensions written `f(n) for n = L`, and `L[n].x`.
- Polygons: `polygon((0,0), (4,0), (2,3))`, or one per element with `for`,
  filled at 40% (the style menu's **Fill** slider changes it).
- Actions: `a \to a + 1` (type `->`) gets a **Run** button, `l = a \to 1`
  names one, and `l_1, l_2` runs several at once. An action can set a
  matrix too, as in `V \to V + aA`, rewriting its grid with the new
  entries. The + menu's **ticker**
  runs an action over and over, every so many milliseconds.
- Regressions: `y_1 \sim m x_1 + b` (type `~`) fits every name that is not
  defined elsewhere, shows the values and R², draws the fitted curve, and
  stores the residuals as `e_1` (then `e_2`, ...). The fitted names can be
  used in other rows. Any model works, such as `y_1 \sim a e^{k x_1}`.
- Opening a Desmos graph: paste its desmos.com/calculator or desmos.com/3d
  link anywhere in the app (Ctrl+V), or use ☰ then **Import from Desmos**,
  and the app fetches it (a Desmos 3D graph opens as a 3D graph). Pasting the text `JSON.stringify(Calc.getState())` gives in Desmos's
  browser console works too, as does opening it saved as a `.json` or `.txt`
  file with Ctrl+O.
  Expressions, tables, notes, sliders, styles, the ticker and the view come
  across; folders and images are left out. Save writes a new `.gcalc` file.
- Variables (`a = 2`) and functions (`f(x) = x^2`, `g(a, b) = a - b`), defined
  in any order across rows.
- Undefined names offer **add slider** buttons. Slider rows get a slider with
  an editable range and step (click the -10 or 10) and a play button. While
  it plays, − and + change its speed and the loop button cycles through
  back and forth, loop forward, play once and play forever.
- Rows such as `2 + 3` or `b = 2a` show their value; mistakes show a warning
  triangle with Desmos-style wording on hover.
- Click a row's color circle to hide or show its curve; hold it (or
  right-click) for colors, solid, dashed or dotted lines, thickness and opacity.
- Axis numbers in Desmos's style.
- Statistics, as in Desmos: `stdev`, `var`, `mad`, `quantile`, `quartile`,
  `cov`, `corr`, `spearman`, `count`, `tscore`; distributions (`normaldist`,
  `tdist`, `binomialdist`, `poissondist`, `uniformdist`, plus `chisqdist`,
  `fdist`, `expdist`, `geodist`, `gammadist`, `betadist`) with `.pdf`, `.cdf`,
  `.random` and a Find Cumulative Probability box (discrete ones draw bars);
  `random`, `shuffle` and a ⚄ re-randomize button; `histogram`, `dotplot`
  and `boxplot` rows with Desmos's bin, height and offset options; `stats`,
  `ttest`, `ittest`, `ztest`, `proptest`, `chisqtest` and confidence
  intervals with a tail picker; `freq` tables. Tables take pasted cells from
  Excel or Sheets, open `.csv` files (☰ then **Open CSV as table**), offer a
  Σ summary and a regression picker with R².
- The wrench menu's normal distribution helper puts the y axis on the mean
  line, so it lines up with the μ and σ marks.

Not yet: points of interest where two parametric or implicit curves meet
each other (they show where these meet y = f(x) curves and the axes).
Shading is computed by the GPU in single precision, so a
very deep zoom on an implicit curve will eventually look grainy; a
double-precision fallback at that zoom is still to come.

## Math documents

The **Doc** button at the top of the expression list (or Ctrl+Alt+D) switches
the window to a document for typing math, such as homework or working through
a hard integral. **Graph** at the top of the document, or Ctrl+Alt+G, goes back.
The plan for this mode is in the
[document plan](https://claude.ai/artifact/4fZeSHt4D1JboMgPmCWN1A).

- Every line is math, typed exactly as in a Desmos row.
- `"` on an empty line makes a text line. In text, `$` starts math and `$`
  (or →) leaves it. `#` makes a heading (`# ` and `## ` at the start of text
  work too).
- Enter makes a new math line, Shift+Enter breaks a text line, and the arrow
  keys and Backspace move between and remove lines as in the expression list.
- Documents save as you type, as `.gcdoc` files in
  `Documents\Graph Calculator`. The sidebar lists that folder and one level of
  subfolders (one per class, say). Ctrl+N starts a new document, Ctrl+O opens
  one from anywhere and Ctrl+Shift+S saves a copy. Renaming the title renames
  the file.
- The app reopens whichever view and document were open last.
- Steps: Enter after an equation starts the next step, lined up on the `=`
  (or `<`, `≤`, `⇒`, ...) above. Enter on an empty step ends the steps, and
  Shift+Enter starts a line outside them. Ctrl+Enter carries the line down
  as the next step, starting from its `=`.
- Each group of steps that holds an equation gets a number such as (1).
  Typing `@` (in math or text) and a number inserts a reference, which
  follows the equation when lines move. Ctrl+Alt+P adds the next
  "Problem N" heading.
- Typing shortcuts: `;pd` gives ∂□/∂□, `;dd` d□/d□, `;dx` d/dx, `;lim` a
  limit, `vv` a vector arrow, `;cb` a cube root, `;nck` a binomial,
  `;pm` ±, `;oo` ∞, `;tf` ∴, `;=>` ⇒ and `;<=>` ⇔. □ marks a blank: the
  cursor goes to the first one and Tab moves to the next. **Shortcuts** in
  the document bar adds, changes, turns off or resets them (each one can
  also work in the graphing calculator), and right-clicking math makes a
  shortcut from it. They are saved in `%APPDATA%\graphcalc\shortcuts.json`.
- **Export PDF** (or Ctrl+P) saves the document as a PDF through WebView2's
  own printer: Letter or A4, a header with your name, the title and the
  date, page numbers, and optionally a new page for each "Problem" heading.
  Empty lines are left out and the app around the page isn't printed.
- Live math: lines are only typeset until Ctrl+L (or the dot beside a line)
  makes one live. A live line works like a Desmos row and shows its value
  on the right, with units, matrices, lists and complex numbers.
  `a = 3` on a live line defines `a` for the live lines below it, and
  defining it again starts over from there, so each problem can have its
  own `x` and `f`. A step that starts with `=` is worked out from its right
  side. Ctrl+Shift+L makes a whole group of steps live.
- Ctrl+Alt+S solves the line with steps, using the live lines'
  definitions. It runs in the background, so the page keeps working and
  Esc stops waiting; **Insert steps** writes the working below the line as
  steps you can edit.
- Checking steps: F9 (or **Check steps**) checks every group of steps. A
  line that doesn't follow from the one above gets a red wavy underline and
  the reason on the right. Expressions are compared at many values of their
  letters, negative ones included. Antiderivatives only need to agree up to
  a constant, and `+ C` is fine. An equation must keep the solutions of the
  one above, so the reason names one that was lost (dividing by x loses
  x = 0) or gained (squaring both sides). `<` and `≥` chains are checked
  too, and a line that fixes an earlier slip counts as right again.
  Definitions on live lines are used, but the steps themselves don't need to
  be live. Lines the check can't work out, such as `f(x)` with no `f` or a
  line with words, are left unmarked. **Check as I type** rechecks a group
  each time you leave one of its lines. Editing a line clears its mark.
  The reason names the likely mistake when the check can tell: a wrong
  sign, a factor or constant term off, a power off by one (power rule), an
  inequality that should have flipped, or the kind of step that loses or
  adds solutions. Lines that only follow a wrong line are marked in amber
  (the mistake carried forward), and the first wrong line of a group has
  **Show correct step**, which asks Solve for the step it should have been.
  The calculator checks working too: a row that starts with `=`, `<` or
  `>` is a step after the row above it, marked green, red or amber as you
  type.
- Graph blocks: a live line that draws a curve gets a **Graph** button
  (or Ctrl+Shift+G), which puts it in a graph block under the line. More
  lines can go in the same block. The block is drawn by the calculator's
  own engine and follows the lines it came from, along with the live
  definitions above it. Drag to pan, scroll to zoom. **Open in graph
  view** (or Shift+Enter, or a double-click) opens the block in the
  calculator, in place of your graph, which comes back when you press
  **Done**. Changes made there are saved into the document, which keeps
  every block's rows, so the file stands on its own. Blocks print in the
  PDF.

### Complex letters in Solve

z and w are complex numbers in Solve (graphs and documents). The wrench
menu's **Complex letters** field (or the ℂ button in a document) names
other letters, or makes every letter complex; the last choice is what a
new graph or document starts with. `{x∈ℝ}` on a row keeps a letter real
and `w∈ℂ` makes one complex.

- Equations in z: answers as a + bi, then re^{iθ}, with ≈ decimals. Roots
  by De Moivre, quadratics with complex coefficients, e^z, ln z, sin z,
  cos z, tan z and the hyperbolic ones by exponentials, giving the general
  solution in k ∈ ℤ and the principal value. Conjugates, |z|, Re and Im
  are solved by writing z = x + iy.
- A number such as i^i, (1+i)^{10} or Log(1+i): a + bi and polar form,
  with every branch of many-valued powers and logs.
- f(z): **Residues** at each singular point (simple poles, poles of order
  m, essential singularities), **Laurent series** about each one with
  where it holds, **Roots in ℂ** and **Cauchy–Riemann** (u, v, the
  partials, and where f is analytic). `Res_{z=a} f(z)` typed on a row
  works too.
- Contour integrals: type `oint` and put the contour below, `|z−1|=2` or
  the name of a curve `C(t) = … {a ≤ t ≤ b}` on another row (`\int_C`
  for an open path). Closed paths go by the residue theorem; open ones by
  F(end) − F(start) or z = z(t). Every answer is checked numerically.

### Vectors and multivariable calculus in Solve

Type vectors as `(1,2,3)`, `⟨1,2,3⟩` (type `langle`) or `2î+3ĵ−k̂`
(type `ihat`); Solve answers in the same form. Name them on other rows:
`v⃗ = (1,2,3)` (type `vvec`) or `F(x,y,z) = (yz, xz, xy)`.

- `a·b` (type `*`), `a×b` (type `cross`), `|v|`, `proj_b a`, `comp_b a`,
  with the length, unit vector, angle between two vectors and polar,
  cylindrical or spherical coordinates as Solve choices.
- `∇f` (type `nabla`), `∇·F`, `∇×F`, `∇²f`; on a field F, Solve also
  offers the **Jacobian** and **Is it conservative?** (a potential φ). On a
  function of x and y (or x, y, z) it adds the **Laplacian**, the
  **Hessian matrix** and **Critical points** with the second derivative
  test.
- `D_u f(1,2)`: the directional derivative, u made a unit vector first.
- `∂(x,y,z)/∂(ρ,φ,θ)`: the Jacobian of a change of coordinates, from x, y
  and z on other rows or the usual polar, cylindrical and spherical ones.
- `xy, x^2+y^2=1`: Lagrange multipliers, every point where ∇f = λ∇g and
  the largest and smallest values.
- `∫_C F·dr` or `∮_C F·dr` with `C(t) = … {a ≤ t ≤ b}` on another row
  (0 to 2π when no range is given), `∫_C f ds`, and `∬_S F·dS` (type
  `iint`) with `S(u,v) = … {a ≤ u ≤ b}{c ≤ v ≤ d}` (0 to 1 when no range
  is given). Each is worked out directly, then a second way where a
  theorem applies: the fundamental theorem for a conservative field,
  Green's or Stokes' theorem for a closed curve, the divergence theorem
  for a closed surface.

### Special functions

These work in the graphing calculator and in live lines, and graph like any
other function:

| Type | Function |
| --- | --- |
| `Gamma(` | Γ(x), also for complex x; `psi(` gives the digamma ψ(x) and `B(a,b)` the beta function |
| `erf(`, `erfc(`, `erfi(` | error functions |
| `zeta(` | the Riemann zeta function ζ(s), also for complex s |
| `J_n(`, `Y_n(`, `I_n(`, `K_n(` | Bessel functions of any real order n (a number or a variable) |
| `Ai(`, `Bi(` | Airy functions |
| `Si(`, `Ci(`, `Ei(`, `li(` | sine, cosine, exponential and logarithmic integrals |
| `W(` | Lambert W (the principal branch) |
| `Li_s(` | the polylogarithm, such as `Li_2(x)` |
| `K(k)`, `E(k)` | complete elliptic integrals, with modulus k |
| `F(φ,k)`, `E(φ,k)`, `Pi(n,φ,k)`, `Pi(n,k)` | incomplete elliptic integrals of the first, second and third kind, and the complete third kind (type `Pi` for Π) |
| `sn(u,k)`, `cn(u,k)`, `dn(u,k)` | Jacobi elliptic functions |
| `H_n(`, `L_n(` | Struve and modified Struve functions of any real order |
| `delta(` | the Dirac delta δ(x) (and δ'(x)): rows draw each impulse as an arrow as tall as its weight, and integrals pick out its weight, so ∫ f(x)δ(x − a) dx = f(a) |
| `H(`, `u(` | the Heaviside step, ½ at 0 (`u` only while nothing else in the graph uses u); d/dx H(x) is δ(x) |
| `δ_{mn}`, `delta(m,n)` | the Kronecker delta |
| `sinc(`, `rect(`, `tri(` | sin(x)/x, the unit box and the unit triangle |
| `S(`, `C(` | the Fresnel integrals |
| `Gamma(s,x)`, `gamma(s,x)` | the upper and lower incomplete gamma functions |
| `P_n(`, `T_n(`, `U_n(`, `hermite(n,x)`, `laguerre(n,x)` | Legendre, Chebyshev (both kinds), Hermite and Laguerre polynomials of whole degree n |

Solve sifts deltas out of integrals and cuts integrals at each step (with
the working shown), solves linear ODEs pushed by δ(x − a) or switched on by
H(x − a), writes Pₙ, Tₙ, Uₙ, Hermite and Laguerre polynomials and Γ(n, x) out
in full, and passes δ and H to Giac for Laplace transforms.

Solve knows their derivatives, writes ∫ dx/√(a − b sin²x) and ∫ √(a − b sin²x) dx
as F and E, and works integrals from 0 to ∞ of xᵃ(ln x)ʲ times a Bessel or
Struve function, e⁻ˣ, sin x or cos x exactly by the Mellin transform, with
the steps shown.

Typing `hat`, `bar` or `vec` right after a letter puts the accent on it as one
character: `nhat` gives n̂, `xbar` x̄ and `vvec` v⃗ (`thetahat` gives θ̂). Each
is a name of its own; a bar over z or w is the complex conjugate.

A letter such as Γ, W or K is only the special function while the graph
doesn't define that name itself.

## Daily problems

**Daily** (beside Graph and Document at the top of the Document view, or
**☰ → Daily problems** in the calculator) keeps the problems of the day from
[dailyintegral.com](https://dailyintegral.com/): the integral at every level
(Beginner, Easy, Medium, Hard), the derivative and the differential equation
(Easy, Medium, Hard each), ten a day, with the site's two hints for each.

- **Fetch today's problems** loads the site's own pages in a hidden browser
  panel, as a browser would, and saves what they show in `daily.json` beside
  the autosave. The site only shows the current day for free, so fetch each
  day you want kept. Its day changes at midnight Sydney time.
- **Fetch when the app opens** does that in the background at each start.
  It is off until you tick it, so a fresh copy of the app never goes online
  by itself.
- Hints and solutions stay hidden until you press **Reveal**. The site's own
  worked solutions are a paid feature, so **Reveal solution** runs Solve on
  the problem and shows its working (it works on the integral, the value a
  problem asks to find, or the differential equation with its conditions).
- **Open day as a document** makes a new document, *Daily Integrals 11-25*
  (month-day), in a *Daily Integrals* folder of the library, with every
  problem of that day under a *Problem n* heading (the "Submitted by" credit
  shows in the Daily view only).
- **Add to a document…** on a problem, or ticking several and **Add selected
  to a document…**, puts them at the bottom of a document you pick. The open
  document takes them as one step you can undo.

## Trying it on Windows 10 or 11

1. Download `graphcalc.exe` from the newest release on the repository's
   Releases page (each merge to main publishes one, named Build N).
2. Double-click `graphcalc.exe`. Nothing needs installing.

Windows may show "Windows protected your PC" because the file is not signed
and came from a browser. Click **More info**, then **Run anyway**, or
right-click the file, choose **Properties** and tick **Unblock**.

After that, the app updates itself. The circular arrow beside the reference
and help buttons opens the **Updates** menu: this exe's build number, whether
to check for new builds and how often (15 minutes to a day), whether to
install them without asking (it still asks before restarting), **Install the
newest PR build** for a pull request that isn't merged yet, and **Go back to
the previous version**. Before installing it lists what changed. The new exe
replaces the old one in the same folder and the old one is kept as
`graphcalc.old.exe`; builds the app downloads itself open without the
Windows warning.

Things to check:

- Type `y=mx+b`, press **all** under it, then drag and play the sliders.
- Type `x^2+y^2=a^2`, add the slider, and play it: the circle should stay
  smooth and keep up. Then try `y>x^2`, `\sin\left(xy\right)=\cos\left(x\right)`
  and a dashed or dotted implicit curve from the style menu.
- Typing behaves like Desmos (`/` makes a fraction, `^` an exponent, `sqrt` a
  root, Enter a new row) and the results match what Desmos shows.
- Type `(cos t, sin t)`, change its domain to `2π`, and try a point list's
  point styles from the color circle's menu.
- Dragging the graph pans it and the scroll wheel zooms around the cursor.
- The panel's footer names your graphics card and shows the frame time.

If the panel is missing or drawn wrongly, try `graphcalc.exe --opaque-window`
from a command prompt and note whether that looks better.

## Trying it on a Mac

The Mac app runs on Apple Silicon and Intel Macs with macOS 11 (Big Sur) or
later. It has everything the Windows app has (Solve with Giac built in, the
Daily view, documents and PDF export, the Updates menu), with Mac keys: ⌘
wherever Windows uses Ctrl, and ⌥ (Option) for Alt, as in Desmos on a Mac.
So ⌘Z undoes, ⌘⌥K shows the keypad and ⌘⌥D opens a document.

1. Download `graphcalc-macos.zip` from the newest release on the
   repository's Releases page and double-click it to unzip it.
2. Drag **Graphing Calculator** into **Applications**. (It has to live
   there, or in another folder of yours, for the Updates menu to replace it.)
3. Open it once with a right-click (or Control-click) on it and **Open**.

The app isn't signed with a paid Apple developer account, so the first time
macOS says it "can't be checked for malicious software" (or, on macOS 15,
that it was "not opened"). Then open **System Settings → Privacy & Security**,
scroll down to the message about Graphing Calculator, click **Open Anyway**
and confirm with your password or Touch ID. From then on it opens normally.
Until that "downloaded" mark is gone, macOS runs the app from a hidden
temporary copy, where it can't update itself; the app takes the mark off
its own copy when it starts, so from the second start on it runs from
Applications. If macOS ever says the app "is damaged", or updating says it
is running from a temporary copy, run
`xattr -dr com.apple.quarantine "/Applications/Graphing Calculator.app"`
in Terminal and open it again.

The Updates menu works as on Windows, but only ever installs Mac builds
(each release carries `graphcalc.exe` for Windows and `graphcalc-macos.zip`
for the Mac, and each app takes only its own). The old version is kept
beside the new one as `Graphing Calculator.old.app` for **Go back to the
previous version**. Builds the app downloads itself open without the
warning.

## Layout

| Path | What it is |
| --- | --- |
| `crates/graph-expr` | The expression engine: Desmos-rules LaTeX parser, cross-row analysis, compiled curve programs, interval arithmetic and WGSL generation. Golden tests in `tests/golden.rs`. |
| `crates/graph-core` | Viewport, grid, curve sampling, the implicit quadtree tracer, line styles, axis labels and tessellation. Pure Rust, unit tested. |
| `crates/graph-render` | Draws scenes with wgpu (DirectX 12 on Windows), on screen or offscreen, including per-pixel shading of relations. |
| `crates/app` | The `graphcalc` executable: window, input, and the expression panel (WebView2 on Windows, WebKit on a Mac). Platform pieces (dialogs, PDF printing, menus) are in `src/gui/windows.rs` and `src/gui/macos.rs`. |
| `macos/` | The Mac app's `Info.plist` and `package.sh`, which joins the Apple Silicon and Intel builds into one app and zips it. |
| `crates/app/src/docs.rs` | Math document files (`.gcdoc`): checking, naming and listing them. The editor is `crates/app/ui/doc/`. |
| `crates/graph-expr/src/cas.rs` | Writes rows as Giac commands, reads Giac's answers back as LaTeX and checks them numerically. Planning, reading answers, checks and the report are in `cas/`. |
| `crates/graph-expr/src/analyze.rs` | Cross-row analysis: the row types and the `Env` that lowers rows. Its methods are split by topic under `analyze/` (`pipeline.rs` runs the pass; `rows.rs`, `row_kinds.rs`, `values.rs`, `fast.rs`, `lower.rs`, `shapes.rs`, `calls.rs`, `util.rs`, `trace.rs`). |
| `crates/graph-expr/src/symbolic/ode.rs`, `cplx.rs` | The ODE solver and complex Solve; their methods are split by topic under `symbolic/ode/` and `symbolic/cplx/`. |
| `crates/app/src/engine.rs` | Turns analysed rows into things to draw; drawing 2D, 3D and fractals, and the row JSON for the panel, are under `engine/`. |
| `giac/` | The Giac worker (`worker.cc`) and its CMake build. CI builds it from GeoGebra's Giac mirror with MSYS2 (clang64) on Windows and Xcode's clang on a Mac; Giac is GPL-3.0. |
| `crates/app/ui` | Panel HTML, CSS and JS (the expression list script is `ui/app/`, the document script `ui/doc/`: each is one closure cut into numbered parts that `src/ui.rs` joins in order), plus vendored MathQuill 0.10.1 (MPL-2.0) and jQuery 3.7.1 (MIT). Everything is embedded in the exe. |

## Developing

```sh
cargo test --workspace                          # runs everywhere, GPU test skips if no adapter
cargo build --release -p app                    # target/release/graphcalc(.exe)
graphcalc --render-png out.png 1200x800 'y=x^2' # offscreen render of LaTeX rows, no window needed
graphcalc --render-png out.png 900x700 --3d 'z=x^2-y^2'   # the same for a 3D graph
graphcalc --bench                               # slider-drag frame time against the 60 fps budget
graphcalc --bench-implicit                      # the same budget over eleven implicit and shaded relations
graphcalc --bench-suite-3d                      # time the 3D graphs in bench/3d (beside bench/desmos-3d-bench.js)
echo '[{"id":1,"latex":"1+1"}]' | graphcalc --analyze   # the engine's reply to panel rows
graphcalc --dump-panel-html panel.html          # the panel page, for testing in a browser
cargo check -p app --target x86_64-pc-windows-msvc   # type-check the window code from Linux or macOS
cargo check -p app --target aarch64-apple-darwin     # type-check the Mac window code (CC_aarch64_apple_darwin=clang on Linux)
```

Builds include Python (with numpy and scipy) when `PYTHON_ZIP` names the
zip `python python/pack.py TARGET python.zip` makes; `GRAPHCALC_PYTHON`
points a build at a `python3` at run time instead.
`graphcalc --run-python [IN.json [OUT.json]]` runs a script row as the panel
does (`{"rows": [...], "code": "..."}`).

Builds include Giac when `GIAC_WORKER` names a built `giac-worker.exe`;
without it Solve uses only its own algebra. `GRAPHCALC_GIAC` points a
build at a worker at run time instead (the Windows CI tests use it).

The window runs on Windows and macOS. On other systems the binary supports
the offscreen commands above.
