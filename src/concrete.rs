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

fn concrete_type(t: &Type, substitutions: &HashMap<usize, Type>) -> Type {
    match resolve_type(t, substitutions) {
        Type::Unverified(_) => Type::Unknown,

        Type::Array(inner) => Type::Array(Box::new(concrete_type(&inner, substitutions))),

        Type::Function(params, ret) => Type::Function(
            params
                .iter()
                .map(|p| concrete_type(p, substitutions))
                .collect(),
            Box::new(concrete_type(&ret, substitutions)),
        ),

        t => t,
    }
}

fn concrete_expression(expr: &mut TypedExpression, substitutions: &HashMap<usize, Type>) {
    expr.t = concrete_type(&expr.t, substitutions);

    match &mut expr.k {
        Ek::Binary(lhs, _, rhs) => {
            concrete_expression(lhs, substitutions);
            concrete_expression(rhs, substitutions);
        }

        Ek::Unary(_, rhs) => {
            concrete_expression(rhs, substitutions);
        }

        Ek::Array(values) => {
            for value in values {
                concrete_expression(value, substitutions);
            }
        }

        Ek::Call(name, params) => {
            concrete_expression(name, substitutions);

            for param in params {
                concrete_expression(param, substitutions);
            }
        }

        Ek::Index(lhs, index) | Ek::Property(lhs, index) | Ek::NamespaceProperty(lhs, index) => {
            concrete_expression(lhs, substitutions);
            concrete_expression(index, substitutions);
        }

        Ek::Atom(_) | Ek::Error => {}
    }
}

fn concrete_statement(stmt: &mut TypedStatement, substitutions: &HashMap<usize, Type>) {
    match &mut stmt.k {
        Sk::Block(_, stmts) => {
            for stmt in stmts {
                concrete_statement(stmt, substitutions);
            }
        }

        Sk::VariableDeclaration(name, value)
        | Sk::ConstantDeclaration(name, value)
        | Sk::Assignment(name, value) => {
            concrete_expression(name, substitutions);
            concrete_expression(value, substitutions);
        }

        Sk::Evaluation(expr) => {
            concrete_expression(expr, substitutions);
        }

        Sk::Loop(cond, body) => {
            concrete_expression(cond, substitutions);
            concrete_statement(body, substitutions);
        }

        Sk::If(cond, body, els) => {
            concrete_expression(cond, substitutions);
            concrete_statement(body, substitutions);

            if let Some(els) = els {
                concrete_statement(els, substitutions);
            }
        }

        Sk::Repeat(cond, index, body) => {
            concrete_expression(cond, substitutions);

            if let Some(index) = index {
                concrete_expression(index, substitutions);
            }

            concrete_statement(body, substitutions);
        }

        Sk::Function(_, params, body, ret) => {
            *ret = concrete_type(ret, substitutions);

            for param in params {
                concrete_expression(param, substitutions);
            }

            for stmt in body {
                concrete_statement(stmt, substitutions);
            }
        }

        Sk::Return(expr) => {
            if let Some(expr) = expr {
                concrete_expression(expr, substitutions);
            }
        }

        Sk::Error | Sk::Break | Sk::Continue => {}
    }
}

pub fn concrete(
    mut semantic_result: TypedProgram,
    substitutions: HashMap<usize, Type>,
) -> TypedProgram {
    for stmt in &mut semantic_result {
        concrete_statement(stmt, &substitutions);
    }

    semantic_result
}
