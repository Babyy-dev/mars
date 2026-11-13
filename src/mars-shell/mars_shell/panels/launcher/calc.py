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

from mars_shell.shared.spawn import copy

from .results import Result

GLYPH = "\U000F00EC"  # a calculator
SCORE = 120           # an answer goes first: you typed a sum to see it
QALC_TIMEOUT = 2      # s (a currency's first use fetches rates)
MAX_POWER = 10000     # 2**MAX_POWER is fine; a bigger exponent could hang the host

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
CONVERT = re.compile(r"\d.*\b(to|in|as)\b\s+\S", re.I)  # "5 km to mi", "20 usd in inr"


def small(n) -> int:
    if not (isinstance(n, int) and 0 <= n <= 1000):  # 1000! is instant; 10**6! is not
        raise ValueError
    return n


def evaluate(text: str):
    """The value of an arithmetic expression, or None if it isn't one (or is too big)."""
    expr = text.strip().lstrip("=").replace("^", "**").replace("×", "*").replace("÷", "/")
    expr = PLUS_PERCENT.sub(r"(\1 * (1 \2 \3/100))", expr)
    expr = PERCENT.sub(r"(\1/100)", expr).replace(" of ", " * ")
    try:
        return walk(ast.parse(expr, mode="eval").body)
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
        if isinstance(node.op, ast.Pow) and abs(right) > MAX_POWER:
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
        line = qalc_line(text)
    except (OSError, subprocess.SubprocessError):
        return []
    if not line or "error" in line.lower() or line.lower() == text.strip().lower():
        return []
    value = line.lstrip("=≈ ").strip()
    return [answer(value, text.strip(), value)]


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
