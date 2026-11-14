"""The launcher's calculator. Arithmetic is worked out here as you type ("2^10",
"sqrt(2)*3", "15% of 80"), without starting anything; units and currencies ("5 km to mi",
"20 usd in inr", "100 f to c") go to qalc (libqalculate), off the main loop. Enter
copies the answer. No GTK."""

import ast
import functools
import math
import operator
import re
import shutil
import subprocess
import warnings

from mars_shell.shared.spawn import copy

from .results import Result

GLYPH = "\U000F00EC"  # a calculator
SCORE = 120           # an answer goes first: you typed a sum to see it
QALC_TIMEOUT = 2      # s (a currency's first use fetches rates)
MAX_POWER = 10000     # 2**MAX_POWER is fine; a bigger exponent could hang the host
MAX_BITS = 1_000_000  # nor a big base to a small power: (10^1000)^1000 took 0.15 s, one more
                      # step would take seconds, all on the main loop
DIGITS_MAX = 4000     # digits written out; past that (Python won't str() past 4300) it's
                      # 1.631350185e4771

OPS = {ast.Add: operator.add, ast.Sub: operator.sub, ast.Mult: operator.mul,
       ast.Div: operator.truediv, ast.FloorDiv: operator.floordiv, ast.Mod: operator.mod,
       ast.Pow: operator.pow, ast.USub: operator.neg, ast.UAdd: operator.pos}
FUNCS = {"sqrt": math.sqrt, "cbrt": lambda x: math.copysign(abs(x) ** (1 / 3), x),
         "sin": math.sin, "cos": math.cos, "tan": math.tan, "asin": math.asin,
         "acos": math.acos, "atan": math.atan, "ln": math.log, "log": math.log10,
         "log2": math.log2, "exp": math.exp, "abs": abs, "round": round,
         "floor": math.floor, "ceil": math.ceil, "fact": lambda n: math.factorial(small(n))}
CONSTS = {"pi": math.pi, "π": math.pi, "e": math.e, "tau": math.tau}
PERCENT = re.compile(r"(\d+(?:\.\d+)?)\s*%")
# "100 + 10%" is 110, as on a pocket calculator (not 100.1)
PLUS_PERCENT = re.compile(r"(\d+(?:\.\d+)?)\s*([-+])\s*(\d+(?:\.\d+)?)\s*%")
MATHY = re.compile(r"[\d)]\s*[-+*/^%×÷]|\b(?:" + "|".join(FUNCS) + r")\s*\(|^\s*=")
# "5 km to mi", "20 usd in inr", "$20 to eur": a number first, a unit last (the greedy .*
# takes the last "to"/"in": "10 in to cm" is inches); "meet at 5 in room 2" isn't one
CONVERT = re.compile(r"^[^\w\s]?\s*[-+]?\d.*\s(to|in|as|into)\s+([^\d\s].*)$", re.I)
# what qalc reads as something else: "f" and "c" are femto and the speed of light, "gb"
# gram-bytes, "in" inches and "as" attoseconds
TEMPERATURE = {"f": "°F", "c": "°C", "k": "K", "°f": "°F", "°c": "°C"}
LOWER_UNITS = {"kb": "kB", "mb": "MB", "gb": "GB", "tb": "TB", "kmh": "km/h", "kph": "km/h"}
# what's typed is parsed as Python: "5km+3" is a SyntaxError, as it should be, but Python
# also warns ("invalid decimal literal") into the host's log on each keystroke
SOURCE = "<launcher sum>"
warnings.filterwarnings("ignore", category=SyntaxWarning, module=re.escape(SOURCE))


def small(n) -> int:
    if not (isinstance(n, int) and 0 <= n <= 1000):  # 1000! is instant; 10**6! is not
        raise ValueError
    return n


def evaluate(text: str):
    """The value of an arithmetic expression, or None if it isn't one (or is too big)."""
    expr = text.strip().lstrip("=").strip().replace("^", "**").replace("×", "*").replace("÷", "/")
    expr = PLUS_PERCENT.sub(r"(\1 * (1 \2 \3/100))", expr)
    expr = PERCENT.sub(r"(\1/100)", expr).replace(" of ", " * ")
    try:
        return walk(ast.parse(expr, filename=SOURCE, mode="eval").body)
    except (SyntaxError, ValueError, TypeError, ZeroDivisionError, OverflowError, KeyError,
            RecursionError):
        return None


def walk(node):
    if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)):
        return node.value
    if isinstance(node, ast.Name):
        return CONSTS[node.id]
    if isinstance(node, ast.BinOp) and type(node.op) in OPS:
        left, right = walk(node.left), walk(node.right)
        if isinstance(node.op, ast.Pow) and (abs(right) > MAX_POWER or (
                isinstance(left, int) and isinstance(right, int) and left.bit_length() * right > MAX_BITS)):
            raise OverflowError
        return OPS[type(node.op)](left, right)
    if isinstance(node, ast.UnaryOp) and type(node.op) in OPS:
        return OPS[type(node.op)](walk(node.operand))
    if isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and not node.keywords:
        return FUNCS[node.func.id](*[walk(a) for a in node.args])
    raise ValueError


def shown(value) -> tuple[str, str]:
    """(to show, to copy): grouped digits to read, plain ones to paste."""
    if isinstance(value, float):
        if value.is_integer() and abs(value) < 1e15:
            value = int(value)
        else:
            plain = f"{value:.10g}"
            return (plain if "e" in plain else f"{value:,.10g}"), plain
    if value.bit_length() > DIGITS_MAX * 3.32:  # (bits per digit)
        exponent = math.floor(math.log10(abs(value)))
        mantissa = 10 ** (math.log10(abs(value)) - exponent)
        plain = f"{'-' if value < 0 else ''}{mantissa:.10g}e{exponent}"
        return plain, plain
    plain = str(value)
    return (f"{value:,}" if len(plain) <= 30 else plain), plain


def results(text: str) -> list[Result]:
    """The answer, if the query is arithmetic (a lone number isn't a sum)."""
    if not MATHY.search(text):
        return []
    value = evaluate(text)
    if value is None or isinstance(value, complex) or (isinstance(value, float) and not math.isfinite(value)):
        return []
    show, plain = shown(value)
    return [answer(show, text.strip(), plain)]


def slow(text: str) -> list[Result]:
    """A conversion, from qalc (on a thread). Nothing if qalc isn't installed."""
    if not CONVERT.search(text) or evaluate(text) is not None or not qalc_path():
        return []
    try:
        line = qalc_line(qalc_query(text))
    except (OSError, subprocess.SubprocessError):
        return []
    if not line or "error" in line.lower() or line.lower() == text.strip().lower():
        return []
    value = line.lstrip("=≈ ").strip()
    # units it couldn't turn into the ones asked for ("2 mb·g"): not an answer
    if any(sign in value and sign not in text for sign in "×·"):
        return []
    return [answer(value, text.strip(), value)]


def qalc_query(text: str) -> str:
    """The query as qalc should read it: "to" before the unit asked for, with a "-" that
    asks for that unit alone ("3.107 mi", not "3 mi + 188 yd + 2.39 in"), and the units
    people type that qalc reads otherwise (TEMPERATURE, LOWER_UNITS)."""
    m = CONVERT.match(text.strip())
    head, target = m.string[:m.start(1)].rstrip(), m.group(2).strip()
    if target.lower() in TEMPERATURE:  # "100 f to c": a temperature, both ends
        target = TEMPERATURE[target.lower()]
        head = re.sub(r"(\d)\s*(°?[fck])$", lambda u: f"{u[1]} {TEMPERATURE[u[2].lower()]}", head, flags=re.I)
    words = [LOWER_UNITS.get(w.lower(), w) for w in head.split()]
    target = " ".join(LOWER_UNITS.get(w.lower(), w) for w in target.split())
    return f"{' '.join(words)} to {'' if target[0] in '+-' else '-'}{target}"


@functools.cache  # (installed after the host started: found at its next start)
def qalc_path() -> str | None:
    return shutil.which("qalc")


@functools.lru_cache(maxsize=64)  # typing back to a conversion doesn't start qalc again
def qalc_line(text: str) -> str:
    """qalc's answer line for text. A run that fails raises, so it isn't remembered."""
    out = subprocess.run([qalc_path(), "-t", text], capture_output=True, text=True,
                         timeout=QALC_TIMEOUT, stdin=subprocess.DEVNULL).stdout.strip()
    return out.splitlines()[-1].strip() if out else ""


def answer(show: str, sub: str, plain: str) -> Result:
    return Result(title=show, kind="Calculator", sub=sub, glyph=GLYPH, score=SCORE,
                  run=lambda: copy(plain), key="calc")
