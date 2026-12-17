"""Runs the calculator's Python script rows.

The app starts this once and keeps it running, so numpy and scipy are
imported only once. It sends one JSON request per line on stdin:

    {"type": "run", "code": ..., "values": {...}, "functions": [...],
     "tick": n, "degrees": bool}

While a script runs, the script can ask the app things (calc.eval,
calc.solve); each question is a line on stdout starting with \\x01 and its
answer comes back as a line on stdin. When the script ends, the result is
a line starting with \\x02:

    {"output": printed text, "rows": [...], "set": {...}, "error": ...}

Before each time.sleep (and on calc.update()) the script so far goes out
as a line starting with \\x04, in the same form without "error", so a
script can animate: output and rows are everything so far, set only what
changed since the last one.

A run may name a "stop_file": when the app creates that file, the script
gets KeyboardInterrupt at once (or as its time.sleep / calc question
ends), and the result says "stopped". A thread watches for the file while
a script runs. (A file rather than a stdin line: stdin stays read on the
main thread only, as a second reader thread hung on Windows.)

Anything else the script writes to the real stdout would break this, so
print() is captured instead.
"""

import io
import json
import math
import os
import signal
import sys
import threading
import time
import traceback
import _thread

_real_stdout = sys.stdout
_real_stdin = sys.stdin
_real_sleep = time.sleep

try:  # Imported once, up front, so each run is quick.
    import numpy as np
except Exception:  # pragma: no cover - only without numpy
    np = None


def _unstoppable(work):
    """Runs work() with no stop landing inside it, then stops if one came.
    A stop halfway through a line to or from the app would leave half a
    line behind (on Windows an interrupted read loses its place)."""
    was = _in_script[0]
    _in_script[0] = False
    try:
        result = work()
    finally:
        _in_script[0] = was
    if was and _stop.is_set():
        raise KeyboardInterrupt
    return result


def _send(prefix, obj):
    def write():
        _real_stdout.write(prefix + json.dumps(obj, default=_plain) + "\n")
        _real_stdout.flush()
    _unstoppable(write)


def _plain(x):
    """numpy numbers and arrays as plain JSON."""
    if np is not None:
        if isinstance(x, np.ndarray):
            return x.tolist()
        if isinstance(x, np.generic):
            return x.item()
    if isinstance(x, complex):
        return [x.real, x.imag]
    raise TypeError(f"{type(x).__name__} can't be sent to the calculator")


# Set when the app asks the running script to stop.
_stop = threading.Event()
# Set while a script runs, so the watcher sleeps otherwise.
_running = threading.Event()
# The running script's stop file, guarded by _lock.
_lock = threading.Lock()
_active = {"stop_file": None}
# True only while a script's own code runs, so an interrupt that lands
# just after it ends is ignored (only ever read on the main thread).
_in_script = [False]


def _watch_stop():
    while True:
        _running.wait()
        _real_sleep(0.02)
        with _lock:
            path = _active["stop_file"]
            if path and not _stop.is_set() and os.path.exists(path):
                _stop.set()
                _thread.interrupt_main()


def _on_interrupt(signum, frame):
    if _in_script[0] and _stop.is_set():
        raise KeyboardInterrupt


def _check_stop():
    if _stop.is_set():
        raise KeyboardInterrupt


def _ask(obj):
    _check_stop()
    # The question and its answer as one: the app always answers.
    def ask():
        _send("\x01", obj)
        return _real_stdin.readline()
    line = _unstoppable(ask)
    if not line:
        raise SystemExit(0)
    reply = json.loads(line)
    if reply.get("error"):
        raise CalcError(reply["error"])
    return reply.get("value")


class CalcError(Exception):
    """Something the calculator couldn't do, such as an unknown name."""


# Significant figures rows are written with, when the graph's wrench menu
# rounds script data (None: every digit).
_digits = [None]


def _number(v):
    """A number as LaTeX the calculator reads: no exponent notation."""
    v = float(v)
    if math.isnan(v):
        return "0/0"
    if math.isinf(v):
        return "\\infty" if v > 0 else "-\\infty"
    if v == int(v) and abs(v) < 1e15:
        return str(int(v))
    s = repr(v) if _digits[0] is None else format(v, f".{_digits[0]}g")
    if "e" in s or "E" in s:
        mant, exp = s.lower().split("e")
        return f"{mant}\\cdot10^{{{int(exp)}}}"
    return s


def _point(p):
    return "\\left(" + _number(p[0]) + "," + _number(p[1]) + "\\right)"


def _pairs(xs, ys=None):
    if ys is None:
        pts = [tuple(p) for p in xs]
    else:
        pts = list(zip(list(xs), list(ys)))
    return pts


def _latex(value):
    """A Python value as calculator LaTeX: numbers, points, lists."""
    if isinstance(value, str):
        return value.replace(MATH, "")
    if np is not None and isinstance(value, np.ndarray):
        value = value.tolist()
    if isinstance(value, complex):
        sign = "+" if value.imag >= 0 else "-"
        return _number(value.real) + sign + _number(abs(value.imag)) + "i"
    if isinstance(value, (int, float)) or (np is not None and isinstance(value, np.generic)):
        return _number(value)
    if isinstance(value, tuple) and len(value) in (2, 3):
        return "\\left(" + ",".join(_number(c) for c in value) + "\\right)"
    if isinstance(value, (list, tuple)):
        return "\\left[" + ",".join(_latex(v) for v in value) + "\\right]"
    raise CalcError(f"{type(value).__name__} can't be written as a row")


class _Calc:
    """The `calc` module scripts use to talk to the graph."""

    CalcError = CalcError

    def __init__(self, request):
        self.values = dict(request.get("values", {}))
        self.tick = request.get("tick", 0)
        self.degrees = bool(request.get("degrees", False))
        self._rows = []
        self._set = {}
        self._flush = None

    # -- reading the graph --------------------------------------------------

    def __getitem__(self, name):
        if name not in self.values:
            raise CalcError(f"No row defines {name}")
        return self.values[name]

    def get(self, name, default=None):
        return self.values.get(name, default)

    def eval(self, latex):
        """Works out any expression the calculator can, with the graph's
        definitions: calc.eval("f(2)"), calc.eval(r"\\int_0^1 x^2 dx")."""
        return _convert(_ask({"type": "eval", "latex": _latex(latex)}))

    def function(self, name):
        """A row's function as a Python function that takes numbers or
        numpy arrays: f = calc.function("f"); f(np.linspace(0, 1, 50))."""
        def call(*args):
            arrays = [np.asarray(a, dtype=float) if np is not None else a for a in args]
            scalar = all(getattr(a, "ndim", 0) == 0 for a in arrays)
            if scalar:
                return _convert(_ask({"type": "call", "name": name, "args": [[float(a)] for a in arrays]}))[0]
            shape = np.broadcast(*arrays).shape
            flat = [np.broadcast_to(a, shape).ravel().tolist() for a in arrays]
            out = _ask({"type": "call", "name": name, "args": flat})
            return np.asarray(out, dtype=float).reshape(shape)
        call.__name__ = name
        return call

    def solve(self, latex, op=None):
        """Solve, as the Solve button does: the answer as LaTeX, with the
        steps in .steps. calc.solve("x^2-5x+6=0")."""
        reply = _ask({"type": "solve", "latex": _latex(latex), "op": op})
        return Solved(reply)

    # -- writing to the graph -----------------------------------------------

    def set(self, name, value):
        """Sets a slider (or any row name = number) to a value."""
        self._set[name] = _latex(value)
        self.values[name] = value

    def row(self, latex, **style):
        """Adds a row under the script, such as calc.row("y=x^2")."""
        self._rows.append(dict(style, latex=_latex(latex)))

    def point(self, x, y, label=None, **style):
        if label:
            style["label"] = label
        self.row(_point((x, y)), **style)

    def points(self, xs, ys=None, **style):
        """Points from two lists, or one list of (x, y) pairs."""
        self.row("\\left[" + ",".join(_point(p) for p in _pairs(xs, ys)) + "\\right]", **style)

    def curve(self, xs, ys=None, **style):
        """A line through points in order, without dots."""
        style.setdefault("connect", True)
        style.setdefault("dots", False)
        self.points(xs, ys, **style)

    def polygon(self, xs, ys=None, **style):
        pts = ",".join(_point(p) for p in _pairs(xs, ys))
        self.row("\\operatorname{polygon}\\left(" + pts + "\\right)", **style)

    def define(self, name, value):
        """A row name = value: a number, a point or a list."""
        self.row(name + "=" + _latex(value))

    def update(self):
        """Shows the script's rows, slider moves and output now, while it
        is still running (time.sleep does this too)."""
        if self._flush is not None:
            self._flush()

    def latex(self, value):
        """A value as the calculator's LaTeX."""
        return _latex(value)

    def math(self, value):
        """Prints as typeset math: print(calc.math(r"\\frac{1}{2}"))."""
        return Math(_latex(value))


# Marks typeset math in printed output: the panel draws what sits between
# two of these as math.
MATH = "\x03"


class Math(str):
    """LaTeX that prints as typeset math; otherwise an ordinary string."""

    def __str__(self):
        return MATH + str.__str__(self) + MATH

    def __format__(self, spec):
        return str(self) if not spec else format(str.__str__(self), spec)


class Note(str):
    """A step's words; $…$ inside prints as typeset math."""

    def __str__(self):
        return str.__str__(self).replace("$", MATH)

    def __format__(self, spec):
        return str(self) if not spec else format(str.__str__(self), spec)


class Step(dict):
    """One line of Solve's working: step['note'] (words) and step['latex']
    (math). print(step) shows both."""

    def __str__(self):
        note, math = self.get("note"), self.get("latex")
        return ": ".join(str(p) for p in (note, math) if p)

    __format__ = lambda self, spec: str(self)


def _step(s):
    if not isinstance(s, dict):
        return s
    step = Step(s)
    if isinstance(step.get("note"), str):
        step["note"] = Note(step["note"])
    if isinstance(step.get("latex"), str):
        step["latex"] = Math(step["latex"])
    return step


class Solved(Math):
    """Solve's answer as LaTeX (prints as math); .steps holds the working,
    .reply all of it."""

    def __new__(cls, reply):
        answer = ""
        if isinstance(reply, dict):
            answer = reply.get("answer") or ""
        s = super().__new__(cls, answer)
        s.reply = reply
        steps = (reply or {}).get("steps", []) if isinstance(reply, dict) else []
        s.steps = [_step(x) for x in steps]
        s.error = (reply or {}).get("error") if isinstance(reply, dict) else None
        return s

    def __str__(self):
        if not str.__str__(self) and self.error:
            return self.error
        return Math.__str__(self)


def _convert(v):
    """Values from the calculator: lists of numbers become numpy arrays."""
    if isinstance(v, dict) and "re" in v:
        return complex(v["re"], v["im"])
    if isinstance(v, list) and v and all(isinstance(x, (int, float)) or x is None for x in v):
        arr = [float("nan") if x is None else x for x in v]
        return np.array(arr) if np is not None else arr
    if isinstance(v, list) and v and isinstance(v[0], list):
        return [tuple(p) for p in v]
    return v


def _run(request):
    digits = request.get("digits")
    _digits[0] = int(digits) if isinstance(digits, (int, float)) and digits >= 1 else None
    calc = _Calc(request)
    out = io.StringIO()
    names = {"calc": calc, "np": np, "math": math, "__name__": "__script__"}
    if np is not None:
        names["numpy"] = np
    for name, value in calc.values.items():
        if name.isidentifier() and name not in names:
            names[name] = value
    for name in request.get("functions", []):
        if name.isidentifier() and name not in names:
            names[name] = calc.function(name)
    error = None
    sys.modules["calc"] = calc  # `import calc` works too

    def flush():
        _send("\x04", {"output": out.getvalue(), "rows": calc._rows, "set": calc._set})
        calc._set = {}

    def sleep(seconds):
        flush()
        # In short naps, so a stop comes through at once.
        end = time.monotonic() + max(0.0, float(seconds))
        while True:
            _check_stop()
            left = end - time.monotonic()
            if left <= 0:
                break
            _real_sleep(min(left, 0.05))

    calc._flush = flush
    time.sleep = sleep
    sys.stdout = out
    stopped = False
    try:
        try:
            _in_script[0] = True
            exec(compile(request.get("code", ""), "script", "exec"), names)
        finally:
            _in_script[0] = False
    except SystemExit:
        pass
    except KeyboardInterrupt:
        stopped = True
    except BaseException as e:  # noqa: BLE001 - shown to the user
        tb = traceback.extract_tb(e.__traceback__)
        line = next((f.lineno for f in reversed(tb) if f.filename == "script"), None)
        if isinstance(e, SyntaxError):
            line = e.lineno
        error = {"message": f"{type(e).__name__}: {e}", "line": line}
    finally:
        sys.stdout = _real_stdout
        time.sleep = _real_sleep
        calc._flush = None
    if _stop.is_set():
        stopped = True
        error = None
    return {"output": out.getvalue(), "rows": calc._rows, "set": calc._set, "error": error,
            "stopped": stopped}


def _preload():
    """scipy's parts scripts use most, imported while Python waits for the
    first run (a script that imports one meanwhile waits for it here)."""
    for name in ("scipy.integrate", "scipy.optimize", "scipy.interpolate",
                 "scipy.special", "scipy.linalg", "scipy.fft"):
        try:
            __import__(name)
        except Exception:  # noqa: BLE001 - only without scipy
            pass


def main():
    signal.signal(signal.SIGINT, _on_interrupt)
    threading.Thread(target=_watch_stop, daemon=True).start()
    threading.Thread(target=_preload, daemon=True).start()
    for line in _real_stdin:
        line = line.strip()
        if not line:
            continue
        try:
            try:
                request = json.loads(line)
            except ValueError:
                continue
            if not isinstance(request, dict) or request.get("type") != "run":
                continue
            with _lock:
                _stop.clear()
                _active["stop_file"] = request.get("stop_file")
            _running.set()
            try:
                values = request.get("values", {})
                request["values"] = {k: _convert(v) for k, v in values.items()}
                reply = _run(request)
            finally:
                _running.clear()
                with _lock:
                    _active["stop_file"] = None
            _send("\x02", reply)
        except KeyboardInterrupt:
            # A stop that came as a run was ending (the handler ignores it).
            continue


if __name__ == "__main__":
    main()
