# Leyo syntax reference

This document describes the syntax accepted by the current Leyo compiler in this repository. Leyo is statically typed with inferred types; several familiar-looking forms are not implemented yet. Examples use `.leyo` source files.

## Quick example

```leyo
new const answer = 42
new greeting = "hello"

fn twice(value) {
    return value * 2
}

if answer > 0:
    greeting = greeting + "!"

new result = twice(answer)
```

## Source layout and statement endings

- Spaces, tabs, and carriage returns are ignored between tokens. Newlines usually end a statement.
- A newline is treated like a semicolon when the preceding token can finish an expression (an identifier, literal, `)`, `]`, or `}`). A final newline is recommended; omitting it can produce a warning.
- Newlines inside `(...)` and `[...]` are ignored for statement separation, so expressions and argument/array lists can span lines.
- A newline after an operator that continues an expression is ignored. Continuation tokens include arithmetic, comparison, boolean operators, `.`, `**`, and `=`. A following `else` also continues the preceding `if`.
- Explicit `;` ends a statement. Extra semicolons and empty statements are skipped.
- Braces delimit blocks. A block body can also follow `:` for `if`, `while`, `repeat`, and `fn`; a colon is optional before a function body introduced by `{`.
- There is no indentation-based block syntax: indentation is cosmetic. For example, `if condition:` must still be followed by a statement or braced block; indentation alone does not form a block.

## Names and reserved words

Identifiers start with an ASCII letter or `_`; later characters may be ASCII letters, digits, or `_`. Identifiers are case-sensitive. Non-ASCII letters are not accepted in names.

The compiler treats these words as statement keywords where applicable: `new`, `const`, `export`, `while`, `if`, `else`, `repeat`, `as`, `break`, `continue`, `return`, `ns`, `fn`, and `import`. `and`, `or`, `not`, and `xor` are lexer-level operators. `true`, `false`, and `nil` are recognized as literals by type analysis. Some words are context-sensitive rather than globally reserved: for example, `else` is checked after an `if`, and `as` is checked after `repeat`, `import`, or `export`-style constructs.

`const` is used after `new`, not as a standalone declaration. The compiler also rejects some keyword spellings as declared names.

## Literals

```leyo
0
42
1'000'000
3.14
.5
"text"
'c'
'\n'
true
false
nil
```

- Integers and floats use decimal digits. Apostrophes may be used as digit separators and are discarded (`1'000` is read as `1000`); separator placement is not strictly validated.
- A decimal point makes a number a float. A leading decimal point is allowed when followed by a digit (`.5`). A trailing decimal point is also lexed as a float (`2.`). More than one decimal point is an error.
- A minus sign is an operator, not part of the numeric literal: write `-5` as unary minus applied to `5`.
- Strings use double quotes. Supported escapes are `\\`, `\"`, `\n`, `\r`, `\t`, `\0`, `\b`, and `\f`. Unknown escapes report an error.
- Characters use single quotes and contain exactly one character, or one supported escape, such as `'x'` or `'\t'`.
- `true` and `false` have boolean type; `nil` has void type. There is no separate `null` spelling.

## Comments

```leyo
// line comment
/* block comment */
```

Line comments run to the next newline. Block comments use `/* ... */`; nesting and unterminated-comment handling are not implemented robustly, so avoid nested block comments and close every comment.

## Declarations, assignment, and expressions as statements

```leyo
new count = 3
new const label = "items"
count = count + 1
count += 1
count **= 2
count  // expression statement: evaluate a name
```

- `new name = expression` declares a mutable variable; `new const name = expression` declares an immutable constant.
- Types are inferred from the initializer. There is no type annotation syntax in the parser.
- Declaration and assignment targets are names or dotted property paths (for example `new config.limit = 5`); arbitrary expressions are not valid declaration names.
- Assignment operators are `=`, `+=`, `-=`, `*=`, `/=`, `%=`, and `**=`. Compound assignment is expanded as the corresponding binary operation.
- An expression by itself is a valid statement, including a function call.
- `+=`, `-=`, `*=`, `/=`, `%=`, and `**=` are supported as compound assignments. Postfix `x++` and `x--` are also supported as statements and desugar to `x = x + 1` / `x = x - 1`. They are not expressions and cannot be used inside a larger expression.

## Operators and precedence

From lowest to highest precedence:

| Operators | Meaning |
|---|---|
| `or` | boolean OR |
| `xor` | boolean exclusive OR |
| `and` | boolean AND |
| `==`, `!=`, `<`, `>`, `<=`, `>=` | comparisons |
| `+`, `-` | addition and subtraction |
| `*`, `/`, `%` | multiplication, division, remainder |
| unary `-`, unary `not` | negation and boolean negation |
| `**` | exponentiation |
| calls `(...)`, indexing `[...]`, property access `.` | postfix operations |

Use parentheses to make grouping explicit. Exponentiation is parsed right-associatively (`a ** b ** c` groups as `a ** (b ** c)`). Comparisons are non-associative: chaining comparisons such as `a < b < c` is rejected. Unary minus binds below exponentiation (`-a ** b` parses as `-(a ** b)`).

The lexer recognizes `!`, but the expression parser does not use it for boolean negation; write `not value`. Boolean operators are words, not `&&` / `||` symbols. There is no standalone bitwise operator syntax.

Exponentiation and Division create floats from integers to ensure safety so please take account of this.

## Arrays, calls, indexing, and properties

```leyo
new values = [10, 20, 30]
new empty = []
new first = values[0]
new total = add(values[0], values[1])
new item = library.member
new nested = library.member(values[0]).field
```

- Arrays are comma-separated and may be empty. Their item type is inferred; elements must have compatible types.
- Calls accept comma-separated arguments and may be empty.
- Indexing uses `[]`; indices must be integers.
- `.` accesses a property/name after an expression. The right side must be an identifier.
- Calls, indexing, and property access can be chained.
- A trailing comma is not explicitly supported by the parser; use a value after each comma.

## Control flow

```leyo
if ready {
    work()
} else if retry:
    attempt()
else:
    stop()

while running: {
    tick()
}

repeat 5 as index {
    print(index)
}

break
continue
```

- `if condition` requires a boolean condition and a body. The body can be a braced block or the single statement after `:`. `else` accepts a block, a colon body, or another `if`.
- `while condition` is the loop form. Its condition must be boolean; its body can be braced or a single statement, optionally introduced by `:`.
- `repeat count` repeats according to the supplied expression. Optional `as name` introduces an integer loop index. The count expression must satisfy the compiler's integer requirements.
- `break` and `continue` are parsed as statements; their placement is validated by later compiler stages.
- There is no `for` or `do ... while` syntax in the current parser.

## Functions and returns

```leyo
fn add(a, b) {
    return a + b
}

fn always_true() {
    return true
}
```

- Functions are declared with `fn name(parameter, ...) { ... }` or `fn name(parameter, ...): statement`.
- Parameters are names. Their types are inferred from uses and return expressions; there is no parameter or return type annotation syntax.
- `return` may have an expression or be bare. Returns within a function must agree on a compatible type. A top-level `return` is invalid.
- The function body is a scope; declarations inside it are local. Function calls use ordinary postfix call syntax.
- Function declarations do not support anonymous functions, defaults, or explicit generics.

## Namespaces and exports

```leyo
ns math {
    new const answer = 42
    fn double(x) { return x * 2 }
}

ns export public_api {
    new const version = 1
}

new const shared = 7
new export mutable_shared = 8
fn export greet(name) { return "hello" + name }
```

- `ns [export] [name] { ... }` creates a namespace scope. The namespace name is optional in the grammar, though a name is needed to refer to it usefully. In a regular named namespace such as `ns math { ... }`, only members explicitly marked `export` are visible through `math.member` or to importers; unmarked members remain private. For example:

  ```leyo
  ns math {
      new const export pi = 3.14
      new internal_only = 5
  }
  ```

  Here `math.pi` is visible, while `math.internal_only` is not. `ns export math { ... }` is the opt-in form that exports every member.
- `new [export] name = ...`, `new const [export] name = ...`, and `fn [export] name(...) ...` support exporting their declared item.
- Exports are valid only in scopes that allow them (such as an exported namespace); an export marker does not make a local item globally visible by itself.
- This syntax is still evolving; check compiler diagnostics if you combine export markers with nested scopes.

## Imports and modules

```leyo
import std.test
import helpers.math as math
```

- Import paths are dotted identifier paths, not quoted strings. The optional `as name` selects the local namespace name; otherwise the last path component is used.
- File imports resolve relative to the importing file. The resolver looks for `path.leyo`, then `path/init.leyo`.
- `std.*` imports are resolved from embedded standard library modules. At present this repository embeds `std.test`.
- Imported modules are inserted as namespace scopes. Circular imports are rejected.

## Type behavior and current limitations

Leyo's current semantic types are integer, float, boolean, string, character, homogeneous array, function, and void. Types are inferred rather than declared. Numeric and operator compatibility is checked statically; conditions must be boolean, and array indices must be integers. `+` supports numeric addition and string concatenation; arithmetic, comparison, equality, and boolean operators have type-specific rules.

The parser recognizes several tokens that are not complete language features. In particular, `!` and `^` are not operator spellings; exponentiation is `**`. The lexer has no support for hexadecimal, binary, scientific-notation, or underscore-separated numeric literals. The language has no parsed type annotations, class declarations, `for` loops, or lambda syntax in this version.
