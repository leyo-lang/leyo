use crate::error;
use crate::semantic::{Type, TypedExpression, TypedProgram, TypedStatement};
use crate::semantic::{TypedExpressionKind as Ek, TypedStatementKind as Sk};
use std::collections::HashMap;

fn resolve_type(t: &Type, substitutions: &HashMap<usize, Type>) -> Type {
    match t {
        Type::Unverified(id) => match substitutions.get(id) {
            Some(t) => resolve_type(t, substitutions),
            None => Type::Unverified(*id),
        },

        Type::Array(inner) => Type::Array(Box::new(resolve_type(inner, substitutions))),

        Type::Function(params, ret) => Type::Function(
            params
                .iter()
                .map(|p| resolve_type(p, substitutions))
                .collect(),
            Box::new(resolve_type(ret, substitutions)),
        ),

        other => other.clone(),
    }
}

fn concrete_type(
    t: &Type,
    substitutions: &HashMap<usize, Type>,
    source_id: usize,
    s: usize,
    e: usize,
) -> Type {
    match resolve_type(t, substitutions) {
        Type::Unverified(x) => {
            error!(
                "Unverifiable Type",
                source_id,
                s,
                e,
                "This type variable was never resolved from a function call; provide a call that constrains the parameter type."
            );
            Type::Unverified(x)
        }

        Type::Array(inner) => Type::Array(Box::new(concrete_type(
            &inner,
            substitutions,
            source_id,
            s,
            e,
        ))),

        Type::Function(params, ret) => Type::Function(
            params
                .iter()
                .map(|p| concrete_type(p, substitutions, source_id, s, e))
                .collect(),
            Box::new(concrete_type(&ret, substitutions, source_id, s, e)),
        ),

        t => t,
    }
}

fn concrete_expression(
    expr: &mut TypedExpression,
    substitutions: &HashMap<usize, Type>,
    source_id: usize,
) {
    expr.t = concrete_type(&expr.t, substitutions, source_id, expr.s, expr.e);

    match &mut expr.k {
        Ek::Binary(lhs, _, rhs) => {
            concrete_expression(lhs, substitutions, source_id);
            concrete_expression(rhs, substitutions, source_id);
        }

        Ek::Unary(_, rhs) => {
            concrete_expression(rhs, substitutions, source_id);
        }

        Ek::Array(values) => {
            for value in values {
                concrete_expression(value, substitutions, source_id);
            }
        }

        Ek::Call(name, params) => {
            concrete_expression(name, substitutions, source_id);

            for param in params {
                concrete_expression(param, substitutions, source_id);
            }
        }

        Ek::Index(lhs, index) | Ek::Property(lhs, index) => {
            concrete_expression(lhs, substitutions, source_id);
            concrete_expression(index, substitutions, source_id);
        }

        Ek::Debug(child) => {
            concrete_expression(child, substitutions, source_id);
        }

        Ek::Atom(_) | Ek::Error => {}
    }
}

fn concrete_statement(
    stmt: &mut TypedStatement,
    substitutions: &HashMap<usize, Type>,
    source_id: usize,
) {
    match &mut stmt.k {
        Sk::Block(_, stmts) => {
            for stmt in stmts {
                concrete_statement(stmt, substitutions, source_id);
            }
        }

        Sk::VariableDeclaration(name, value)
        | Sk::ConstantDeclaration(name, value)
        | Sk::Assignment(name, value) => {
            concrete_expression(name, substitutions, source_id);
            concrete_expression(value, substitutions, source_id);
        }

        Sk::Evaluation(expr) => {
            concrete_expression(expr, substitutions, source_id);
        }

        Sk::Loop(cond, body) => {
            concrete_expression(cond, substitutions, source_id);
            for stmt in body {
                concrete_statement(stmt, substitutions, source_id);
            }
        }

        Sk::If(cond, body, els) => {
            concrete_expression(cond, substitutions, source_id);
            for stmt in body {
                concrete_statement(stmt, substitutions, source_id);
            }

            if let Some(els) = els {
                for stmt in els {
                    concrete_statement(stmt, substitutions, source_id);
                }
            }
        }

        Sk::Repeat(cond, index, body) => {
            concrete_expression(cond, substitutions, source_id);

            if let Some(index) = index {
                concrete_expression(index, substitutions, source_id);
            }

            for stmt in body {
                concrete_statement(stmt, substitutions, source_id);
            }
        }

        Sk::Function(_, params, body, ret) => {
            *ret = concrete_type(ret, substitutions, source_id, stmt.s, stmt.e);

            for param in params {
                concrete_expression(param, substitutions, source_id);
            }

            for stmt in body {
                concrete_statement(stmt, substitutions, source_id);
            }
        }

        Sk::Return(expr) => {
            if let Some(expr) = expr {
                concrete_expression(expr, substitutions, source_id);
            }
        }

        Sk::IncDec(expr, _, _) => {
            concrete_expression(expr, substitutions, source_id);
        }

        Sk::Error | Sk::Break | Sk::Continue => {}
    }
}

fn concrete_block(
    stmts: &mut [TypedStatement],
    substitutions: &HashMap<usize, Type>,
    source_id: usize,
) {
    for stmt in stmts {
        concrete_statement(stmt, substitutions, source_id);
    }
}

pub fn concrete(
    mut semantic_result: TypedProgram,
    substitutions: HashMap<usize, Type>,
    source_id: usize,
) -> TypedProgram {
    for stmt in &mut semantic_result {
        concrete_statement(stmt, &substitutions, source_id);
    }

    semantic_result
}
