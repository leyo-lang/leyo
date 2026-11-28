use crate::{error, fatal, parser::Program, warn};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Clone)]
pub enum Type {
    Integer,
    Float,
    Bool,
    String,
    Character,
    Array(Box<Type>),
    Function(Vec<Type>, Box<Type>),
    Void,
    Unknown,
}

#[derive(Clone)]
pub enum ObjectKind {
    Function(Type),
    Namespace(HashMap<String, Object>),
    Item(Type),
}

#[derive(Clone)]
pub struct Object {
    pub name: String,
    pub kind: ObjectKind,
    pub typed: Option<Type>,
    pub mutable: bool,
    pub exported: bool,
    pub usages: std::cell::Cell<u8>,
    pub s: usize,
    pub e: usize,
}

#[derive(PartialEq)]
pub enum TypedExpressionKind {
    Error,
    Atom(crate::lexer::Token),
    Binary(
        Box<TypedExpression>,
        crate::lexer::Token,
        Box<TypedExpression>,
    ),
    Unary(crate::lexer::Token, Box<TypedExpression>),
    Array(Vec<TypedExpression>),
    Call(Box<TypedExpression>, Vec<TypedExpression>),
    Index(Box<TypedExpression>, Box<TypedExpression>),
    Property(Box<TypedExpression>, Box<TypedExpression>),
    NamespaceProperty(Box<TypedExpression>, Box<TypedExpression>),
}

#[derive(PartialEq)]
pub struct TypedExpression {
    pub t: Type,
    pub k: TypedExpressionKind,
    pub s: usize,
    pub e: usize,
}
impl TypedExpression {
    fn new(t: Type, k: TypedExpressionKind, s: usize, e: usize) -> Self {
        TypedExpression { t, k, s, e }
    }

    const fn err() -> Self {
        Self {
            t: Type::Unknown,
            k: TypedExpressionKind::Error,
            s: 0,
            e: 0,
        }
    }
}

pub enum TypedStatementKind {
    Error,
    Block(Option<String>, Vec<TypedStatement>),
    VariableDeclaration(TypedExpression, TypedExpression),
    ConstantDeclaration(TypedExpression, TypedExpression),
    Assignment(TypedExpression, TypedExpression),
    Evaluation(TypedExpression),
    Loop(TypedExpression, Box<TypedStatement>),
    If(
        TypedExpression,
        Box<TypedStatement>,
        Option<Box<TypedStatement>>,
    ),
    Repeat(
        TypedExpression,
        Option<TypedExpression>,
        Box<TypedStatement>,
    ),
    Break,
    Continue,
    Function(String, Vec<TypedExpression>, Vec<TypedStatement>, Type),
    Return(Option<TypedExpression>),
}

pub struct TypedStatement {
    pub k: TypedStatementKind,
    pub s: usize,
    pub e: usize,
}
impl TypedStatement {
    fn new(k: TypedStatementKind, s: usize, e: usize) -> Self {
        Self { k, s, e }
    }

    const fn err() -> Self {
        Self {
            k: TypedStatementKind::Error,
            s: 0,
            e: 0,
        }
    }
}

pub type TypedProgram = Vec<TypedStatement>;

pub struct Scope {
    pub name: Option<String>,
    pub exported: bool,
    pub objects: HashMap<String, Object>,
}

struct Analyser {
    result: TypedProgram,
    source_id: usize,
    scopes: Vec<Scope>,
}

impl Analyser {
    fn new(id: usize) -> Self {
        Analyser {
            result: TypedProgram::new(),
            source_id: id,
            scopes: Vec::new(),
        }
    }

    fn finish(self) -> TypedProgram {
        self.result
    }

    fn is_name_keyword(&self, name: &str) -> bool {
        matches!(
            name,
            "new"
                | "const"
                | "export"
                | "repeat"
                | "while"
                | "if"
                | "break"
                | "continue"
                | "return"
                | "ns"
                | "fn"
        )
    }

    fn flatten_expr(&self, expr: &crate::parser::Expression) -> Option<Vec<String>> {
        use crate::parser::ExpressionKind;

        let mut result = Vec::new();
        match &expr.k {
            ExpressionKind::Atom(t) => {
                if t.t != crate::lexer::TokenType::Identifier {
                    error!("Unknown Atom In Object", self.source_id, expr.s, expr.e);
                    return None;
                }

                result.push(t.v.clone());
            }

            ExpressionKind::Property(lhs, rhs) | ExpressionKind::NamespaceProperty(lhs, rhs) => {
                result.append(&mut self.flatten_expr(lhs)?);
                result.append(&mut self.flatten_expr(rhs)?);
            }

            _ => {
                error!("Bad Expression", self.source_id, expr.s, expr.e);
                return None;
            }
        }

        Some(result)
    }

    fn get_object(&self, expr: &crate::parser::Expression) -> Option<Object> {
        let path = self.flatten_expr(expr)?;
        let mut flat = path.iter().rev();

        let first = flat.next()?;

        for scope in self.scopes.iter().rev() {
            let Some(mut obj) = scope.objects.get(first) else {
                continue;
            };

            loop {
                obj.usages.set(obj.usages.get().saturating_add(1));

                match &obj.kind {
                    ObjectKind::Item(_) | ObjectKind::Function(_) => {
                        if flat.next().is_some() {
                            error!("Does Not Have Further Fields", self.source_id, obj.s, obj.e);
                            return None;
                        }

                        return Some(obj.clone());
                    }

                    ObjectKind::Namespace(children) => {
                        let Some(next) = flat.next() else {
                            return Some(obj.clone());
                        };

                        let Some(child) = children.get(next) else {
                            error!("Does Not Contain This Field", self.source_id, obj.s, obj.e);
                            return None;
                        };

                        obj = child;
                    }
                }
            }
        }

        None
    }

    fn new_object(&mut self, obj: Object) -> bool {
        if let Some(scope) = self.scopes.last_mut() {
            scope.objects.insert(obj.name.clone(), obj);
            true
        } else {
            error!("Not In Scope", self.source_id, obj.s, obj.e);
            false
        }
    }

    fn create_object(
        &mut self,
        mut flat_name: Vec<String>,
        mutable: bool,
        exported: bool,
        t: &Type,
        s: usize,
        e: usize,
    ) {
        let last = flat_name.pop().unwrap();

        let mut add_to = &mut self.scopes.last_mut().unwrap().objects;

        for level in flat_name {
            if !add_to.contains_key(&level) {
                add_to.insert(
                    level.clone(),
                    Object {
                        name: level.clone(),
                        kind: ObjectKind::Namespace(HashMap::new()),
                        typed: None,
                        mutable: false,
                        exported,
                        usages: 0.into(),
                        s,
                        e,
                    },
                );
            }

            let Some(Object {
                kind: ObjectKind::Namespace(namespace),
                ..
            }) = add_to.get_mut(&level)
            else {
                error!("Expected Namespace", self.source_id, s, e);
                return;
            };

            add_to = namespace;
        }

        add_to.insert(
            last.clone(),
            Object {
                name: last,
                kind: ObjectKind::Item(t.clone()),
                typed: Some(t.clone()),
                mutable,
                exported,
                usages: 0.into(),
                s,
                e,
            },
        );
    }

    fn enter_scope(&mut self, name: Option<String>, exported: bool) {
        self.scopes.push(Scope {
            name,
            objects: HashMap::new(),
            exported,
        });
    }

    fn exit_scope(&mut self, s: usize, e: usize, allow_exports: bool) {
        let Some(scp) = self.scopes.pop() else {
            error!("No More Scopes To Exit", self.source_id, s, e);
            return;
        };

        let scp_objs = scp.objects;
        let name = scp.name;
        let mut add_to = HashMap::new();

        for (n, obj) in scp_objs {
            if obj.exported {
                if !allow_exports {
                    warn!("Exports Are Disallowed Here", self.source_id, obj.s, obj.e);
                    continue;
                }
                if name.is_some() {
                    add_to.insert(n, obj);
                } else {
                    warn!("Export In Unnamed Scope", self.source_id, obj.s, obj.e);
                }

                continue;
            }

            if obj.usages.get() == 0 {
                warn!("Unused Object", self.source_id, obj.s, obj.e)
            }
        }

        if !add_to.is_empty() {
            let name = name.unwrap();
            let Some(parent) = self.scopes.last_mut() else {
                error!("Export In Global");
                return;
            };

            parent.objects.insert(
                name.clone(),
                Object {
                    name,
                    kind: ObjectKind::Namespace(HashMap::new()),
                    typed: None,
                    mutable: false,
                    exported: scp.exported,
                    usages: std::cell::Cell::from(0),
                    s,
                    e,
                },
            );
        };
    }

    fn is_targetable(&self, texpr: &TypedExpression) -> bool {
        use TypedExpressionKind as tek;
        match texpr.k {
            tek::Atom(ref t) => t.t == crate::lexer::TokenType::Identifier,

            tek::Index(ref lhs, _) => self.is_targetable(lhs),

            tek::NamespaceProperty(ref lhs, ref rhs) => {
                self.is_targetable(lhs) && self.is_targetable(rhs)
            }

            tek::Property(ref lhs, ref rhs) => self.is_targetable(lhs) && self.is_targetable(rhs),

            _ => false,
        }
    }

    fn get_expression_type(&self, expr: &crate::parser::Expression) -> Option<Type> {
        use crate::parser::ExpressionKind::*;

        match &expr.k {
            Atom(token) => match token.t {
                crate::lexer::TokenType::Identifier => match token.v.as_str() {
                    "true" | "false" => Some(Type::Bool),
                    "nil" => Some(Type::Void),
                    _ => self
                        .get_object(expr)
                        .map(|obj| obj.typed.unwrap_or(Type::Unknown)),
                },

                crate::lexer::TokenType::Integer => Some(Type::Integer),
                crate::lexer::TokenType::Float => Some(Type::Float),
                crate::lexer::TokenType::String => Some(Type::String),
                crate::lexer::TokenType::Character => Some(Type::Character),

                _ => None,
            },

            Property(_, _) | NamespaceProperty(_, _) => self
                .get_object(expr)
                .map(|obj| obj.typed.unwrap_or(Type::Unknown)),

            _ => None,
        }
    }

    fn is_op_safe(&self, op: &crate::lexer::Token, t: &Type) -> bool {
        use crate::lexer::TokenType::*;

        if *t == Type::Integer || *t == Type::Float {
            matches!(
                op.t,
                Plus | PlusEquals
                    | Minus
                    | MinusEquals
                    | Multiply
                    | MultiplyEquals
                    | Divide
                    | DivideEquals
                    | Exponent
                    | ExponentEquals
                    | Modulous
                    | ModulousEquals
                    | Increment
                    | Decrement
                    | EqualTo
                    | NotEqualTo
            )
        } else if *t == Type::Bool {
            matches!(
                op.t,
                GreaterThan
                    | GreaterThanEqual
                    | LessThan
                    | LessThanEqual
                    | EqualTo
                    | NotEqualTo
                    | And
                    | Or
                    | Xor
                    | Not
            )
        } else if *t == Type::String {
            matches!(op.t, Plus | PlusEquals | EqualTo | NotEqualTo)
        } else {
            false
        }
    }

    fn analyse_expression(&mut self, expr: &crate::parser::Expression) -> TypedExpression {
        use crate::parser::ExpressionKind::*;

        let (typed_expr_kind, typed) = match &expr.k {
            Atom(a) => {
                let tt = match self.get_expression_type(expr) {
                    Some(t) => t,
                    None => {
                        error!("Unknown Identifier Object", self.source_id, expr.s, expr.e);
                        return TypedExpression::err();
                    }
                };

                (TypedExpressionKind::Atom(a.clone()), tt)
            }

            Binary(lhs, op, rhs) => {
                let tlhs = self.analyse_expression(lhs);
                let trhs = self.analyse_expression(rhs);

                if tlhs.t != trhs.t {
                    error!("Unmatched Types", self.source_id, tlhs.s, trhs.e);
                    return TypedExpression::err();
                }

                let t = tlhs.t.clone();

                if !self.is_op_safe(op, &t) {
                    error!(
                        "Operator Cannot Be Used On This Type",
                        self.source_id, tlhs.s, trhs.e
                    );
                    return TypedExpression::err();
                }

                (
                    TypedExpressionKind::Binary(Box::new(tlhs), op.clone(), Box::new(trhs)),
                    t,
                )
            }

            Unary(op, rhs) => {
                // not or minus
                let trhs = self.analyse_expression(rhs);
                let t = trhs.t.clone();

                if !self.is_op_safe(op, &t) {
                    error!(
                        "Operator Cannot Be Used On This Type",
                        self.source_id, op.s, trhs.e
                    );
                    return TypedExpression::err();
                }

                (TypedExpressionKind::Unary(op.clone(), Box::new(trhs)), t)
            }

            Array(values) => {
                if values.is_empty() {
                    (
                        TypedExpressionKind::Array(Vec::new()),
                        Type::Array(Box::new(Type::Unknown)),
                    )
                } else {
                    let mut values = values.iter();

                    let first = self.analyse_expression(values.next().unwrap()); // assume as values isnt empty
                    let t = first.t.clone();

                    let mut typed_values = Vec::from([first]);

                    for value in values {
                        let new = self.analyse_expression(value);

                        if new.t != t {
                            error!("Incompatable Array Types", self.source_id, value.s, value.e);
                            return TypedExpression::err();
                        }

                        typed_values.push(new);
                    }

                    (
                        TypedExpressionKind::Array(typed_values),
                        Type::Array(Box::new(t)),
                    )
                }
            }

            Call(name, params) => {
                let ns = name.s;
                let ne = name.e;

                let tname = self.analyse_expression(name);

                let mut tparams = Vec::new();
                for param in params {
                    tparams.push(self.analyse_expression(param));
                }

                let ret = match &tname.t {
                    Type::Function(exp_p, rett) => {
                        if exp_p.len() != tparams.len() {
                            error!(
                                "Incorrect Amount Of Parameters",
                                self.source_id, expr.s, expr.e
                            );
                            return TypedExpression::err();
                        }

                        for (exp, act) in exp_p.iter().zip(&tparams) {
                            if exp != &act.t {
                                error!("Incorrect Parameter Type", self.source_id, act.s, act.e);
                                return TypedExpression::err();
                            }
                        }

                        *rett.clone()
                    }

                    _ => {
                        error!("Callee Is Not A Function", self.source_id, ns, ne);
                        return TypedExpression::err();
                    }
                };

                (TypedExpressionKind::Call(Box::new(tname), tparams), ret)
            }

            Index(lhs, loc) => {
                let tlhs = self.analyse_expression(lhs);
                let tloc = self.analyse_expression(loc);

                let data_t = match &tlhs.t {
                    Type::Array(item_t) => (**item_t).clone(),

                    _ => {
                        error!("Is Not An Array", self.source_id, tlhs.s, tlhs.e);
                        return TypedExpression::err();
                    }
                };

                if tloc.t != Type::Integer {
                    error!(
                        "Array Index Must Be Integer",
                        self.source_id, tloc.s, tloc.e
                    );
                    return TypedExpression::err();
                }

                (
                    TypedExpressionKind::Index(Box::new(tlhs), Box::new(tloc)),
                    data_t,
                )
            }

            Property(lhs, rhs) => {
                let t = match self.get_expression_type(expr) {
                    Some(t) => t,
                    None => {
                        error!("Unknown Property Object", self.source_id, expr.s, expr.e);
                        return TypedExpression::err();
                    }
                };

                let tlhs = self.analyse_expression(lhs);
                let trhs = self.analyse_expression(rhs);

                (
                    TypedExpressionKind::Property(Box::new(tlhs), Box::new(trhs)),
                    t,
                )
            }

            NamespaceProperty(lhs, rhs) => {
                let t = match self.get_expression_type(expr) {
                    Some(t) => t,
                    None => {
                        error!("Unknown Namespace Object", self.source_id, expr.s, expr.e);
                        return TypedExpression::err();
                    }
                };

                let tlhs = self.analyse_expression(lhs);
                let trhs = self.analyse_expression(rhs);

                (
                    TypedExpressionKind::NamespaceProperty(Box::new(tlhs), Box::new(trhs)),
                    t,
                )
            }

            _ => {
                error!(
                    "Unknown Parser Expression Kind",
                    self.source_id, expr.s, expr.e
                );
                return TypedExpression::err();
            }
        };

        TypedExpression::new(typed, typed_expr_kind, expr.s, expr.e)
    }

    fn analyse_statement(&mut self, statement: crate::parser::Statement) -> TypedStatement {
        use crate::parser::StatementKind as Sk;

        let typed_stmt_kind = match statement.k {
            Sk::Assignment(target, value) => {
                let ttarget = self.analyse_expression(&target);
                if !self.is_targetable(&ttarget) {
                    error!(
                        "Item Is Not Targetable",
                        self.source_id, ttarget.s, ttarget.e
                    )
                }

                let tvalue = self.analyse_expression(&value);

                let Some(obj) = self.get_object(&value) else {
                    error!(
                        "No Object Found With This Name",
                        self.source_id, tvalue.s, tvalue.e
                    );
                    return TypedStatement::err();
                };

                if !obj.mutable {
                    error!(
                        "Cannot Reassign An Immutable Object",
                        self.source_id, statement.s, statement.e, "Consider Making This Immutable"
                    )
                }

                match obj.kind {
                    ObjectKind::Item(t) if tvalue.t == t => {}
                    ObjectKind::Function(r) if tvalue.t == r => {}
                    _ => {
                        error!("Mismatched Types", self.source_id, obj.s, obj.e);
                    }
                }

                TypedStatementKind::Assignment(ttarget, tvalue)
            }

            Sk::Block(name, stmts, exported) => TypedStatementKind::Block(
                name.clone(),
                self.analyse_scope(stmts, name.clone(), exported, name.is_some())
                    .0,
            ),

            Sk::Break => TypedStatementKind::Break,

            Sk::Continue => TypedStatementKind::Continue,

            Sk::Return(value) => {
                let tvalue = if let Some(v) = value {
                    let texpr = self.analyse_expression(&v);
                    Some(texpr)
                } else {
                    None
                };

                TypedStatementKind::Return(tvalue)
            }

            Sk::Function(name, params, body, exported) => {
                if self.is_name_keyword(&name) {
                    error!("Shadows Keyword", self.source_id, statement.s, statement.e)
                }

                let mut tparams = Vec::new();
                for param in params {
                    tparams.push(self.analyse_expression(&param));
                }

                let mut types = Vec::new();
                for tparam in &tparams {
                    types.push(tparam.t.clone());
                }

                let crate::parser::StatementKind::Block(_, stmts, _) = body.k else {
                    panic!()
                };

                let (tbody, ret) = self.analyse_scope(stmts, None, false, false);
                let ret = ret.unwrap_or(Type::Void);

                self.new_object(Object {
                    name: name.clone(),
                    kind: ObjectKind::Function(ret.clone()),
                    typed: Some(Type::Function(types, Box::new(ret.clone()))),
                    mutable: false,
                    exported,
                    usages: 0.into(),
                    s: body.s,
                    e: body.e,
                });

                TypedStatementKind::Function(name, tparams, tbody, ret)
            }

            Sk::VariableDeclaration(ref name, ref value, exported)
            | Sk::ConstantDeclaration(ref name, ref value, exported) => {
                let is_const = matches!(statement.k, Sk::ConstantDeclaration(..));
                let tname = self.analyse_expression(name);
                let tvalue = self.analyse_expression(value);

                let Some(mut flat_name) = self.flatten_expr(name) else {
                    return TypedStatement::err();
                };
                let last = flat_name.pop().unwrap();

                if self.is_name_keyword(last.as_str()) {
                    error!("Shadows Keyword", self.source_id, name.s, name.e)
                }

                let mut add_to = &mut self.scopes.last_mut().unwrap().objects;

                for level in flat_name {
                    if !add_to.contains_key(&level) {
                        add_to.insert(
                            level.clone(),
                            Object {
                                name: level.clone(),
                                kind: ObjectKind::Namespace(HashMap::new()),
                                typed: None,
                                mutable: false,
                                exported,
                                usages: 0.into(),
                                s: statement.s,
                                e: statement.e,
                            },
                        );
                    }

                    let Some(Object {
                        kind: ObjectKind::Namespace(namespace),
                        ..
                    }) = add_to.get_mut(&level)
                    else {
                        error!("Expected Namespace", self.source_id, name.s, name.e);
                        return TypedStatement::err();
                    };

                    add_to = namespace;
                }

                if is_const && add_to.contains_key(&last) {
                    error!(
                        "Duplicate Constant Declaration",
                        self.source_id, name.s, name.e
                    );
                    return TypedStatement::err();
                }

                add_to.insert(
                    last.clone(),
                    Object {
                        name: last,
                        kind: ObjectKind::Item(tvalue.t.clone()),
                        typed: Some(tvalue.t.clone()),
                        mutable: !is_const,
                        exported,
                        usages: 0.into(),
                        s: statement.s,
                        e: statement.e,
                    },
                );

                if is_const {
                    TypedStatementKind::ConstantDeclaration(tname, tvalue)
                } else {
                    TypedStatementKind::VariableDeclaration(tname, tvalue)
                }
            }

            Sk::Evaluation(expr) => {
                let texpr = self.analyse_expression(&expr);

                TypedStatementKind::Evaluation(texpr)
            }

            Sk::Loop(cond, stmt) => {
                let tcond = self.analyse_expression(&cond);

                if tcond.t != Type::Bool {
                    error!(
                        "Condition Must Evaluate To Boolean",
                        self.source_id, tcond.s, tcond.e
                    )
                }

                let tstmt = self.analyse_statement(*stmt);

                TypedStatementKind::Loop(tcond, Box::new(tstmt))
            }

            Sk::Repeat(cond, index, stmt) => {
                let tindex = if let Some(index) = index {
                    let Some(flat) = self.flatten_expr(&index) else {
                        return TypedStatement::err();
                    };

                    self.create_object(flat, false, false, &Type::Integer, index.s, index.e);
                    Some(self.analyse_expression(&index))
                } else {
                    None
                };

                let tcond = self.analyse_expression(&cond);
                let tstmt = self.analyse_statement(*stmt);

                if tcond.t != Type::Bool {
                    error!(
                        "Condition Must Evaluate To Boolean",
                        self.source_id, tcond.s, tcond.e
                    )
                }

                TypedStatementKind::Repeat(tcond, tindex, Box::new(tstmt))
            }

            Sk::If(cond, body, els) => {
                let tcond = self.analyse_expression(&cond);

                if tcond.t != Type::Bool {
                    error!(
                        "Condition Must Evaluate To Boolean",
                        self.source_id, tcond.s, tcond.e
                    )
                }

                let tbody = self.analyse_statement(*body);

                let tels = els.map(|x| self.analyse_statement(*x));

                TypedStatementKind::If(tcond, Box::new(tbody), tels.map(Box::new))
            }

            _ => {
                error!(
                    "Unknown Statement",
                    self.source_id, statement.s, statement.e
                );
                return TypedStatement::err();
            }
        };

        TypedStatement::new(typed_stmt_kind, statement.s, statement.e)
    }

    fn analyse_scope(
        &mut self,
        stmts: Vec<crate::parser::Statement>,
        name: Option<String>,
        exported: bool,
        allow_exports: bool,
    ) -> (Vec<TypedStatement>, Option<Type>) {
        let mut result = Vec::new();

        if stmts.is_empty() {
            return (result, None);
        }

        let amount_on_enter = self.scopes.len();
        self.enter_scope(name, exported);

        let mut ret_type = None;

        for stmt in stmts {
            let t = self.analyse_statement(stmt);

            if let TypedStatementKind::Return(ref rs) = t.k {
                let worked = match ret_type {
                    Some(ref t) => rs.as_ref().is_some_and(|x| &x.t == t),
                    None => {
                        if let Some(t) = rs {
                            ret_type = Some(t.t.clone())
                        } else {
                            ret_type = Some(Type::Void)
                        }

                        true
                    }
                };

                if !worked {
                    error!("Mismatched Return Types", self.source_id, t.s, t.e)
                }
            }

            result.push(t);
        }

        let s = result.last().unwrap().s;
        let e = result.last().unwrap().e;

        self.exit_scope(s, e, allow_exports);
        if amount_on_enter != self.scopes.len() {
            error!("Scope Has Been Overtaken", self.source_id, s, e)
        }

        (result, ret_type)
    }

    fn analyse_program(&mut self, program: Program) -> TypedProgram {
        let (res, ret) = self.analyse_scope(program, Some("global".to_string()), false, false);
        if ret.is_some() {
            fatal!("Cannot Return From Program", source: self.source_id)
        }
        res
    }
}

pub fn analyse(program: Program, id: usize) -> TypedProgram {
    let mut analyser = Analyser::new(id);
    analyser.result = analyser.analyse_program(program);
    analyser.finish()
}
