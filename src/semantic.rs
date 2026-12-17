use crate::{error, fatal, ice, parser::Program, warn};
use std::collections::HashMap;

#[derive(Debug, PartialEq, Eq, Clone)]
pub enum Type {
    Integer,
    Float,
    Bool,
    String,
    Character,
    Array(Box<Type>),
    Function(Vec<Type>, Box<Type>),
    Void,
    Name,
    Unknown,
    Unverified(usize),
}

#[derive(Clone, PartialEq, Eq)]
pub enum ObjectKind {
    Function(Type),
    Namespace(HashMap<String, Object>),
    Item(Type),
}

#[derive(Clone, PartialEq, Eq)]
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
    Debug(Box<TypedExpression>),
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
    IncDec(TypedExpression, bool, bool), // obj, is_inc_else_dec, is_int_else_float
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
    pub is_global: bool,
}

struct Analyser {
    result: TypedProgram,
    source_id: usize,
    scopes: Vec<Scope>,
    queue: HashMap<String, Object>,
    subsitutions: HashMap<usize, Type>,
    next_sub_id: usize,
}

impl Analyser {
    fn new(id: usize) -> Self {
        Analyser {
            result: TypedProgram::new(),
            source_id: id,
            scopes: Vec::new(),
            queue: HashMap::new(),
            subsitutions: HashMap::new(),
            next_sub_id: 0,
        }
    }

    fn finish(self) -> (HashMap<usize, Type>, TypedProgram) {
        (self.subsitutions, self.result)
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
                    error!(
                        "Expected an identifier in this name path",
                        self.source_id,
                        expr.s,
                        expr.e,
                        "Declaration and namespace paths must consist only of identifier names joined with dots."
                    );
                    return None;
                }

                result.push(t.v.clone());
            }

            ExpressionKind::Property(lhs, rhs) => {
                result.append(&mut self.flatten_expr(lhs)?);
                result.append(&mut self.flatten_expr(rhs)?);
            }

            _ => {
                error!(
                    "Expression cannot be used as a declaration or namespace name",
                    self.source_id, expr.s, expr.e
                );
                return None;
            }
        }

        Some(result)
    }

    fn get_object(&self, expr: &crate::parser::Expression) -> Option<&Object> {
        let path = self.flatten_expr(expr)?;
        let (first, rest) = path.split_first()?;

        for scope in self.scopes.iter().rev() {
            let Some(mut obj) = scope.objects.get(first) else {
                continue;
            };

            obj.usages.update(|x| x.saturating_add(1));

            for next in rest {
                let ObjectKind::Namespace(children) = &obj.kind else {
                    error!(
                        "Cannot access a member on a non-namespace value",
                        self.source_id,
                        obj.s,
                        obj.e,
                        "Only namespace values can be followed by a dotted member name."
                    );
                    return None;
                };

                let Some(child) = children.get(next) else {
                    error!(
                        "Namespace does not expose this member",
                        self.source_id,
                        obj.s,
                        obj.e,
                        "Check the member spelling and mark the declaration with `export` if it should be accessible here."
                    );
                    return None;
                };

                obj = child;
                obj.usages.update(|x| x.saturating_add(1));
            }

            return Some(obj);
        }

        None
    }

    fn new_object(&mut self, obj: Object) -> bool {
        if let Some(scope) = self.scopes.last_mut() {
            scope.objects.insert(obj.name.clone(), obj);
            true
        } else {
            error!(
                "Cannot register an item because no scope is active",
                self.source_id,
                obj.s,
                obj.e,
                "Check that declaration analysis is running inside a block or program scope."
            );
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
        let Some(last) = flat_name.pop() else {
            ice!(
                "create_object received an empty flattened name path; callers must validate that a declaration has at least one identifier before registering it."
            )
        };

        let Some(last_scope) = self.scopes.last_mut() else {
            ice!(
                "create_object was called without an active semantic scope; object registration must happen between enter_scope and exit_scope."
            )
        };

        let mut add_to = &mut last_scope.objects;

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
                error!(
                    "Expected a namespace while resolving this dotted name",
                    self.source_id,
                    s,
                    e,
                    "Every path segment before the final member must name a namespace."
                );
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
                exported: false,
                usages: 0.into(),
                s,
                e,
            },
        );
    }

    fn enter_scope(&mut self, name: Option<String>, exported: bool, is_global: bool) {
        let mut objects = HashMap::new();
        objects.extend(self.queue.drain());
        self.scopes.push(Scope {
            name,
            objects,
            exported,
            is_global,
        });
    }

    fn exit_scope(&mut self, s: usize, e: usize, allow_exports: bool) {
        let Some(scp) = self.scopes.pop() else {
            error!(
                "Cannot exit a semantic scope because the scope stack is empty",
                self.source_id, s, e, "Check that every scope entry has exactly one matching exit."
            );
            return;
        };

        let export_all = scp.exported;
        let name = scp.name;
        let is_global = scp.is_global;

        let mut exported_objects = HashMap::new();
        let mut namespace_objects = HashMap::new();

        for (n, obj) in scp.objects {
            // Export markers at file scope are accepted by the syntax, but they
            // do not create a namespace boundary. Keep those items in the
            // ordinary global scope instead of trying to re-export them.
            if !is_global && (export_all || obj.exported) {
                if !allow_exports {
                    if is_global {
                        warn!(
                            "Exports Are Disallowed Here",
                            self.source_id, obj.s, obj.e, "check if this is a double export"
                        );
                    } else {
                        warn!("Exports Are Disallowed Here", self.source_id, obj.s, obj.e);
                    }

                    continue;
                }

                if name.is_some() {
                    exported_objects.insert(n.clone(), obj.clone());
                    namespace_objects.insert(n, obj);
                } else {
                    warn!("Export In Unnamed Scope", self.source_id, obj.s, obj.e);
                }

                continue;
            }

            namespace_objects.insert(n.clone(), obj.clone());

            let has_exports = matches!(
                &obj.kind,
                ObjectKind::Namespace(children) if !children.is_empty()
            );

            if obj.usages.get() == 0 && !has_exports {
                warn!(
                    "Declared item is never used",
                    self.source_id,
                    obj.s,
                    obj.e,
                    "Remove the declaration if it is unnecessary, or use it in this scope."
                );
            }
        }

        if let Some(name) = name {
            let Some(parent) = self.scopes.last_mut() else {
                if !exported_objects.is_empty() {
                    error!(
                        "Cannot attach exported declarations because the global scope has no parent scope",
                        "Exported items must be declared inside a named namespace."
                    );
                }
                return;
            };

            // Keep private members available to code in this module, but expose
            // only explicitly exported members through a normal namespace.
            let members = if export_all {
                namespace_objects
            } else {
                exported_objects
            };

            parent.objects.insert(
                name.clone(),
                Object {
                    name,
                    kind: ObjectKind::Namespace(members),
                    typed: None,
                    mutable: false,

                    // Preserve the namespace's original export metadata.
                    exported: export_all,

                    usages: std::cell::Cell::from(0),
                    s,
                    e,
                },
            );
        }
    }

    fn is_targetable(&self, texpr: &TypedExpression) -> bool {
        use TypedExpressionKind as tek;
        match texpr.k {
            tek::Atom(ref t) => t.t == crate::lexer::TokenType::Identifier,

            tek::Index(ref lhs, _) => self.is_targetable(lhs),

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
                        .map(|obj| obj.typed.clone().unwrap_or(Type::Unknown)),
                },

                crate::lexer::TokenType::Integer => Some(Type::Integer),
                crate::lexer::TokenType::Float => Some(Type::Float),
                crate::lexer::TokenType::String => Some(Type::String),
                crate::lexer::TokenType::Character => Some(Type::Character),

                _ => None,
            },

            Property(_, _) => self
                .get_object(expr)
                .map(|obj| obj.typed.clone().unwrap_or(Type::Unknown)),

            _ => None,
        }
    }

    fn is_op_safe(&self, op: &crate::lexer::Token, t: &Type) -> (bool, Type) {
        use crate::lexer::TokenType::*;

        if *t == Type::Integer {
            match op.t {
                Plus | Minus | Multiply | Modulous => (true, Type::Integer),

                Divide | DivideEquals | Exponent | ExponentEquals => (true, Type::Float),

                EqualTo | NotEqualTo | GreaterThan | GreaterThanEqual | LessThan
                | LessThanEqual => (true, Type::Bool),

                _ => (false, Type::Unknown),
            }
        } else if *t == Type::Float {
            match op.t {
                Plus | Minus | Multiply | Divide | Exponent | Modulous => (true, Type::Float),

                Increment | Decrement => (true, Type::Float),

                EqualTo | NotEqualTo | GreaterThan | GreaterThanEqual | LessThan
                | LessThanEqual => (true, Type::Bool),

                _ => (false, Type::Unknown),
            }
        } else if *t == Type::Bool {
            match op.t {
                And | Or | Xor => (true, Type::Bool),

                EqualTo | NotEqualTo => (true, Type::Bool),

                Not => (true, Type::Bool),

                _ => (false, Type::Unknown),
            }
        } else if *t == Type::String {
            match op.t {
                Plus => (true, Type::String),
                EqualTo | NotEqualTo => (true, Type::Bool),

                _ => (false, Type::Unknown),
            }
        } else if let Type::Unverified(id) = t {
            match op.t {
                Plus | Minus | Multiply | Divide | Modulous | Exponent => {
                    (true, Type::Unverified(*id))
                }
                EqualTo | NotEqualTo | GreaterThan | GreaterThanEqual | LessThan
                | LessThanEqual | And | Or | Xor => (true, Type::Bool),
                _ => (false, Type::Unknown),
            }
        } else {
            (false, Type::Unknown)
        }
    }

    fn resolve_type(&self, t: &Type) -> Type {
        match t {
            Type::Unverified(id) => match self.subsitutions.get(id) {
                Some(t) => self.resolve_type(&t.clone()),
                None => Type::Unverified(*id),
            },

            Type::Array(inner) => Type::Array(Box::new(self.resolve_type(inner))),

            Type::Function(params, ret) => Type::Function(
                params.iter().map(|p| self.resolve_type(p)).collect(),
                Box::new(self.resolve_type(ret)),
            ),

            other => other.clone(),
        }
    }

    fn verify(&mut self, lhs: &Type, rhs: &Type) -> Result<Type, ()> {
        let lhs = self.resolve_type(lhs);
        let rhs = self.resolve_type(rhs);

        match (lhs, rhs) {
            (Type::Unverified(a), Type::Unverified(b)) if a == b => Ok(Type::Unverified(a)),

            (Type::Unverified(a), t) | (t, Type::Unverified(a)) => {
                self.subsitutions.insert(a, t.clone());
                Ok(t)
            }

            (Type::Array(a), Type::Array(b)) => Ok(Type::Array(Box::new(self.verify(&a, &b)?))),

            (a, b) if a == b => Ok(a),

            _ => Err(()),
        }
    }

    fn analyse_expression(
        &mut self,
        expr: &crate::parser::Expression,
        is_name: bool,
    ) -> TypedExpression {
        use crate::parser::ExpressionKind::*;

        let (typed_expr_kind, typed) = match &expr.k {
            Atom(a) => {
                let tt = match self.get_expression_type(expr) {
                    Some(t) => t,
                    None if !is_name => {
                        error!(
                            "Identifier is not declared or is not visible in this scope",
                            self.source_id,
                            expr.s,
                            expr.e,
                            "Check the spelling, declaration order, and whether the name is exported from its namespace."
                        );
                        return TypedExpression::err();
                    }
                    None => Type::Name, // is name
                };

                (TypedExpressionKind::Atom(a.clone()), tt)
            }

            Binary(lhs, op, rhs) => {
                let tlhs = self.analyse_expression(lhs, false);
                let trhs = self.analyse_expression(rhs, false);

                if self.verify(&tlhs.t, &trhs.t).is_err() {
                    error!(
                        "Binary operator operands have incompatible types",
                        self.source_id,
                        tlhs.s,
                        trhs.e,
                        format!(
                            "Left operand is {:?}; right operand is {:?}.",
                            tlhs.t, trhs.t
                        )
                        .as_str()
                    );
                    return TypedExpression::err();
                }

                let t = self.resolve_type(&tlhs.t);

                let (works, t) = self.is_op_safe(op, &t);
                if !works {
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
                let trhs = self.analyse_expression(rhs, false);
                let t = trhs.t.clone();

                let (works, t) = self.is_op_safe(op, &t);
                if !works {
                    error!(
                        "Operator Cannot Be Used On This Type",
                        self.source_id, op.s, trhs.e
                    );
                    return TypedExpression::err();
                }

                (TypedExpressionKind::Unary(op.clone(), Box::new(trhs)), t)
            }
            Array(values) => {
                if let Some((first_expr, rest)) = values.split_first() {
                    let first = self.analyse_expression(first_expr, false);
                    let t = first.t.clone();

                    let mut typed_values = Vec::with_capacity(values.len());
                    typed_values.push(first);

                    for value in rest {
                        let new = self.analyse_expression(value, false);

                        if self.verify(&new.t, &t).is_err() {
                            error!(
                                "Array element type does not match the other elements",
                                self.source_id,
                                value.s,
                                value.e,
                                format!(
                                    "This element is {:?}; the array element type is {:?}.",
                                    new.t, t
                                )
                                .as_str()
                            );
                            return TypedExpression::err();
                        }

                        typed_values.push(new);
                    }

                    (
                        TypedExpressionKind::Array(typed_values),
                        Type::Array(Box::new(t)),
                    )
                } else {
                    (
                        TypedExpressionKind::Array(Vec::new()),
                        Type::Array(Box::new(Type::Void)),
                    )
                }
            }

            Call(name, params) => {
                let ns = name.s;
                let ne = name.e;

                let Some(_) = self.get_object(name) else {
                    error!(
                        "No function with this name is visible here",
                        self.source_id,
                        ns,
                        ne,
                        "Check the function name and any namespace exports, and confirm the declaration is in scope."
                    );
                    return TypedExpression::err();
                };

                let tname = self.analyse_expression(name, false);

                let mut tparams = Vec::new();
                for param in params {
                    tparams.push(self.analyse_expression(param, false));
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
                            if self.verify(exp, &act.t).is_err() {
                                if let Type::Unverified(_) = exp {
                                    error!(
                                        "Incorrect Parameter Type",
                                        self.source_id,
                                        act.s,
                                        act.e,
                                        format!("is {:#?}", act.t).as_str()
                                    );
                                } else {
                                    error!(
                                        "Incorrect Parameter Type",
                                        self.source_id,
                                        act.s,
                                        act.e,
                                        format!("is {:#?}, should be {:#?}", act.t, exp).as_str()
                                    );
                                }
                            }
                        }

                        self.resolve_type(rett)
                    }

                    _ => {
                        error!(
                            "Value being called is not a function",
                            self.source_id,
                            ns,
                            ne,
                            "Call a function declaration or a value whose inferred type is a function."
                        );
                        return TypedExpression::err();
                    }
                };

                (TypedExpressionKind::Call(Box::new(tname), tparams), ret)
            }

            Index(lhs, loc) => {
                let tlhs = self.analyse_expression(lhs, false);
                let tloc = self.analyse_expression(loc, false);

                let data_t = match &tlhs.t {
                    Type::Array(item_t) => (**item_t).clone(),

                    _ => {
                        error!(
                            "Cannot index a value that is not an array",
                            self.source_id,
                            tlhs.s,
                            tlhs.e,
                            format!("The indexed expression has type {:?}.", tlhs.t).as_str()
                        );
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
                        error!(
                            "Property path does not resolve to a visible namespace member",
                            self.source_id,
                            expr.s,
                            expr.e,
                            "Check each namespace segment and export the member if it must be accessed from outside its namespace."
                        );
                        return TypedExpression::err();
                    }
                };

                let tlhs = self.analyse_expression(lhs, false);
                let trhs = self.analyse_expression(rhs, true);

                (
                    TypedExpressionKind::Property(Box::new(tlhs), Box::new(trhs)),
                    t,
                )
            }

            Debug(child) => {
                let tchild = self.analyse_expression(child, false);
                let ty = tchild.t.clone();

                (TypedExpressionKind::Debug(Box::new(tchild)), ty)
            }

            Error => ice!("Uncaught Parser Error Corrupted AST"),
        };

        TypedExpression::new(typed, typed_expr_kind, expr.s, expr.e)
    }

    fn analyse_statement(&mut self, statement: crate::parser::Statement) -> TypedStatement {
        use crate::parser::StatementKind as Sk;

        let typed_stmt_kind = match statement.k {
            Sk::Assignment(target, value) => {
                let ttarget = self.analyse_expression(&target, true);
                if !self.is_targetable(&ttarget) {
                    error!(
                        "Item Is Not Targetable",
                        self.source_id, ttarget.s, ttarget.e
                    )
                }

                let tvalue = self.analyse_expression(&value, false);

                let Some(obj) = self.get_object(&target) else {
                    error!(
                        "No Object Found With This Name",
                        self.source_id, ttarget.s, ttarget.e
                    );
                    return TypedStatement::err();
                };

                if !obj.mutable {
                    error!(
                        "Cannot Reassign An Immutable Object",
                        self.source_id, statement.s, statement.e, "Consider Making This Immutable"
                    )
                }

                let expected_type = match &obj.kind {
                    ObjectKind::Item(t) => Some(t.clone()),
                    ObjectKind::Function(r) => Some(r.clone()),
                    ObjectKind::Namespace(_) => None,
                };

                let obj_s = obj.s;
                let obj_e = obj.e;

                match &expected_type {
                    Some(expected) if self.verify(&tvalue.t, expected).is_ok() => {}
                    _ => {
                        error!("Assigned value does not match the declared item type", self.source_id, obj_s, obj_e,
                            format!("The assigned expression has type {:?}; the item was declared as {:?}.", tvalue.t, expected_type).as_str());
                    }
                }

                TypedStatementKind::Assignment(ttarget, tvalue)
            }

            Sk::Block(name, stmts, exported) => TypedStatementKind::Block(
                name.clone(),
                self.analyse_scope(stmts, name.clone(), exported, name.is_some(), false)
                    .0,
            ),

            Sk::Break => TypedStatementKind::Break,

            Sk::Continue => TypedStatementKind::Continue,

            Sk::Return(value) => {
                let tvalue = if let Some(v) = value {
                    let texpr = self.analyse_expression(&v, false);
                    Some(texpr)
                } else {
                    None
                };

                TypedStatementKind::Return(tvalue)
            }

            Sk::Function(name, params, body, exported) => {
                let bodys = body.s;
                let bodye = body.e;

                if self.is_name_keyword(&name) {
                    error!("Shadows Keyword", self.source_id, statement.s, statement.e)
                }

                let mut tparams = Vec::new();

                for param in params {
                    let Some(mut name) = self.flatten_expr(&param) else {
                        error!("Param Is Invalid Name", self.source_id, param.s, param.e);
                        return TypedStatement::err();
                    };

                    if name.len() != 1 {
                        error!(
                            "Params Must Be A Single Identifier",
                            self.source_id, param.s, param.e
                        );
                        return TypedStatement::err();
                    }

                    let name = std::mem::take(&mut name[0]);

                    if self.is_name_keyword(&name) {
                        error!("Shadows Keyword", self.source_id, param.s, param.e);
                    }

                    let id = self.next_sub_id;
                    self.next_sub_id += 1;

                    let obj = Object {
                        name: name.clone(),
                        kind: ObjectKind::Item(Type::Unverified(id)),
                        typed: Some(Type::Unverified(id)),
                        mutable: true,
                        exported: false,
                        usages: 0.into(),
                        s: param.s,
                        e: param.e,
                    };

                    self.queue.insert(name, obj);

                    let token = match &param.k {
                        crate::parser::ExpressionKind::Atom(token) => token.clone(),
                        _ => return TypedStatement::err(),
                    };

                    tparams.push(TypedExpression::new(
                        Type::Unverified(id),
                        TypedExpressionKind::Atom(token),
                        param.s,
                        param.e,
                    ));
                }

                let mut types = Vec::new();
                for tparam in &tparams {
                    types.push(tparam.t.clone());
                }

                let stmts = match body.k {
                    crate::parser::StatementKind::Block(_, stmts, _) => stmts,
                    _ => Vec::from([*body]),
                };

                let (tbody, ret) = self.analyse_scope(stmts, None, false, false, false);
                let ret = ret.unwrap_or(Type::Void);

                self.new_object(Object {
                    name: name.clone(),
                    kind: ObjectKind::Function(ret.clone()),
                    typed: Some(Type::Function(types, Box::new(ret.clone()))),
                    mutable: false,
                    exported,
                    usages: 0.into(),
                    s: bodys,
                    e: bodye,
                });

                TypedStatementKind::Function(name, tparams, tbody, ret)
            }

            Sk::VariableDeclaration(ref name, ref value, exported)
            | Sk::ConstantDeclaration(ref name, ref value, exported) => {
                let is_const = matches!(statement.k, Sk::ConstantDeclaration(..));
                let tname = self.analyse_expression(name, true);
                let tvalue = self.analyse_expression(value, false);

                let Some(mut flat_name) = self.flatten_expr(name) else {
                    error!("Name Is Invalid", self.source_id, name.s, name.e);
                    return TypedStatement::err();
                };
                let Some(last) = flat_name.pop() else {
                    ice!(
                        "flatten_expr returned an empty name path for a declaration; a valid declaration must contain at least one identifier."
                    );
                };

                if self.is_name_keyword(last.as_str()) {
                    error!("Shadows Keyword", self.source_id, name.s, name.e);
                }

                let Some(current_scope) = self.scopes.last_mut() else {
                    ice!(
                        "Analyser reached a declaration with no active scope; analyse_statement must only run inside analyse_scope."
                    );
                };
                let mut add_to = &mut current_scope.objects;

                for level in flat_name {
                    if !add_to.contains_key(&level) {
                        add_to.insert(
                            level.clone(),
                            Object {
                                name: level.clone(),
                                kind: ObjectKind::Namespace(HashMap::new()),
                                typed: None,
                                mutable: false,
                                exported: false,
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
                let texpr = self.analyse_expression(&expr, false);

                TypedStatementKind::Evaluation(texpr)
            }

            Sk::Loop(cond, stmt) => {
                let tcond = self.analyse_expression(&cond, false);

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
                    Some(self.analyse_expression(&index, true))
                } else {
                    None
                };

                let tcond = self.analyse_expression(&cond, false);
                let tstmt = self.analyse_statement(*stmt);

                if tcond.t != Type::Integer {
                    error!(
                        "Repeat Count Must Evaluate To Integer",
                        self.source_id, tcond.s, tcond.e
                    )
                }

                TypedStatementKind::Repeat(tcond, tindex, Box::new(tstmt))
            }

            Sk::If(cond, body, els) => {
                let tcond = self.analyse_expression(&cond, false);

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

            Sk::IncDec(target, if_inc) => {
                let ttarget = self.analyse_expression(&target, true);
                if !self.is_targetable(&ttarget) {
                    error!(
                        "Item Is Not Targetable",
                        self.source_id, ttarget.s, ttarget.e
                    )
                }

                let Some(obj) = self.get_object(&target) else {
                    error!(
                        "No Object Found With This Name",
                        self.source_id, ttarget.s, ttarget.e
                    );
                    return TypedStatement::err();
                };

                if !obj.mutable {
                    error!(
                        "Cannot Operate On An Immutable Object",
                        self.source_id, statement.s, statement.e, "Consider Making This Mutable"
                    )
                }

                let is_int = match obj.typed {
                    Some(Type::Integer) => true,
                    Some(Type::Float) => false,
                    Some(_) => {
                        error!(
                            "Cannot Increment Non-Number Objects",
                            self.source_id, obj.s, obj.e
                        );
                        return TypedStatement::err();
                    }
                    None => ice!("Cannot have a missing type and be mutable"),
                };

                TypedStatementKind::IncDec(ttarget, if_inc, is_int)
            }

            Sk::End | Sk::Error | Sk::None | Sk::Import(_, _) => unreachable!(),
        };

        TypedStatement::new(typed_stmt_kind, statement.s, statement.e)
    }

    fn analyse_scope(
        &mut self,
        stmts: Vec<crate::parser::Statement>,
        name: Option<String>,
        exported: bool,
        allow_exports: bool,
        is_global: bool,
    ) -> (Vec<TypedStatement>, Option<Type>) {
        let mut stmts_iter = stmts.into_iter();
        let Some(first) = stmts_iter.next() else {
            return (Vec::new(), None);
        };

        let amount_on_enter = self.scopes.len();
        self.enter_scope(name, exported, is_global);

        let mut result = Vec::with_capacity(stmts_iter.len() + 1);
        let mut ret_type = None;
        let mut last_span = (first.s, first.e);

        for stmt in std::iter::once(first).chain(stmts_iter) {
            let t = self.analyse_statement(stmt);
            last_span = (t.s, t.e);

            if let TypedStatementKind::Return(ref rs) = t.k {
                let actual = rs.as_ref().map_or(Type::Void, |x| x.t.clone());

                let worked = match ret_type {
                    Some(ref expected) => match self.verify(expected, &actual) {
                        Ok(t) => {
                            ret_type = Some(t);
                            true
                        }
                        Err(_) => false,
                    },

                    None => {
                        ret_type = Some(actual);
                        true
                    }
                };

                if !worked {
                    error!("Mismatched Return Types", self.source_id, t.s, t.e);
                }
            }

            result.push(t);
        }

        let (s, e) = last_span;
        self.exit_scope(s, e, allow_exports);
        if amount_on_enter != self.scopes.len() {
            error!("Scope Has Been Overtaken", self.source_id, s, e);
        }

        (result, ret_type)
    }

    fn analyse_program(&mut self, program: Program) -> TypedProgram {
        let (res, ret) =
            self.analyse_scope(program, Some("global".to_string()), false, false, true);
        if ret.is_some() {
            fatal!("Cannot Return From Program", source: self.source_id)
        }
        res
    }
}

pub fn analyse(program: Program, id: usize) -> (HashMap<usize, Type>, TypedProgram) {
    let mut analyser = Analyser::new(id);
    analyser.result = analyser.analyse_program(program);
    analyser.finish()
}
