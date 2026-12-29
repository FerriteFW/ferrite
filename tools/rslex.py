"""A small Rust lexer for tools/lang.py: every string literal of a source file with where it is (its span, the macro
or function whose arguments it is in, the item around it), leaving out comments and `#[cfg(test)]` items."""
import re

IDENT = re.compile(r"[A-Za-z_][A-Za-z0-9_]*")


class Lit:
    __slots__ = ("start", "end", "byte", "value", "calls", "item", "line", "prev", "raw", "argno")

    def __repr__(self):
        return f"{self.line}:{self.value!r} in {self.calls} ({self.item})"


def unescape(s, byte):
    """The literal's text. A byte string's bytes are read as UTF-8."""
    out, i = bytearray(), 0
    while i < len(s):
        c = s[i]
        if c != "\\":
            out += c.encode()
            i += 1
            continue
        n = s[i + 1]
        i += 2
        if n in "nrt0\\'\"":
            out.append({"n": 10, "r": 13, "t": 9, "0": 0, "\\": 92, "'": 39, '"': 34}[n])
        elif n == "x":
            out.append(int(s[i:i + 2], 16))
            i += 2
        elif n == "u":
            j = s.index("}", i)
            out += chr(int(s[i + 1:j].replace("_", ""), 16)).encode()
            i = j + 1
        elif n == "\n":
            while i < len(s) and s[i].isspace():
                i += 1
    return out.decode("utf-8", "surrogateescape")


def escape(v, byte):
    """A literal's source text for a value (a byte string's non-ASCII as \\x bytes)."""
    out = []
    for ch in v:
        o = ord(ch)
        if ch in '"\\':
            out.append("\\" + ch)
        elif ch == "\n":
            out.append("\\n")
        elif o == 0:
            out.append("\\0")
        elif o < 32:
            out.append(f"\\x{o:02x}")
        elif o < 127:
            out.append(ch)
        elif byte:
            out.append("".join(f"\\x{b:02x}" for b in ch.encode()))
        else:
            out.append(f"\\u{{{o:x}}}")
    return "".join(out)


def scan(src, tests=False):
    """The literals of `src`, comments left out, and tests too unless `tests`."""
    lits, i, n = [], 0, len(src)
    stack = []  # open brackets: (char, the call or macro name before it, commas so far)
    item = ""  # the last fn/const/static name
    last = ""  # the last code token
    lastid = ""
    skip_depth = None  # inside a #[cfg(test)] item: the depth it ends at
    pend_test = False
    line = 1
    pos_line = 0

    def ln(p):
        nonlocal line, pos_line
        line += src.count("\n", pos_line, p)
        pos_line = p
        return line

    while i < n:
        c = src[i]
        if c.isspace():
            i += 1
        elif src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
        elif src.startswith("/*", i):
            d, i = 1, i + 2
            while d and i < n:
                if src.startswith("/*", i):
                    d, i = d + 1, i + 2
                elif src.startswith("*/", i):
                    d, i = d - 1, i + 2
                else:
                    i += 1
        elif c == "#" and re.match(r"#!?\[", src[i:i + 3]):
            # an attribute: skipped whole (its strings are not text)
            d, j = 0, i
            while True:
                if src[j] == '"':
                    j = src.index('"', j + 1)
                    while src[j - 1] == "\\":
                        j = src.index('"', j + 1)
                elif src[j] == "[":
                    d += 1
                elif src[j] == "]":
                    d -= 1
                    if not d:
                        break
                j += 1
            a = re.sub(r"\s", "", src[i:j + 1])
            if not tests and skip_depth is None and re.match(r"#\[(test\]|cfg\((test|all\(test|any\(test))", a):
                pend_test = True
            i = j + 1
        elif c == '"' or (c in "bc" and src[i + 1:i + 2] == '"') or re.match(r'b?r#*"', src[i:i + 6]):
            m = re.match(r'(b|c)?(r(#*))?"', src[i:])
            byte, raw = m.group(1) == "b", m.group(2) is not None
            s = i + m.end()
            if raw:
                close = '"' + m.group(3)
                e = src.index(close, s)
                val, end = src[s:e], e + len(close)
            else:
                e = s
                while src[e] != '"':
                    e += 2 if src[e] == "\\" else 1
                val, end = unescape(src[s:e], byte), e + 1
            if skip_depth is None and not pend_test:
                l = Lit()
                l.start, l.end, l.byte, l.value, l.raw = i, end, byte, val, raw
                l.calls = tuple(x[1] for x in stack if x[1])
                l.argno = stack[-1][2] if stack else 0
                l.item, l.line, l.prev = item, ln(i), last
                lits.append(l)
            last = '"'
            i = end
        elif c == "'":
            m = re.match(r"'(\\u\{[0-9a-fA-F_]+\}|\\x..|\\.|[^\\'])'", src[i:])
            i += m.end() if m else 1
            last = "'"
        elif c.isalpha() or c == "_":
            m = IDENT.match(src, i)
            w = m.group()
            if last in ("fn", "const", "static", "mut", "mod", "impl", "enum", "struct") and w not in ("mut", "fn", "_"):
                if not (last == "const" and w == "fn"):
                    item = w if last != "mut" or lastid == "static" else item
            lastid, last = last, w
            i = m.end()
            if src.startswith("!", i) and src[i + 1:i + 2] in "([{ " and not src.startswith("!=", i):
                last = w + "!"
                i += 1
        else:
            if c in "([{":
                name = last if (IDENT.match(last) and c != "{") or last.endswith("!") else ""
                stack.append((c, name, 0))
                if pend_test and c == "{":
                    skip_depth, pend_test = len(stack), False
            elif c in ")]}":
                if skip_depth == len(stack):
                    skip_depth = None
                if stack:
                    stack.pop()
            elif c == ",":
                if stack:
                    x = stack[-1]
                    stack[-1] = (x[0], x[1], x[2] + 1)
                if pend_test and not (stack and stack[-1][0] == "("):
                    pend_test = False
            elif c == ";" and pend_test:
                if not stack or stack[-1][0] == "{":
                    pend_test = False
            last = c
            i += 1
    return lits
