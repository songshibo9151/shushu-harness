"""Cold start for the two trusted U sources only. Not part of an installed compiler.

This is a deliberately small independent implementation of the U bootstrap
subset. Every input name is mapped to a private identifier. Python only executes
instructions constructed by this parser. Do not point it at untrusted code.
"""

import json
import re
import sys
import time
from array import array
from pathlib import Path

MASK = (1 << 64) - 1
LOW = -(1 << 63)
HIGH = (1 << 63) - 1


def check(a):
    if not LOW <= a <= HIGH:
        raise OverflowError(a)
    return a


def div(a, b):
    return check((-1 if (a < 0) != (b < 0) else 1) * (abs(a) // abs(b)))


def bits(a, b, left):
    if not 0 <= b < 64:
        raise ValueError("shift")
    return (((a << b) & MASK) ^ (1 << 63)) + LOW if left else a >> b


def span(a, start, n):
    if n < 0 or start < 0 or start + n > len(a):
        raise IndexError((start, n, len(a)))
    return memoryview(a)[start : start + n]


def receive(a, start, n):
    return sys.stdin.buffer.readinto(span(a, start, n))


def output(b, err=False):
    return (sys.stderr if err else sys.stdout).buffer.write(b)


def subscript(a, n):
    if not 0 <= n < len(a):
        raise IndexError((n, len(a)))
    return n


OPS = {
    op: p
    for p, group in enumerate(
        ["||", "&&", "|", "^", "&", "== !=", "< <= > >=", "<< >>", "+ -", "* / %"], 1
    )
    for op in group.split()
}
BUILTIN = {
    "印": lambda n: output(f"{n}\n".encode()),
    "报": lambda n: output(f"{n}\n".encode(), True),
    "叙": lambda n: output(str(n).encode()),
    "述": lambda n: output(str(n).encode(), True),
    "说": output,
    "叹": lambda b: output(b, True),
    "终": sys.exit,
    "时刻": time.monotonic_ns,
    "最小": min,
    "最大": max,
    "长度": len,
    "收": receive,
    "发": lambda a, i, n: output(span(a, i, n)),
    "示": lambda a, i, n: output(span(a, i, n), True),
    "匹": lambda a, i, n, s: int(span(a, i, n) == s),
}
PATTERN = re.compile(
    r'\s+|#[^\n]*|"(?:\\["nt\\]|[^"\\\n])*"|0x[\da-fA-F]+|[0-9]+'
    r"|[a-zA-Z_\u4e00-\u9fff][a-zA-Z_0-9\u4e00-\u9fff]*"
    r"|<<|>>|==|!=|>=|<=|&&|\|\||[-+*/%&|^!~<>=(){}\[\],]"
)


class Kernel:
    def __init__(self, path):
        text = path.read_text("utf-8")
        self.token = []
        offset = 0
        for part in PATTERN.finditer(text):
            if part.start() != offset:
                raise SyntaxError(text[offset : offset + 30])
            offset = part.end()
            t = part.group(0)
            if not t.isspace() and not t.startswith("#"):
                self.token.append(t)
        if offset != len(text):
            raise SyntaxError("trailing character")
        self.token += [""] * 4
        self.i = 0
        self.body = []
        self.g = []
        self.names = {}

    def fail(self, help_text):
        raise SyntaxError(
            f"{help_text} at {' '.join(self.token[self.i - 4 : self.i + 7])}"
        )

    def take(self, required=None):
        t = self.token[self.i]
        if required and t != required:
            self.fail(required)
        self.i += 1
        return t

    def eat(self, t):
        if self.token[self.i] != t:
            return False
        self.i += 1
        return True

    def name(self, key=None):
        t = self.take() if key is None else key
        if not t.isidentifier():
            self.fail("name")
        return self.names.setdefault(t, f"u{len(self.names)}")

    def args(self, params=False):
        items = []
        self.take("(")
        if not self.eat(")"):
            while True:
                items.append(self.name() if params else self.expr())
                if self.eat(")"):
                    break
                self.take(",")
        return "(" + ",".join(items) + ")"

    def index(self, a):
        if self.eat("["):
            n = self.expr()
            self.take("]")
            return f"{a}[at({a},{n})]"
        return a

    def expr(self, low=1):
        t = self.take()
        if t == "(":
            s = self.expr()
            self.take(")")
        elif t in ("-", "~", "!"):
            a = self.expr(11)
            s = f"int(not ({a}))" if t == "!" else f"check({t}({a}))"
        elif t.startswith('"'):
            s = repr(json.loads(t).encode())
        elif t[0].isdigit():
            s = str(check(int(t, 16 if t.startswith("0x") else 10)))
        else:
            a = self.name(t)
            s = a + self.args() if self.token[self.i] == "(" else self.index(a)
        while OPS.get(self.token[self.i], 0) >= low:
            op = self.take()
            b = self.expr(OPS[op] + 1)
            if op == "/":
                s = f"div({s},{b})"
            elif op == "%":
                s = f"rem({s},{b})"
            elif op in ("<<", ">>"):
                s = f"bits({s},{b},{op == '<<'})"
            elif op in ("||", "&&"):
                join = "and" if op == "&&" else "or"
                s = f"int(bool(({s}) {join} ({b})))"
            elif op in ("==", "!=", "<", "<=", ">", ">="):
                s = f"int(({s}) {op} ({b}))"
            else:
                s = f"check(({s}) {op} ({b}))"
        return s

    def block(self, level=1):
        self.take("{")
        pad = "    " * level
        self.body.append(pad + "pass")
        while not self.eat("}"):
            t = self.take()
            if t in ("若", "当"):
                self.body.append(
                    pad + ("if " if t == "若" else "while ") + self.expr() + ":"
                )
                self.block(level + 1)
                if t == "若" and self.eat("否"):
                    self.body.append(pad + "else:")
                    self.block(level + 1)
            elif t in ("停", "续"):
                self.body.append(pad + ("break" if t == "停" else "continue"))
            elif t == "归":
                self.body.append(pad + "return " + self.expr())
            elif self.token[self.i] == "(":
                self.body.append(pad + self.name(t) + self.args())
            else:
                name = self.name() if t in ("知", "变") else self.index(self.name(t))
                self.take("=")
                self.body.append(pad + name + " = " + self.expr())

    def run(self):
        self.take("一体")
        self.name()
        while self.token[self.i]:
            kind, name = self.take(), self.name()
            if kind == "术":
                self.body.append(f"def {name}{self.args(True)}:")
                if self.g:
                    self.body.append("    global " + ",".join(self.g))
                self.block()
            elif kind == "定":
                self.take("=")
                self.body.append(f"{name} = {self.expr()}")
            elif kind == "数":
                self.g.append(name)
                self.body.append(f"{name} = 0")
            elif kind in ("列", "字节"):
                self.take("[")
                n = self.expr()
                self.take("]")
                value = f"bytearray({n})" if kind == "字节" else f"array('q',[0])*{n}"
                self.body.append(f"{name} = {value}")
            else:
                self.fail("top level")
        ns = {
            "__builtins__": {},
            "bool": bool,
            "int": int,
            "at": subscript,
            "array": array,
            "bytearray": bytearray,
            "check": check,
            "div": div,
            "bits": bits,
            "rem": lambda a, b: a - div(a, b) * b,
        }
        ns.update({self.name(k): v for k, v in BUILTIN.items()})
        code = compile("\n".join(self.body), "<trusted-U-bootstrap>", "exec")
        exec(code, ns)
        return ns[self.name("主")]()


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1] not in ("编译器", "成器"):
        raise SystemExit("seed.py 编译器 | 成器")
    root = Path(__file__).resolve().parent.parent
    raise SystemExit(Kernel(root / "src" / (sys.argv[1] + ".u")).run())
