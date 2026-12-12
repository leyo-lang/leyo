use crate::{error, fatal};
use ExpressionKind as Ek;
use StatementKind as Sk;

#[derive(PartialEq, Clone, Debug)]
pub enum ExpressionKind {
    Error,
    Atom(crate::lexer::Token),
    Binary(Box<Expression>, crate::lexer::Token, Box<Expression>),
    Unary(crate::lexer::Token, Box<Expression>),
    Array(Vec<Expression>),
    Call(Box<Expression>, Vec<Expression>),
    Index(Box<Expression>, Box<Expression>),
    Property(Box<Expression>, Box<Expression>),
}

#[derive(PartialEq, Clone, Debug)]
pub struct Expression {
    pub k: ExpressionKind,
    pub s: usize,
    pub e: usize,
}

impl Expression {
    fn new(k: ExpressionKind, s: usize, e: usize) -> Self {
        Expression { k, s, e }
    }

    const fn err() -> Self {
        Expression {
            k: Ek::Error,
            s: 0,
            e: 0,
        }
    }
}

#[derive(PartialEq, Clone, Debug)]
pub enum StatementKind {
    None,
    End,
    Error,
    Block(Option<String>, Vec<Statement>, bool),
    VariableDeclaration(Expression, Expression, bool),
    ConstantDeclaration(Expression, Expression, bool),
    Assignment(Expression, Expression),
    Evaluation(Expression),
    Loop(Expression, Box<Statement>),
    If(Expression, Box<Statement>, Option<Box<Statement>>),
    Repeat(Expression, Option<Expression>, Box<Statement>),
    Break,
    Continue,
    Function(String, Vec<Expression>, Box<Statement>, bool),
    Return(Option<Expression>),
    Import(Expression, Option<Expression>),
}

#[derive(PartialEq, Clone, Debug)]
pub struct Statement {
    pub k: StatementKind,
    pub s: usize,
    pub e: usize,
}

impl Statement {
    pub const fn new(k: StatementKind, s: usize, e: usize) -> Self {
        Statement { k, s, e }
    }

    const fn err() -> Self {
        Statement {
            k: Sk::Error,
            s: 0,
            e: 0,
        }
    }
}

pub type Program = Vec<Statement>;

#[derive(Clone, Copy)]
struct BindingPower {
    l: u8,
    r: u8,
}
impl BindingPower {
    const fn new(l: u8, r: u8) -> Self {
        BindingPower { l, r }
    }
}
impl Default for BindingPower {
    fn default() -> Self {
        Self::new(0, 0)
    }
}

fn is_comparison(token: &crate::lexer::Token) -> bool {
    use crate::lexer::TokenType::*;

    matches!(
        token.t,
        EqualTo | NotEqualTo | GreaterThan | LessThan | GreaterThanEqual | LessThanEqual
    )
}

fn get_binding_power(token: &crate::lexer::Token) -> Option<BindingPower> {
    use crate::lexer::TokenType::*;

    let bp = match token.t {
        Or => BindingPower::new(3, 4),
        Xor => BindingPower::new(5, 6),
        And => BindingPower::new(7, 8),

        EqualTo | NotEqualTo | GreaterThan | LessThan | GreaterThanEqual | LessThanEqual => {
            BindingPower::new(10, 10)
        }

        Plus | Minus => BindingPower::new(14, 15),
        Multiply | Divide | Modulous => BindingPower::new(16, 17),

        Exponent => BindingPower::new(19, 17),

        Not => BindingPower::new(0, 20),
        _ => return None,
    };

    Some(bp)
}

struct Parser {
    tokens: crate::lexer::LexerResult,
    result: Program,
    source_id: usize,
    depth: u16,
    last_token: crate::lexer::Token,
}

impl Parser {
    fn new(tokens: crate::lexer::LexerResult, id: usize) -> Self {
        let mut tokens = tokens;
        tokens.reverse();
        Parser {
            tokens,
            result: Program::new(),
            source_id: id,
            depth: 0u16,
            last_token: crate::lexer::Token {
                t: crate::lexer::TokenType::Unknown,
                v: String::new(),
                s: 0,
                e: 0,
            },
        }
    }

    fn finish(self) -> Program {
        self.result
    }

    fn is_skipable(&self, t: &crate::lexer::Token) -> bool {
        use crate::lexer::TokenType::*;
        match t.t {
            Semicolon | Eof => true,
            Unknown => fatal!("Unknown Token", self.source_id, t.s, t.e),
            _ => false,
        }
    }

    fn get(&mut self) -> Option<crate::lexer::Token> {
        let t = self.tokens.pop();
        if let Some(t) = &t {
            if t.t == crate::lexer::TokenType::Eof {
                return None;
            };
            self.last_token = t.clone();
        };
        t
    }

    fn peek(&mut self) -> Option<crate::lexer::Token> {
        self.tokens.last().cloned()
    }

    fn reverse(&mut self, t: crate::lexer::Token) {
        self.tokens.push(t);
    }

    fn has_equals_before_semicolon(&self) -> bool {
        use crate::lexer::TokenType::*;

        for token in self.tokens.iter().rev() {
            match token.t {
                Equals | PlusEquals | MinusEquals | MultiplyEquals | DivideEquals
                | ExponentEquals | ModulousEquals | Increment | Decrement => return true,
                Semicolon | OpenBrace | CloseBrace | Eof => return false,
                _ => {}
            }
        }
        false
    }

    fn parse_no_sides(&mut self, item: crate::lexer::Token) -> Expression {
        use crate::lexer::TokenType::*;
        let start = item.s;
        let end = item.e;
        match item.t {
            Identifier | Integer | Float | Character | String => {
                Expression::new(Ek::Atom(item), start, end)
            }
            OpenBracket => {
                let mut expr = self.parse_expression(BindingPower::default());

                match self.get() {
                    Some(token) if token.t == CloseBracket => {
                        expr.s = start;
                        expr.e = token.e;
                        expr
                    }

                    Some(token) => {
                        error!(
                            "Expected `)` to close this parenthesized expression",
                            self.source_id,
                            token.s,
                            token.e,
                            "Add the closing parenthesis before the next token, or remove the unmatched opening parenthesis."
                        );
                        Expression::err()
                    }

                    None => {
                        error!(
                            "Parenthesized expression is not closed",
                            self.source_id,
                            item.s,
                            item.e,
                            "Add a matching `)` before the end of the input."
                        );
                        Expression::err()
                    }
                }
            }
            OpenSquareBracket => {
                let mut array = Vec::new();

                let Some(ini) = self.peek() else {
                    fatal!("Array Followed By EOF", self.source_id, item.s, item.e)
                };

                if ini.t == CloseSquareBracket {
                    self.get();
                    return Expression::new(Ek::Array(array), item.s, ini.e);
                }

                let csbe = loop {
                    array.push(self.parse_expression(BindingPower::default()));

                    let Some(next) = self.peek() else {
                        fatal!("Unclosed Square Brackets", self.source_id, item.s, item.e);
                    };

                    if next.t == CloseSquareBracket {
                        self.get();
                        break next.e;
                    } else if next.t == Comma {
                        self.get();
                    } else {
                        error!(
                            "Expected `,` or `]` after this array item",
                            self.source_id,
                            next.s,
                            next.e,
                            "Separate array elements with commas and close the array with `]`."
                        );
                        return Expression::err();
                    }
                };

                Expression::new(Ek::Array(array), item.s, csbe)
            }
            Minus => Expression::new(
                Ek::Unary(
                    item,
                    Box::new(self.parse_expression(BindingPower::new(0, 18))),
                ),
                start,
                self.last_token.e,
            ),
            Not => Expression::new(
                Ek::Unary(
                    item,
                    Box::new(self.parse_expression(BindingPower::new(0, 20))),
                ),
                start,
                self.last_token.e,
            ),
            _ => {
                error!(
                    "Token cannot start an expression",
                    self.source_id,
                    item.s,
                    item.e,
                    "Start an expression with a value, identifier, `(`, `[`, unary `-`, or `not`."
                );
                Expression::err()
            }
        }
    }

    fn parse_left_side(&mut self, lhs: Expression, op: crate::lexer::Token) -> Expression {
        match get_binding_power(&op) {
            Some(c) => {
                let rhs = self.parse_expression(c);
                let rhse = rhs.e;
                let lhss = lhs.s;

                Expression::new(Ek::Binary(Box::new(lhs), op, Box::new(rhs)), lhss, rhse)
            }
            None => {
                error!(
                    "Token is not a supported infix operator",
                    self.source_id,
                    op.s,
                    op.e,
                    "Use an operator supported between two expressions, or check for a missing statement separator."
                );
                Expression::err()
            }
        }
    }

    fn parse_postfix(&mut self, mut lhs: Expression) -> Expression {
        use crate::lexer::TokenType::*;

        let lhss = lhs.s;

        while let Some(next) = self.peek() {
            match next.t {
                OpenBracket => {
                    self.get();

                    let mut args = Vec::new();

                    if self.peek().is_some_and(|x| x.t != CloseBracket) {
                        loop {
                            args.push(self.parse_expression(BindingPower::default()));

                            match self.peek() {
                                Some(t) if t.t == Comma => {
                                    self.get();
                                }
                                _ => break,
                            }
                        }
                    }

                    let end = match self.get() {
                        Some(t) if t.t == CloseBracket => t.e,
                        Some(t) => {
                            error!(
                                "Expected `)` to close this function call",
                                self.source_id,
                                t.s,
                                t.e,
                                "Close the argument list with `)` after the final argument."
                            );
                            return Expression::err();
                        }
                        None => {
                            error!(
                                "Function call is missing its closing `)`",
                                self.source_id, next.s, next.e, "Add `)` after the call arguments."
                            );
                            return Expression::err();
                        }
                    };

                    lhs = Expression::new(Ek::Call(Box::new(lhs), args), lhss, end);
                }

                OpenSquareBracket => {
                    self.get();
                    let index = self.parse_expression(BindingPower::default());

                    let Some(close) = self.get() else {
                        error!(
                            "Array index is missing its closing `]`",
                            self.source_id, next.s, next.e, "Add `]` after the index expression."
                        );
                        return Expression::err();
                    };

                    if close.t != CloseSquareBracket {
                        fatal!(
                            "Expected closing square bracket",
                            self.source_id,
                            close.s,
                            close.e
                        );
                    }

                    lhs = Expression::new(Ek::Index(Box::new(lhs), Box::new(index)), lhss, close.e)
                }

                FullStop => {
                    self.get();
                    let Some(post) = self.get() else {
                        fatal!(
                            "FullStop Followed By EOF",
                            self.source_id,
                            next.s,
                            next.e + 1
                        );
                    };

                    if post.t != Identifier {
                        error!(
                            "Expected a member name after `.`",
                            self.source_id,
                            post.s,
                            post.e,
                            "Property access uses a dotted identifier, such as `object.member`."
                        );
                        return Expression::err();
                    }

                    let posts = post.s;
                    let poste = post.e;

                    lhs = Expression::new(
                        Ek::Property(
                            Box::new(lhs),
                            Box::new(Expression::new(Ek::Atom(post), posts, poste)),
                        ),
                        lhss,
                        poste,
                    )
                }

                _ => break,
            }
        }

        lhs
    }

    fn parse_expression(&mut self, bp: BindingPower) -> Expression {
        let Some(lhs) = self.get() else {
            error!(
                format!("Expected Token After This \"{}\"", self.last_token.v).as_str(),
                self.source_id, self.last_token.s, self.last_token.e
            );
            return Expression::err();
        };

        let mut lhs = self.parse_no_sides(lhs);
        lhs = self.parse_postfix(lhs);

        while let Some(op) = self.peek() {
            let op_bp = match get_binding_power(&op) {
                Some(bp) => bp,
                None => break,
            };

            if op_bp.l <= bp.r {
                break;
            }

            if is_comparison(&op)
                && matches!(
                    &lhs.k,
                    Ek::Binary(_, previous, _) if is_comparison(previous)
                )
            {
                error!(
                    "Comparison operators cannot be chained",
                    self.source_id,
                    op.s,
                    op.e,
                    "Combine two comparisons with `and` or `or`, for example `a < b and b < c`."
                );

                return Expression::err();
            }

            self.get();
            lhs = self.parse_left_side(lhs, op);
            lhs = self.parse_postfix(lhs);
        }

        lhs
    }

    fn parse_statement(&mut self) -> Statement {
        use crate::lexer::TokenType::*;

        let ot = self.get();

        let Some(t) = ot else {
            if self.depth > 0 {
                fatal!(
                    "Unclosed Block",
                    self.source_id,
                    self.last_token.s,
                    self.last_token.e
                )
            }
            return Statement::new(Sk::End, 0, 0);
        };

        if self.is_skipable(&t) {
            return Statement::new(Sk::None, 0, 0);
        };

        match if t.t != String { t.v.as_str() } else { "_" } {
            "new" => {
                let Some(mut c) = self.peek() else {
                    fatal!(
                        "Keyword Followed By EOF",
                        self.source_id,
                        t.s,
                        t.e,
                        "Consider Removing This Keyword"
                    )
                };

                self.get();

                let mut export = c.t == Identifier && c.v == "export";
                if export {
                    let Some(next) = self.peek() else {
                        fatal!("Declaration Followed By EOF", self.source_id, c.s, c.e)
                    };
                    c = next;
                    self.get();
                }

                let Some(t) = self.peek() else {
                    fatal!("Declaration Followed By EOF", self.source_id, t.s, t.e)
                };

                if t.t == Identifier && t.v == "export" {
                    export = true;
                    self.get();
                };

                if c.v == "const" {
                    let name = self.parse_expression(BindingPower::default());

                    let Some(should_be_equals) = self.get() else {
                        fatal!(
                            "Constant Declaration Followed By EOF",
                            self.source_id,
                            c.s,
                            self.last_token.e
                        )
                    };

                    if should_be_equals.t != Equals {
                        error!(
                            "Constant declaration is missing `=` and an initializer",
                            self.source_id,
                            c.e + 1,
                            should_be_equals.e,
                            "Use `new const name = value`."
                        );
                        return Statement::err();
                    }
                    Statement::new(
                        Sk::ConstantDeclaration(
                            name,
                            self.parse_expression(BindingPower::default()),
                            export,
                        ),
                        t.s,
                        self.last_token.e,
                    )
                } else {
                    let cs = c.s;
                    self.reverse(c);

                    let name = self.parse_expression(BindingPower::default());

                    let Some(should_be_equals) = self.get() else {
                        fatal!(
                            "Variable Declaration Followed By EOF",
                            self.source_id,
                            cs,
                            self.last_token.e
                        )
                    };

                    if should_be_equals.t != Equals {
                        error!(
                            "Variable declaration is missing `=` and an initializer",
                            self.source_id, cs, should_be_equals.e, "Use `new name = value`."
                        );
                        return Statement::err();
                    }

                    Statement::new(
                        Sk::VariableDeclaration(
                            name,
                            self.parse_expression(BindingPower::default()),
                            export,
                        ),
                        t.s,
                        self.last_token.e,
                    )
                }
            }

            "{" => {
                let (new_depth, err) = self.depth.overflowing_add(1);
                if err {
                    fatal!("Exceeded Maximum Depth", self.source_id, t.s, t.e)
                }
                self.depth = new_depth;
                Statement::new(
                    Sk::Block(None, self.parse_block(), false),
                    t.s,
                    self.last_token.e,
                )
            }

            "}" => {
                let (new_depth, err) = self.depth.overflowing_sub(1);
                if err {
                    fatal!(
                        "Does Not Close Any Block",
                        self.source_id,
                        t.s,
                        t.e,
                        "Consider Removing This '}'"
                    )
                }
                self.depth = new_depth;
                Statement::new(Sk::End, 0, 0)
            }

            "while" => {
                let expr = self.parse_expression(BindingPower::default());
                let Some(opening) = self.peek() else {
                    fatal!(
                        "While Loop Unopened",
                        self.source_id,
                        self.last_token.e - 1,
                        self.last_token.e
                    )
                };

                if !matches!(opening.t, OpenBrace | Colon | Semicolon) {
                    error!(
                        "Expected While Loop Body",
                        self.source_id, opening.s, opening.e
                    );
                    return Statement::err();
                }
                if opening.t == Colon {
                    self.get();
                }
                let stmt = self.parse_statement();
                let stmte = stmt.e;

                Statement::new(Sk::Loop(expr, Box::new(stmt)), t.e, stmte)
            }

            "if" => {
                let expr = self.parse_expression(BindingPower::default());
                let Some(opening) = self.peek() else {
                    fatal!(
                        "If Statement Unopened",
                        self.source_id,
                        self.last_token.e - 1,
                        self.last_token.e
                    )
                };

                if opening.t == Colon {
                    self.get();
                } else if opening.t != OpenBrace {
                    error!(
                        "Expected If Statement Body",
                        self.source_id, opening.s, opening.e
                    );
                    return Statement::err();
                }

                let stmt = self.parse_statement();

                let had_semicolon = if self.peek().is_some_and(|t| t.t == Semicolon) {
                    self.get()
                } else {
                    None
                };

                let else_clause = if let Some(err) = self.peek()
                    && err.t == Identifier
                    && err.v == "else"
                {
                    self.get();
                    match self.peek() {
                        Some(x) if x.t == Colon => {
                            self.get();
                            Some(Box::new(self.parse_statement()))
                        }
                        Some(x) if x.t == OpenBrace => Some(Box::new(self.parse_statement())),
                        Some(x) if x.t == Identifier && x.v == "if" => {
                            Some(Box::new(self.parse_statement()))
                        }
                        Some(x) => {
                            error!(
                                "Expected ':', '{', or 'if' after 'else'",
                                self.source_id, x.s, x.e
                            );
                            return Statement::err();
                        }
                        None => {
                            fatal!("Else Followed By EOF", self.source_id, err.s, err.e);
                        }
                    }
                } else {
                    if let Some(hs) = had_semicolon {
                        self.reverse(hs);
                    }
                    None
                };

                Statement::new(
                    Sk::If(expr, Box::new(stmt), else_clause),
                    t.s,
                    self.last_token.e,
                )
            }

            "repeat" => {
                let count = self.parse_expression(BindingPower::default());

                let target = if self
                    .peek()
                    .is_some_and(|x| x.t == Identifier && x.v == "as")
                {
                    self.get();
                    Some(self.parse_expression(BindingPower::default()))
                } else {
                    None
                };

                let Some(opening) = self.peek() else {
                    fatal!(
                        "Repeat Statement Unopened",
                        self.source_id,
                        self.last_token.e - 1,
                        self.last_token.e
                    )
                };

                if opening.t == Colon {
                    self.get();
                } else if opening.t != OpenBrace {
                    error!(
                        "Expected Repeat Statement Body",
                        self.source_id, opening.s, opening.e
                    );
                    return Statement::err();
                }

                let stmt = self.parse_statement();
                let stmte = stmt.e;

                Statement::new(Sk::Repeat(count, target, Box::new(stmt)), t.s, stmte)
            }

            "break" => Statement::new(Sk::Break, t.s, t.e),

            "continue" => Statement::new(Sk::Continue, t.s, t.e),

            "return" => {
                let value = if self
                    .peek()
                    .is_some_and(|x| x.t != Semicolon && x.t != CloseBrace)
                {
                    Some(self.parse_expression(BindingPower::default()))
                } else {
                    None
                };

                Statement::new(Sk::Return(value), t.s, self.last_token.e)
            }

            "ns" => {
                let Some(t) = self.peek() else {
                    fatal!(
                        "NS Keyword Followed By EOF",
                        self.source_id,
                        t.s,
                        t.e,
                        "Consider Removing This Keyword"
                    )
                };

                let export = t.t == Identifier && t.v == "export";
                if export {
                    self.get();
                };

                let name = self.peek();
                let name = match name {
                    None => None,
                    Some(c) if c.t == OpenBrace => None,
                    Some(c) if c.t == Identifier => {
                        self.get();
                        Some(c.v)
                    }
                    Some(c) => {
                        error!(
                            "Expected a namespace identifier or `{`",
                            self.source_id, c.s, c.e, "Write `ns name { ... }` or `ns { ... }`."
                        );
                        return Statement::err();
                    }
                };

                let Some(next) = self.peek() else {
                    fatal!(
                        "Unopened Namespace",
                        self.source_id,
                        self.last_token.s,
                        self.last_token.e
                    );
                };

                if next.t != OpenBrace {
                    error!(
                        "Expected `{` to begin the namespace body",
                        self.source_id,
                        next.s,
                        next.e,
                        "A namespace body must be enclosed in braces."
                    );
                }
                self.get();

                let (new_depth, err) = self.depth.overflowing_add(1);
                if err {
                    fatal!("Exceeded Maximum Depth", self.source_id, t.s, t.e)
                }
                self.depth = new_depth;
                Statement::new(Sk::Block(name, self.parse_block(), export), t.s, next.e)
            }

            "fn" => {
                let Some(t) = self.peek() else {
                    fatal!(
                        "Keyword Followed By EOF",
                        self.source_id,
                        t.s,
                        t.e,
                        "Consider Removing This Keyword"
                    )
                };

                let export = t.t == Identifier && t.v == "export";
                if export {
                    self.get();
                };

                let Some(name) = self.get() else {
                    fatal!("Unnamed Function", self.source_id, t.s, t.e)
                };

                if name.t != Identifier {
                    error!(
                        "Expected an identifier as the function name",
                        self.source_id,
                        t.s,
                        name.e,
                        "Declare functions as `fn name(parameters) { ... }`."
                    );
                    return Statement::err();
                }

                let Some(next) = self.peek() else {
                    fatal!("Unopened Function", self.source_id, t.s, name.e)
                };

                if next.t != OpenBracket {
                    error!(
                        "Expected `(` before function parameters",
                        self.source_id,
                        next.s,
                        next.e,
                        "Write the parameter list immediately after the function name."
                    );
                    return Statement::err();
                }

                self.get();

                let mut args = Vec::new();

                if self.peek().is_some_and(|x| x.t != CloseBracket) {
                    loop {
                        args.push(self.parse_expression(BindingPower::default()));

                        match self.peek() {
                            Some(t) if t.t == Comma => {
                                self.get();
                            }
                            _ => break,
                        }
                    }
                }

                match self.get() {
                    Some(t) if t.t == CloseBracket => {}
                    Some(t) => {
                        error!(
                            "Expected `)` after function parameters",
                            self.source_id,
                            t.s,
                            t.e,
                            "Separate parameters with commas and close the list with `)`. "
                        );
                        return Statement::err();
                    }
                    None => {
                        error!(
                            "Function parameter list is not closed",
                            self.source_id,
                            next.s,
                            next.e,
                            "Add a matching `)` after the parameters."
                        );
                        return Statement::err();
                    }
                }

                match self.peek() {
                    Some(t) if t.t == OpenBrace => {}
                    Some(t) if t.t == Colon => {
                        self.get();
                    }
                    Some(t) => {
                        error!(
                            "Expected a function body",
                            self.source_id,
                            t.s,
                            t.e,
                            "Start the body with `{` or separate a single statement body with `:`."
                        );
                        return Statement::err();
                    }
                    None => {
                        fatal!("No Function Body", self.source_id, t.s, t.e);
                    }
                }

                let stmt = self.parse_statement();
                let stmte = stmt.e;

                Statement::new(
                    Sk::Function(name.v, args, Box::new(stmt), export),
                    t.s,
                    stmte,
                )
            }

            "import" => {
                let path = self.parse_expression(BindingPower::default());

                let ident = if self
                    .peek()
                    .is_some_and(|x| x.t == Identifier && x.v == "as")
                {
                    self.get();
                    Some(self.parse_expression(BindingPower::default()))
                } else {
                    None
                };

                Statement::new(Sk::Import(path, ident), t.s, self.last_token.e)
            }

            _ => {
                let ts = t.s;
                self.reverse(t);

                if self.has_equals_before_semicolon() {
                    let target = self.parse_expression(BindingPower::default());

                    match self.get() {
                        Some(eq) if eq.t == Equals => {
                            let value = self.parse_expression(BindingPower::default());
                            let valuee = value.e;

                            Statement::new(Sk::Assignment(target, value), ts, valuee)
                        }

                        Some(op) if matches!(op.t, Increment | Decrement) => {
                            let (binary_type, binary_value) = if op.t == Increment {
                                (Plus, "+")
                            } else {
                                (Minus, "-")
                            };
                            let one = Expression::new(
                                Ek::Atom(crate::lexer::Token {
                                    t: Integer,
                                    v: "1".to_string(),
                                    s: op.s,
                                    e: op.e,
                                }),
                                op.s,
                                op.e,
                            );
                            let binary_op = crate::lexer::Token {
                                t: binary_type,
                                v: binary_value.to_string(),
                                s: op.s,
                                e: op.e,
                            };
                            let value = Expression::new(
                                Ek::Binary(Box::new(target.clone()), binary_op, Box::new(one)),
                                target.s,
                                op.e,
                            );
                            Statement::new(Sk::Assignment(target, value), ts, op.e)
                        }

                        Some(op)
                            if matches!(
                                op.t,
                                PlusEquals
                                    | MinusEquals
                                    | MultiplyEquals
                                    | DivideEquals
                                    | ModulousEquals
                                    | ExponentEquals
                            ) =>
                        {
                            let (binary_type, binary_value) = match op.t {
                                PlusEquals => (Plus, "+"),
                                MinusEquals => (Minus, "-"),
                                MultiplyEquals => (Multiply, "*"),
                                DivideEquals => (Divide, "/"),
                                ModulousEquals => (Modulous, "%"),
                                ExponentEquals => (Exponent, "**"),
                                _ => unreachable!(),
                            };

                            let value = self.parse_expression(BindingPower::default());
                            let valuee = value.e;

                            let binary_op = crate::lexer::Token {
                                t: binary_type,
                                v: binary_value.to_string(),
                                s: op.s,
                                e: op.e,
                            };

                            let result = Expression::new(
                                Ek::Binary(Box::new(target.clone()), binary_op, Box::new(value)),
                                target.s,
                                valuee,
                            );

                            Statement::new(Sk::Assignment(target, result), ts, valuee)
                        }

                        Some(other) => {
                            error!(
                                "Expected an assignment operator after the target",
                                self.source_id,
                                other.s,
                                other.e,
                                "Use `=`, `+=`, `-=`, `*=`, `/=`, `%=`, or `**=`."
                            );
                            Statement::err()
                        }

                        None => {
                            error!(
                                "Assignment ended before an operator was found",
                                self.source_id,
                                self.last_token.s,
                                self.last_token.e,
                                "Add an assignment operator and a value, or remove the incomplete target."
                            );
                            Statement::err()
                        }
                    }
                } else {
                    let expr = self.parse_expression(BindingPower::default());
                    let exprs = expr.s;
                    let expre = expr.e;

                    Statement::new(Sk::Evaluation(expr), exprs, expre)
                }
            }
        }

        //error!("Unknown Statement", self.source_id, t.s, t.e);
        //Statement::err()
    }

    fn parse_block(&mut self) -> Vec<Statement> {
        let mut result = Vec::new();
        loop {
            let stmt = self.parse_statement();

            if stmt.k == Sk::End {
                break;
            } else if stmt.k == Sk::None {
                continue;
            } else if stmt.k == Sk::Error {
                // fast forward
                while self
                    .get()
                    .is_some_and(|x| x.t != crate::lexer::TokenType::Semicolon)
                {}
            }

            let p = self.peek();
            if let Some(p) = p
                && p.t != crate::lexer::TokenType::Semicolon
            {
                error!(
                    "Expected a statement separator before this token",
                    self.source_id,
                    p.s,
                    p.e,
                    "End the preceding statement with a newline or `;`, or check for a missing block delimiter."
                );
            }

            result.push(stmt);
        }
        result
    }
}

pub fn parse(tokens: crate::lexer::LexerResult, id: usize) -> Program {
    let mut parser = Parser::new(tokens, id);
    parser.result = parser.parse_block();
    parser.finish()
}
