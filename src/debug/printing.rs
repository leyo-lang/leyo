use crate::warn;
use std::{fmt::Write, time::Duration};

pub struct DisplayDuration(pub Duration);
impl std::fmt::Display for DisplayDuration {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let d = self.0;

        let secs = d.as_secs();
        let millis = d.subsec_millis();

        if secs >= 3600 {
            write!(f, "{}h {}m {}s", secs / 3600, (secs % 3600) / 60, secs % 60)
        } else if secs >= 60 {
            write!(f, "{}m {}.{:03}s", secs / 60, secs % 60, millis)
        } else if secs > 0 {
            write!(f, "{:.2}s", d.as_secs_f64())
        } else if d.as_millis() > 0 {
            write!(f, "{:.1}ms", d.as_secs_f64() * 1000.0)
        } else if d.as_micros() > 0 {
            write!(f, "{}µs", d.as_micros())
        } else {
            write!(f, "{}ns", d.as_nanos())
        }
    }
}

pub fn print_lexer_result(result: &crate::lexer::LexerResult) -> String {
    let mut output = String::new();
    for (i, token) in result.iter().enumerate() {
        let e = writeln!(
            output,
            "{:<10} {:<20} {:<20?}",
            i,
            format!("{:?}", token.t),
            token.v,
        );

        if e.is_err() {
            warn!(
                "Could not write formatted debug output to the in-memory buffer; the output may be incomplete."
            )
        }
    }
    output
}

fn ast_pretty_expression(
    expr: &crate::parser::ExpressionKind,
    prefix: &str,
    is_last: bool,
    label: &str,
    output: &mut String,
) {
    let branch = if is_last { "└── " } else { "├── " };
    let _ = writeln!(output, "{}{}{}", prefix, branch, label);

    let child_prefix = format!("{}{}", prefix, if is_last { "    " } else { "│   " });

    match expr {
        crate::parser::ExpressionKind::Error => {
            let _ = writeln!(output, "{}└── Error", child_prefix);
        }

        crate::parser::ExpressionKind::Atom(token) => {
            let _ = writeln!(output, "{}└── {:?}: {:?}", child_prefix, token.t, token.v);
        }

        crate::parser::ExpressionKind::Array(array) => {
            let _ = writeln!(output, "{}└── Array", child_prefix);

            let array_prefix = format!("{}    ", child_prefix);

            for (i, element) in array.iter().enumerate() {
                let is_last_element = i == array.len() - 1;

                ast_pretty_expression(
                    &element.k,
                    &array_prefix,
                    is_last_element,
                    &format!("Element {}", i),
                    output,
                );
            }
        }

        crate::parser::ExpressionKind::Binary(lhs, op, rhs) => {
            ast_pretty_expression(&lhs.k, &child_prefix, false, "Left", output);

            let _ = writeln!(output, "{}├── Operator: {:?}", child_prefix, op.v);

            ast_pretty_expression(&rhs.k, &child_prefix, true, "Right", output);
        }

        crate::parser::ExpressionKind::Unary(op, rhs) => {
            let _ = writeln!(output, "{}├── Operator: {:?}", child_prefix, op.v);

            ast_pretty_expression(&rhs.k, &child_prefix, true, "Right", output);
        }

        crate::parser::ExpressionKind::Call(target, params) => {
            ast_pretty_expression(
                &target.k,
                &child_prefix,
                params.is_empty(),
                "Callee",
                output,
            );

            for (i, param) in params.iter().enumerate() {
                ast_pretty_expression(
                    &param.k,
                    &child_prefix,
                    i == params.len() - 1,
                    &format!("Param {i}").to_string(),
                    output,
                );
            }
        }

        crate::parser::ExpressionKind::Property(object, property) => {
            ast_pretty_expression(&object.k, &child_prefix, false, "Object", output);

            ast_pretty_expression(&property.k, &child_prefix, true, "Property", output);
        }

        crate::parser::ExpressionKind::Index(target, index) => {
            ast_pretty_expression(&target.k, &child_prefix, false, "Item", output);

            ast_pretty_expression(&index.k, &child_prefix, true, "Index", output);
        }

        crate::parser::ExpressionKind::Debug(expr) => {
            ast_pretty_expression(&expr.k, &child_prefix, true, "Expression", output);
        }
    }
}

fn ast_pretty_statement(
    stmt: &crate::parser::StatementKind,
    prefix: &str,
    is_last: bool,
    output: &mut String,
) {
    let branch = if is_last { "└── " } else { "├── " };

    let label = match stmt {
        crate::parser::StatementKind::None => "None".to_string(),
        crate::parser::StatementKind::End => "End".to_string(),
        crate::parser::StatementKind::Error => "Error".to_string(),
        crate::parser::StatementKind::Block(n, _) => n
            .as_ref()
            .map(|name| format!("Namespace: {name}"))
            .unwrap_or_else(|| "Block".to_string()),
        crate::parser::StatementKind::Loop(_, _) => "Loop".to_string(),
        crate::parser::StatementKind::If(_, _, _) => "If".to_string(),
        crate::parser::StatementKind::Repeat(_, _, _) => "Repeat".to_string(),
        crate::parser::StatementKind::VariableDeclaration(_, _) => {
            "VariableDeclaration".to_string()
        }
        crate::parser::StatementKind::ConstantDeclaration(_, _) => {
            "ConstantDeclaration".to_string()
        }
        crate::parser::StatementKind::Assignment(_, _) => "Assignment".to_string(),
        crate::parser::StatementKind::Evaluation(_) => "Expression".to_string(),
        crate::parser::StatementKind::Break => "Break".to_string(),
        crate::parser::StatementKind::Continue => "Continue".to_string(),
        crate::parser::StatementKind::Function(name, _, _) => {
            format!("Function: {name}")
        }
        crate::parser::StatementKind::Return(_) => "Return".to_string(),
        crate::parser::StatementKind::Import(_, _) => "Import".to_string(),
        crate::parser::StatementKind::IncDec(_, true) => "Increment".to_string(),
        crate::parser::StatementKind::IncDec(_, false) => "Decrement".to_string(),
        crate::parser::StatementKind::Export(_) => "Export".to_string(),
    };

    let _ = writeln!(output, "{prefix}{branch}{label}");

    let child_prefix = format!("{}{}", prefix, if is_last { "    " } else { "│   " });

    match stmt {
        crate::parser::StatementKind::Evaluation(expr) => {
            ast_pretty_expression(&expr.k, &child_prefix, true, "Value", output);
        }

        crate::parser::StatementKind::VariableDeclaration(target, expr)
        | crate::parser::StatementKind::ConstantDeclaration(target, expr)
        | crate::parser::StatementKind::Assignment(target, expr) => {
            ast_pretty_expression(&target.k, &child_prefix, false, "Target", output);
            ast_pretty_expression(&expr.k, &child_prefix, true, "Value", output);
        }

        crate::parser::StatementKind::Block(_, statements) => {
            for (i, stmt) in statements.iter().enumerate() {
                ast_pretty_statement(&stmt.k, &child_prefix, i == statements.len() - 1, output);
            }
        }

        crate::parser::StatementKind::Loop(cond, stmt) => {
            ast_pretty_expression(&cond.k, &child_prefix, false, "Condition", output);
            ast_pretty_block(stmt, &child_prefix, true, "Body", output);
        }

        crate::parser::StatementKind::If(cond, stmt, els) => {
            ast_pretty_expression(&cond.k, &child_prefix, false, "Condition", output);

            ast_pretty_block(stmt, &child_prefix, els.is_none(), "Then", output);

            if let Some(el) = els {
                ast_pretty_block(el, &child_prefix, true, "Else", output);
            }
        }

        crate::parser::StatementKind::Repeat(cond, target, stmt) => {
            let has_target = target.is_some();

            ast_pretty_expression(&cond.k, &child_prefix, !has_target, "Count", output);

            if let Some(target) = target {
                ast_pretty_expression(&target.k, &child_prefix, false, "Target", output);
            }

            ast_pretty_block(stmt, &child_prefix, true, "Body", output);
        }

        crate::parser::StatementKind::Function(_, params, body) => {
            for (i, param) in params.iter().enumerate() {
                ast_pretty_expression(
                    &param.k,
                    &child_prefix,
                    false,
                    &format!("Param {i}"),
                    output,
                );
            }

            ast_pretty_block(body, &child_prefix, true, "Body", output);
        }

        crate::parser::StatementKind::Return(Some(value)) => {
            ast_pretty_expression(&value.k, &child_prefix, true, "Value", output);
        }

        crate::parser::StatementKind::Import(name, oas) => {
            ast_pretty_expression(&name.k, &child_prefix, oas.is_none(), "Path", output);

            if let Some(a) = oas {
                ast_pretty_expression(&a.k, &child_prefix, true, "As", output);
            }
        }

        _ => {}
    }
}

fn ast_pretty_block(
    program: &crate::parser::Program,
    prefix: &str,
    is_last: bool,
    label: &str,
    output: &mut String,
) {
    let branch = if is_last { "└── " } else { "├── " };

    let _ = writeln!(output, "{prefix}{branch}{label}");

    let child_prefix = format!("{}{}", prefix, if is_last { "    " } else { "│   " });

    for (i, stmt) in program.iter().enumerate() {
        ast_pretty_statement(&stmt.k, &child_prefix, i == program.len() - 1, output);
    }
}

pub fn ast_pretty_print(program: &crate::parser::Program) -> String {
    let mut out = String::new();

    let _ = writeln!(out, "Program");

    for (i, stmt) in program.iter().enumerate() {
        ast_pretty_statement(&stmt.k, "", i == program.len() - 1, &mut out);
    }

    out
}

fn type_pretty(ty: &crate::semantic::Type) -> String {
    match ty {
        crate::semantic::Type::Integer => "integer".to_string(),
        crate::semantic::Type::Float => "float".to_string(),
        crate::semantic::Type::Bool => "bool".to_string(),
        crate::semantic::Type::String => "string".to_string(),
        crate::semantic::Type::Character => "character".to_string(),
        crate::semantic::Type::Void => "void".to_string(),
        crate::semantic::Type::Name => "name".to_string(),
        crate::semantic::Type::Unknown => "unknown".to_string(),
        crate::semantic::Type::Unverified(x) => format!("unverified {x}"),
        crate::semantic::Type::Array(inner) => format!("[{}]", type_pretty(inner)),
        crate::semantic::Type::Function(params, result) => {
            let params = params
                .iter()
                .map(type_pretty)
                .collect::<Vec<_>>()
                .join(", ");

            format!("fn({}) -> {}", params, type_pretty(result))
        }
    }
}

fn typed_ast_branch(prefix: &str, is_last: bool) -> String {
    format!("{}{}", prefix, if is_last { "└── " } else { "├── " })
}

fn typed_ast_child_prefix(prefix: &str, is_last: bool) -> String {
    format!("{}{}", prefix, if is_last { "    " } else { "│   " })
}

fn typed_ast_pretty_leaf(prefix: &str, is_last: bool, label: &str, output: &mut String) {
    let _ = writeln!(
        output,
        "{}{}{}",
        prefix,
        if is_last { "└── " } else { "├── " },
        label
    );
}

fn typed_ast_pretty_expression(
    expr: &crate::semantic::TypedExpression,
    prefix: &str,
    is_last: bool,
    label: &str,
    output: &mut String,
) {
    let _ = writeln!(
        output,
        "{}{}{}",
        prefix,
        typed_ast_branch(prefix, is_last)
            .strip_prefix(prefix)
            .unwrap(),
        label
    );

    let child_prefix = typed_ast_child_prefix(prefix, is_last);

    match &expr.k {
        crate::semantic::TypedExpressionKind::Error => {
            typed_ast_pretty_leaf(&child_prefix, true, "Error", output);
        }

        crate::semantic::TypedExpressionKind::Atom(token) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                true,
                &format!("{:?}: {:?} : {}", token.t, token.v, type_pretty(&expr.t)),
                output,
            );
        }

        crate::semantic::TypedExpressionKind::Binary(lhs, op, rhs) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                false,
                &format!("Operator: {:?} : {}", op.v, type_pretty(&expr.t)),
                output,
            );

            typed_ast_pretty_expression(lhs, &child_prefix, false, "Left", output);
            typed_ast_pretty_expression(rhs, &child_prefix, true, "Right", output);
        }

        crate::semantic::TypedExpressionKind::Unary(op, rhs) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                false,
                &format!("Operator: {:?} : {}", op.v, type_pretty(&expr.t)),
                output,
            );

            typed_ast_pretty_expression(rhs, &child_prefix, true, "Right", output);
        }

        crate::semantic::TypedExpressionKind::Array(elements) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                elements.is_empty(),
                &format!("Type: {}", type_pretty(&expr.t)),
                output,
            );

            for (i, element) in elements.iter().enumerate() {
                typed_ast_pretty_expression(
                    element,
                    &child_prefix,
                    i == elements.len() - 1,
                    &format!("Element {i}"),
                    output,
                );
            }
        }

        crate::semantic::TypedExpressionKind::Call(target, params) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                false,
                &format!("Return type: {}", type_pretty(&expr.t)),
                output,
            );

            typed_ast_pretty_expression(target, &child_prefix, params.is_empty(), "Callee", output);

            for (i, param) in params.iter().enumerate() {
                typed_ast_pretty_expression(
                    param,
                    &child_prefix,
                    i == params.len() - 1,
                    &format!("Param {i}"),
                    output,
                );
            }
        }

        crate::semantic::TypedExpressionKind::Index(target, index) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                false,
                &format!("Type: {}", type_pretty(&expr.t)),
                output,
            );

            typed_ast_pretty_expression(target, &child_prefix, false, "Target", output);
            typed_ast_pretty_expression(index, &child_prefix, true, "Index", output);
        }

        crate::semantic::TypedExpressionKind::Property(object, property) => {
            typed_ast_pretty_leaf(
                &child_prefix,
                false,
                &format!("Type: {}", type_pretty(&expr.t)),
                output,
            );

            typed_ast_pretty_expression(object, &child_prefix, false, "Object", output);
            typed_ast_pretty_expression(property, &child_prefix, true, "Property", output);
        }

        crate::semantic::TypedExpressionKind::Debug(inner) => {
            typed_ast_pretty_expression(inner, &child_prefix, true, "Expression", output);
        }
    }
}

fn typed_ast_pretty_block(
    statements: &[crate::semantic::TypedStatement],
    prefix: &str,
    is_last: bool,
    label: &str,
    output: &mut String,
) {
    let _ = writeln!(
        output,
        "{}{}{}",
        prefix,
        if is_last { "└── " } else { "├── " },
        label
    );

    let child_prefix = typed_ast_child_prefix(prefix, is_last);

    for (i, stmt) in statements.iter().enumerate() {
        typed_ast_pretty_statement(stmt, &child_prefix, i == statements.len() - 1, output);
    }
}

fn typed_ast_pretty_statement(
    stmt: &crate::semantic::TypedStatement,
    prefix: &str,
    is_last: bool,
    output: &mut String,
) {
    use crate::semantic::TypedStatementKind as S;

    let label = match &stmt.k {
        S::Error => "Error".to_string(),

        S::Block(name, _) => name
            .as_ref()
            .map(|name| format!("Namespace: {name}"))
            .unwrap_or_else(|| "Block".to_string()),

        S::VariableDeclaration(_, _) => "VariableDeclaration".to_string(),
        S::ConstantDeclaration(_, _) => "ConstantDeclaration".to_string(),
        S::Assignment(_, _) => "Assignment".to_string(),
        S::Evaluation(_) => "Expression".to_string(),
        S::Loop(_, _) => "Loop".to_string(),
        S::If(_, _, _) => "If".to_string(),
        S::Repeat(_, _, _) => "Repeat".to_string(),
        S::Break => "Break".to_string(),
        S::Continue => "Continue".to_string(),

        S::Function(name, _, _, ty) => {
            format!("Function: {name} -> {}", type_pretty(ty))
        }

        S::Return(_) => "Return".to_string(),

        S::IncDec(_, true, is_int) => {
            format!("Increment ({})", if *is_int { "int" } else { "float" })
        }

        S::IncDec(_, false, is_int) => {
            format!("Decrement ({})", if *is_int { "int" } else { "float" })
        }
    };

    let _ = writeln!(
        output,
        "{}{}{}",
        prefix,
        if is_last { "└── " } else { "├── " },
        label
    );

    let child_prefix = typed_ast_child_prefix(prefix, is_last);

    match &stmt.k {
        S::Evaluation(expr) => {
            typed_ast_pretty_expression(expr, &child_prefix, true, "Value", output);
        }

        S::VariableDeclaration(target, expr)
        | S::ConstantDeclaration(target, expr)
        | S::Assignment(target, expr) => {
            typed_ast_pretty_expression(target, &child_prefix, false, "Target", output);
            typed_ast_pretty_expression(expr, &child_prefix, true, "Value", output);
        }

        S::Block(_, statements) => {
            for (i, stmt) in statements.iter().enumerate() {
                typed_ast_pretty_statement(stmt, &child_prefix, i == statements.len() - 1, output);
            }
        }

        S::Loop(cond, body) => {
            typed_ast_pretty_expression(cond, &child_prefix, false, "Condition", output);
            typed_ast_pretty_block(body, &child_prefix, true, "Body", output);
        }

        S::If(cond, body, els) => {
            typed_ast_pretty_expression(cond, &child_prefix, false, "Condition", output);

            typed_ast_pretty_block(body, &child_prefix, els.is_none(), "Then", output);

            if let Some(els) = els {
                typed_ast_pretty_block(els, &child_prefix, true, "Else", output);
            }
        }

        S::Repeat(count, target, body) => {
            let has_target = target.is_some();

            typed_ast_pretty_expression(count, &child_prefix, !has_target, "Count", output);

            if let Some(target) = target {
                typed_ast_pretty_expression(target, &child_prefix, false, "Target", output);
            }

            typed_ast_pretty_block(body, &child_prefix, true, "Body", output);
        }

        S::Function(_, params, body, _) => {
            let has_body = true;

            for (i, param) in params.iter().enumerate() {
                typed_ast_pretty_expression(
                    param,
                    &child_prefix,
                    i == params.len() - 1 && !has_body,
                    &format!("Param {i}"),
                    output,
                );
            }

            typed_ast_pretty_block(body, &child_prefix, true, "Body", output);
        }

        S::Return(Some(value)) => {
            typed_ast_pretty_expression(value, &child_prefix, true, "Value", output);
        }

        S::IncDec(target, _, _) => {
            typed_ast_pretty_expression(target, &child_prefix, true, "Target", output);
        }

        _ => {}
    }
}

pub fn typed_ast_pretty_print(program: &crate::semantic::TypedProgram) -> String {
    let mut output = String::from("TypedProgram\n");

    for (i, stmt) in program.iter().enumerate() {
        typed_ast_pretty_statement(stmt, "", i == program.len() - 1, &mut output);
    }

    output
}
fn print_ir_consts(output: &mut String, consts: &[crate::ir::Value]) {
    let _ = writeln!(output, "Constants: ");

    for c in consts {
        let _ = writeln!(output, "  {:?}", c);
    }

    let _ = writeln!(output);
}

fn print_ir_instruction(output: &mut String, inst: &crate::ir::Instruction) {
    use crate::ir::{InstructionType::*, Location};
    use std::fmt::Write;

    macro_rules! out {
        ($($arg:tt)*) => {
            let _ = write!(output, $($arg)*);
        };
    }

    macro_rules! line {
        ($($arg:tt)*) => {{
            let _ = writeln!(output, $($arg)*);
        }};
    }

    fn loc(loc: &Location) -> String {
        match loc {
            Location::Variable(id) => format!("v{}", id.0),
            Location::Constant(id) => format!("c{}", id.0),
            Location::Temporary(id) => format!("t{}", id.0),
            Location::Error => "err".to_string(),
        }
    }

    match &inst.k {
        Add(d, a, b) => line!("{} = add {}, {}", loc(d), loc(a), loc(b)),
        Sub(d, a, b) => line!("{} = sub {}, {}", loc(d), loc(a), loc(b)),
        Mul(d, a, b) => line!("{} = mul {}, {}", loc(d), loc(a), loc(b)),
        Div(d, a, b) => line!("{} = div {}, {}", loc(d), loc(a), loc(b)),
        Exp(d, a, b) => line!("{} = exp {}, {}", loc(d), loc(a), loc(b)),
        Mod(d, a, b) => line!("{} = mod {}, {}", loc(d), loc(a), loc(b)),

        Gt(d, a, b) => line!("{} = gt {}, {}", loc(d), loc(a), loc(b)),
        Lt(d, a, b) => line!("{} = lt {}, {}", loc(d), loc(a), loc(b)),
        Gte(d, a, b) => line!("{} = gte {}, {}", loc(d), loc(a), loc(b)),
        Lte(d, a, b) => line!("{} = lte {}, {}", loc(d), loc(a), loc(b)),
        Eq(d, a, b) => line!("{} = eq {}, {}", loc(d), loc(a), loc(b)),
        Neq(d, a, b) => line!("{} = neq {}, {}", loc(d), loc(a), loc(b)),
        And(d, a, b) => line!("{} = and {}, {}", loc(d), loc(a), loc(b)),
        Or(d, a, b) => line!("{} = or {}, {}", loc(d), loc(a), loc(b)),
        Xor(d, a, b) => line!("{} = xor {}, {}", loc(d), loc(a), loc(b)),

        Neg(d, a) => line!("{} = neg {}", loc(d), loc(a)),
        Not(d, a) => line!("{} = not {}", loc(d), loc(a)),

        Store(d, a) => line!("store {}, {}", loc(d), loc(a)),

        JumpReturn(b) => line!("jump_return b{}", b.0),

        Call(d, f, args) => {
            out!("{} = call {}(", loc(d), loc(f));

            for (i, arg) in args.iter().enumerate() {
                if i != 0 {
                    out!(", ");
                }
                out!("{}", loc(arg));
            }

            line!(")");
        }

        LoadFunction(d, f) => line!("{} = load_function f{}", loc(d), f.0),

        NewArray(d, elements) => {
            out!("{} = new_array [", loc(d));

            for (i, element) in elements.iter().enumerate() {
                if i != 0 {
                    out!(", ");
                }
                out!("{}", loc(element));
            }

            line!("]");
        }

        SetIndex(a, i, v) => {
            line!("set_index {}, {}, {}", loc(a), loc(i), loc(v))
        }

        GetIndex(d, a, i) => {
            line!("{} = get_index {}, {}", loc(d), loc(a), loc(i))
        }

        SetProperty(o, p, v) => {
            line!("set_property {}.{} = {}", loc(o), p, loc(v))
        }

        GetProperty(d, o, p) => {
            line!("{} = get_property {}.{}", loc(d), loc(o), p)
        }

        DebugInfo(l) => {
            line!("debug {}", loc(l))
        }
    }
}

fn print_ir_terminator(output: &mut String, terminator: &crate::ir::Terminator) {
    use crate::ir::{Location, Terminator};
    let loc = |loc: &Location| match loc {
        Location::Variable(id) => format!("v{}", id.0),
        Location::Constant(id) => format!("c{}", id.0),
        Location::Temporary(id) => format!("t{}", id.0),
        Location::Error => "err".to_string(),
    };
    match terminator {
        Terminator::Jump(b) => writeln!(output, "jump b{}", b.0),
        Terminator::JumpIf(t, e, c) => writeln!(output, "jump_if {}, b{}, b{}", loc(c), t.0, e.0),
        Terminator::Return(Some(v)) => writeln!(output, "return {}", loc(v)),
        Terminator::Return(None) => writeln!(output, "return"),
        Terminator::Fallen => writeln!(output, "fallen"),
    }
    .ok();
}

pub fn print_ir(ir: &crate::ir::InstructionSet) -> String {
    use std::fmt::Write;

    let mut output = String::from("IR:\n\n");

    print_ir_consts(&mut output, &ir.constants);

    for (id, inst_block) in ir.instructions.iter().enumerate() {
        let _ = writeln!(output, "b{}:", id);

        for inst in &inst_block.instructions {
            let mut instruction = String::new();
            print_ir_instruction(&mut instruction, inst);

            for line in instruction.lines() {
                let _ = writeln!(output, "  {}", line);
            }
        }

        {
            let mut instruction = String::new();
            print_ir_terminator(&mut instruction, &inst_block.terminator);

            for line in instruction.lines() {
                let _ = writeln!(output, "  {}", line);
            }
        }

        let _ = writeln!(output);
    }

    output
}
