use crate::{error, ice};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct FunctionId(pub usize);

#[derive(Clone, Copy)]
pub struct BlockId(pub usize);

#[derive(Clone, Copy, Debug)]
pub struct NamespaceId(pub usize);

#[derive(Clone, Copy)]
pub struct VariableId(pub usize);

#[derive(Clone, Copy)]
pub struct TemporaryId(pub usize);

#[derive(Clone, Copy)]
pub struct ConstantId(pub usize);

#[derive(Debug)]
pub enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Character(char),
    Bool(bool),
    Void,
    Function(FunctionId),
}

#[derive(Clone, Copy)]
pub enum Registered {
    Constant(ConstantId),
    Variable(VariableId),
    Block(BlockId),
    Function(FunctionId),
}

#[derive(Clone, Copy)]
pub enum Location {
    Error,
    Variable(VariableId),
    Constant(ConstantId),
    Temporary(TemporaryId),
    //Block(usize),
}

struct LoopContext {
    condition: BlockId,
    exit: BlockId,
}

pub struct Function {
    entry: BlockId,
    params: usize,
}

pub enum InstructionType {
    Add(Location, Location, Location), // dest, lhs, rhs
    Sub(Location, Location, Location), // dest, lhs, rhs
    Mul(Location, Location, Location), // dest, lhs, rhs
    Div(Location, Location, Location), // dest, lhs, rhs
    Exp(Location, Location, Location), // dest, lhs, rhs
    Mod(Location, Location, Location), // dest, lhs, rhs
    Gt(Location, Location, Location),  // dest, lhs, rhs
    Lt(Location, Location, Location),  // dest, lhs, rhs
    Gte(Location, Location, Location), // dest, lhs, rhs
    Lte(Location, Location, Location), // dest, lhs, rhs
    Eq(Location, Location, Location),  // dest, lhs, rhs
    Neq(Location, Location, Location), // dest, lhs, rhs
    And(Location, Location, Location), // dest, lhs, rhs
    Or(Location, Location, Location),  // dest, lhs, rhs
    Xor(Location, Location, Location), // dest, lhs, rhs

    Neg(Location, Location), // dest, rhs
    Not(Location, Location), // dest, rhs

    Store(Location, Location), // store value in register

    JumpReturn(BlockId),       // call a block, then return here

    Call(Location, Location, Vec<Location>), // dest, block, params
    LoadFunction(Location, FunctionId),      // dest, func-id

    NewArray(Location, Vec<Location>),      // dest, elements
    SetIndex(Location, Location, Location), // array, index, value
    GetIndex(Location, Location, Location), // dest, array, index

    SetProperty(Location, String, Location), // item, property, value
    GetProperty(Location, Location, String), // dest, item, property

    DebugInfo(Location),
}

pub enum Terminator {
    Jump(BlockId),
    JumpIf(BlockId, BlockId, Location),
    Return(Option<Location>),
    Fallen,
}

enum Lowered {
    Instruction(InstructionType),
    Terminator(Terminator),
}

pub struct Instruction {
    pub k: InstructionType,
    pub s: usize,
    pub e: usize,
}

pub struct InstructionBlock {
    pub instructions: Vec<Instruction>,
    pub terminator: Terminator,
}

pub struct InstructionSet {
    pub instructions: Vec<InstructionBlock>,
    pub constants: Vec<Value>,
    pub functions: Vec<Function>,
}

struct Lowerer {
    source_id: usize,
    result: Vec<InstructionBlock>,
    current: Vec<Instruction>,
    current_terminator: Option<Terminator>,
    constants: Vec<Value>,
    registry: HashMap<String, Registered>,
    variables: usize,
    temporaries: usize,
    loops: LoopContext,
    functions: Vec<Function>,
    current_namespace: Option<String>,
}

impl Lowerer {
    fn new(id: usize) -> Self {
        Lowerer {
            source_id: id,
            result: Vec::new(),
            current: Vec::new(),
            current_terminator: None,
            constants: Vec::new(),
            registry: HashMap::new(),
            variables: 0,
            temporaries: 0,
            loops: LoopContext {
                condition: BlockId(0),
                exit: BlockId(0),
            },
            functions: Vec::new(),
            current_namespace: None,
        }
    }

    fn finish(self) -> InstructionSet {
        InstructionSet {
            instructions: self.result,
            constants: self.constants,
            functions: self.functions,
        }
    }

    fn emit(&mut self, inst: InstructionType, s: usize, e: usize) {
        self.current.push(Instruction { k: inst, s, e });
    }

    fn terminate(&mut self, terminator: Terminator) {
        if self.current_terminator.is_some() {
            ice!("IR block already has a terminator");
        }
        self.current_terminator = Some(terminator);
    }

    fn take_block(&mut self) -> InstructionBlock {
        InstructionBlock {
            instructions: std::mem::take(&mut self.current),
            terminator: self.current_terminator.take().unwrap_or(Terminator::Fallen),
        }
    }

    fn symbol_name(&self, name: &str) -> String {
        match &self.current_namespace {
            Some(ns) => format!("{ns}.{name}"),
            None => name.to_string(),
        }
    }

    //fn resolve_namespace_member(&self, namespace: &str, member: &str) -> Option<Registered> {
    //    let name = format!("{namespace}.{member}");
    //    self.registry.get(&name).copied()
    //}

    fn register_const(&mut self, value: Value) -> ConstantId {
        let cid = ConstantId(self.constants.len());
        self.constants.push(value);
        cid
    }

    fn register_variable(&mut self, name: String) -> VariableId {
        let name = self.symbol_name(&name);

        let id = VariableId(self.variables);
        self.variables += 1;

        self.registry.insert(name, Registered::Variable(id));

        id
    }

    fn shadow_variable(&mut self, name: String) -> VariableId {
        let name = self.symbol_name(&name);

        let id = VariableId(self.variables);
        self.variables += 1;

        self.registry.insert(name, Registered::Variable(id));

        id
    }

    fn register_temporary(&mut self) -> Location {
        let id = TemporaryId(self.temporaries);
        self.temporaries += 1;

        Location::Temporary(id)
    }

    fn register_block(&mut self, name: String, loc: BlockId) {
        let name = self.symbol_name(&name);
        self.registry.insert(name, Registered::Block(loc));
    }

    fn register_function(&mut self, name: String, id: FunctionId) {
        let name = self.symbol_name(&name);
        self.registry.insert(name, Registered::Function(id));
    }

    fn flatten_typed_property(expr: &crate::semantic::TypedExpression) -> Option<Vec<String>> {
        use crate::semantic::TypedExpressionKind::*;

        match &expr.k {
            Atom(token) if token.t == crate::lexer::TokenType::Identifier => {
                Some(vec![token.v.clone()])
            }

            Property(lhs, rhs) => {
                let mut path = Self::flatten_typed_property(lhs)?;

                let Atom(token) = &rhs.k else {
                    return None;
                };

                path.push(token.v.clone());

                Some(path)
            }

            _ => None,
        }
    }

    fn lower_expression(&mut self, expr: crate::semantic::TypedExpression) -> Location {
        use crate::semantic::TypedExpressionKind::*;

        match expr.k {
            Atom(token) => {
                use crate::lexer::TokenType::*;

                match token.t {
                    Integer => {
                        let Ok(as_int) = token.v.parse() else {
                            ice!(
                                "Integer token could not be parsed during IR lowering; the lexer or semantic analyser passed a malformed integer literal."
                            )
                        };

                        Location::Constant(self.register_const(Value::Integer(as_int)))
                    }

                    String => Location::Constant(self.register_const(Value::String(token.v))),

                    Character => {
                        let Some(as_char) = token.v.chars().next() else {
                            ice!(
                                "Character token contained no scalar value during IR lowering; character lexing must produce exactly one character."
                            )
                        };

                        Location::Constant(self.register_const(Value::Character(as_char)))
                    }

                    Float => {
                        let Ok(as_float) = token.v.parse() else {
                            ice!(
                                "Float token could not be parsed during IR lowering; the lexer or semantic analyser passed a malformed float literal."
                            )
                        };

                        Location::Constant(self.register_const(Value::Float(as_float)))
                    }

                    Identifier => {
                        match token.v.as_str() {
                            "true" => {
                                return Location::Constant(self.register_const(Value::Bool(true)));
                            }
                            "false" => {
                                return Location::Constant(self.register_const(Value::Bool(false)));
                            }
                            "nil" => {
                                return Location::Constant(self.register_const(Value::Void));
                            }
                            _ => {}
                        }

                        let qualified = self
                            .current_namespace
                            .as_ref()
                            .map(|ns| format!("{ns}.{}", token.v));

                        let reg = qualified
                            .as_ref()
                            .and_then(|name| self.registry.get(name))
                            .or_else(|| self.registry.get(&token.v))
                            .copied();

                        match reg {
                            Some(Registered::Variable(id)) => Location::Variable(id),

                            Some(Registered::Constant(id)) => Location::Constant(id),

                            Some(Registered::Block(_)) => {
                                ice!(
                                    "A namespace block reached value lowering; namespaces are containers and must be resolved through one of their members."
                                )
                            }

                            Some(Registered::Function(id)) => {
                                let dest = self.register_temporary();

                                self.emit(InstructionType::LoadFunction(dest, id), expr.s, expr.e);

                                dest
                            }

                            None => {
                                error!(
                                    "Identifier has no registered IR value",
                                    self.source_id,
                                    expr.s,
                                    expr.e,
                                    "Check that the name is declared in this scope and is visible at this point."
                                );

                                Location::Error
                            }
                        }
                    }

                    _ => {
                        ice!(
                            "Typed AST atom has a token kind that cannot represent a value; only identifiers and literal tokens should reach atom lowering."
                        )
                    }
                }
            }

            Binary(lhs, op, rhs) => {
                use crate::lexer::TokenType::*;

                let llhs = self.lower_expression(*lhs);
                let lrhs = self.lower_expression(*rhs);

                let dest = self.register_temporary();

                match op.t {
                    Plus => self.emit(InstructionType::Add(dest, llhs, lrhs), expr.s, expr.e),
                    Minus => self.emit(InstructionType::Sub(dest, llhs, lrhs), expr.s, expr.e),
                    Multiply => self.emit(InstructionType::Mul(dest, llhs, lrhs), expr.s, expr.e),
                    Divide => self.emit(InstructionType::Div(dest, llhs, lrhs), expr.s, expr.e),
                    Exponent => self.emit(InstructionType::Exp(dest, llhs, lrhs), expr.s, expr.e),
                    Modulous => self.emit(InstructionType::Mod(dest, llhs, lrhs), expr.s, expr.e),
                    GreaterThan => self.emit(InstructionType::Gt(dest, llhs, lrhs), expr.s, expr.e),
                    LessThan => self.emit(InstructionType::Lt(dest, llhs, lrhs), expr.s, expr.e),
                    GreaterThanEqual => {
                        self.emit(InstructionType::Gte(dest, llhs, lrhs), expr.s, expr.e)
                    }
                    LessThanEqual => {
                        self.emit(InstructionType::Lte(dest, llhs, lrhs), expr.s, expr.e)
                    }
                    EqualTo => self.emit(InstructionType::Eq(dest, llhs, lrhs), expr.s, expr.e),
                    NotEqualTo => self.emit(InstructionType::Neq(dest, llhs, lrhs), expr.s, expr.e),
                    And => self.emit(InstructionType::And(dest, llhs, lrhs), expr.s, expr.e),
                    Or => self.emit(InstructionType::Or(dest, llhs, lrhs), expr.s, expr.e),
                    Xor => self.emit(InstructionType::Xor(dest, llhs, lrhs), expr.s, expr.e),
                    _ => ice!(
                        "Semantic analysis allowed a binary operator that has no IR instruction mapping; add its lowering before accepting it."
                    ),
                };

                dest
            }

            Unary(op, rhs) => {
                // not / minus
                use crate::lexer::TokenType::*;

                let lrhs = self.lower_expression(*rhs);
                let dest = self.register_temporary();

                match op.t {
                    Minus => self.emit(InstructionType::Neg(dest, lrhs), expr.s, expr.e),
                    Not => self.emit(InstructionType::Not(dest, lrhs), expr.s, expr.e),
                    _ => ice!(
                        "Semantic analysis allowed a unary operator that has no IR instruction mapping; add its lowering before accepting it."
                    ),
                };

                dest
            }

            Array(items) => {
                let items = items
                    .into_iter()
                    .map(|item| self.lower_expression(item))
                    .collect::<Vec<_>>();

                let dest = self.register_temporary();

                self.emit(InstructionType::NewArray(dest, items), expr.s, expr.e);

                dest
            }

            Call(callee, params) => {
                let dest = self.register_temporary();

                let callee = self.lower_expression(*callee);

                let params = params
                    .into_iter()
                    .map(|param| self.lower_expression(param))
                    .collect::<Vec<_>>();

                self.emit(InstructionType::Call(dest, callee, params), expr.s, expr.e);

                dest
            }

            Index(name, index) => {
                let dest = self.register_temporary();

                let array = self.lower_expression(*name);

                let loc = self.lower_expression(*index);

                self.emit(InstructionType::GetIndex(dest, array, loc), expr.s, expr.e);

                dest
            }

            Property(lhs, rhs) => {
                let path = Self::flatten_typed_property(&lhs).and_then(|mut path| {
                    let Atom(token) = &rhs.k else {
                        return None;
                    };

                    path.push(token.v.clone());
                    Some(path)
                });

                if let Some(mut path) = path {
                    let Some(member) = path.pop() else {
                        ice!(
                            "Typed property path flattened to no segments; property lowering requires at least one member name."
                        )
                    };

                    let namespace = path.join(".");
                    let full_name = if namespace.is_empty() {
                        member.clone()
                    } else {
                        format!("{namespace}.{member}")
                    };

                    let is_namespace =
                        matches!(self.registry.get(&namespace), Some(Registered::Block(_)));

                    if is_namespace {
                        match self.registry.get(&full_name).copied() {
                            Some(Registered::Variable(id)) => Location::Variable(id),

                            Some(Registered::Constant(id)) => Location::Constant(id),

                            Some(Registered::Function(id)) => {
                                let dest = self.register_temporary();

                                self.emit(InstructionType::LoadFunction(dest, id), expr.s, expr.e);

                                dest
                            }

                            Some(Registered::Block(_)) => {
                                error!(
                                    "Namespace cannot be used as an expression",
                                    self.source_id, expr.s, expr.e
                                );

                                Location::Error
                            }

                            None => {
                                error!(
                                    "Undefined namespace member",
                                    self.source_id, expr.s, expr.e
                                );

                                Location::Error
                            }
                        }
                    } else {
                        // Ordinary runtime property access.
                        let object = self.lower_expression(*lhs);

                        let Atom(token) = rhs.k else {
                            ice!(
                                "Typed property expression has a non-identifier right-hand side; semantic analysis must preserve a single member identifier."
                            )
                        };

                        let dest = self.register_temporary();

                        self.emit(
                            InstructionType::GetProperty(dest, object, token.v),
                            expr.s,
                            expr.e,
                        );

                        dest
                    }
                } else {
                    error!(
                        "Invalid Property Expression",
                        self.source_id, expr.s, expr.e
                    );

                    Location::Error
                }
            }

            Debug(child) => {
                let childs = child.s;
                let childe = child.e;

                let loc = self.lower_expression(*child);
                self.emit(InstructionType::DebugInfo(loc), childs, childe);
                loc
            }

            Error => ice!(
                "Error expression reached IR lowering; earlier compiler stages must stop after reporting typed-AST errors."
            ),
        }
    }

    fn lower_statement(&mut self, stmt: crate::semantic::TypedStatement) {
        if self.current_terminator.is_some() {
            return;
        }

        use crate::semantic::TypedStatementKind::*;

        let inst_kind = match stmt.k {
            Block(name, body) => {
                let previous = std::mem::take(&mut self.current);
                let previous_terminator = self.current_terminator.take();

                let previous_namespace = self.current_namespace.clone();

                if let Some(name) = &name {
                    self.current_namespace = Some(match &previous_namespace {
                        Some(parent) => format!("{parent}.{name}"),
                        None => name.clone(),
                    });
                }

                // Reserve the block's ID before compiling its contents.
                let id = BlockId(self.result.len());

                self.result.push(InstructionBlock {
                    instructions: Vec::new(),
                    terminator: Terminator::Return(None),
                });

                for stmt in body {
                    self.lower_statement(stmt);
                }

                let block = self.take_block();

                self.result[id.0] = block;

                self.current = previous;
                self.current_terminator = previous_terminator;
                self.current_namespace = previous_namespace;

                if let Some(name) = name {
                    self.register_block(name, id);

                    // Execute namespace initialisation.
                    Some(Lowered::Instruction(InstructionType::JumpReturn(id)))
                } else {
                    Some(Lowered::Instruction(InstructionType::JumpReturn(id)))
                }
            }

            VariableDeclaration(name, expr) | ConstantDeclaration(name, expr) => {
                let crate::semantic::TypedExpressionKind::Atom(atom) = name.k else {
                    ice!(
                        "Variable declaration target is not a single identifier atom; declaration lowering requires the semantic name shape to be preserved."
                    )
                };

                let var_id = self.register_variable(atom.v);

                let value = self.lower_expression(expr);

                Some(Lowered::Instruction(InstructionType::Store(
                    Location::Variable(var_id),
                    value,
                )))
            }

            Assignment(name, expr) => {
                let value = self.lower_expression(expr);

                match name.k {
                    crate::semantic::TypedExpressionKind::Atom(token) => {
                        let assign_to = self.shadow_variable(token.v);

                        Some(Lowered::Instruction(InstructionType::Store(
                            Location::Variable(assign_to),
                            value,
                        )))
                    }

                    crate::semantic::TypedExpressionKind::Index(array, index) => {
                        let array = self.lower_expression(*array);
                        let index = self.lower_expression(*index);

                        Some(Lowered::Instruction(InstructionType::SetIndex(
                            array, index, value,
                        )))
                    }

                    crate::semantic::TypedExpressionKind::Property(object, property) => {
                        let object = self.lower_expression(*object);

                        let crate::semantic::TypedExpressionKind::Atom(token) = property.k else {
                            ice!(
                                "Assignment property target is not an identifier atom; semantic analysis must validate and preserve its member name."
                            )
                        };

                        Some(Lowered::Instruction(InstructionType::SetProperty(
                            object, token.v, value,
                        )))
                    }

                    _ => {
                        ice!(
                            "Non-targetable expression reached assignment lowering; semantic analysis must reject unsupported assignment targets first."
                        )
                    }
                }
            }

            Evaluation(expr) => {
                self.lower_expression(expr);
                None
            }

            Loop(condition, body) => {
                // reserve
                let condition_id = BlockId(self.result.len());
                let body_id = BlockId(self.result.len() + 1);
                let exit_id = BlockId(self.result.len() + 2);

                let previous = std::mem::take(&mut self.current);
                let previous_terminator = self.current_terminator.take();

                let prev_loop_context = std::mem::replace(
                    &mut self.loops,
                    LoopContext {
                        condition: condition_id,
                        exit: exit_id,
                    },
                );

                // jump cond block
                self.terminate(Terminator::Jump(condition_id));

                // cond block
                let condition_instructions = {
                    let condition = self.lower_expression(condition);

                    self.terminate(Terminator::JumpIf(body_id, exit_id, condition));

                    std::mem::take(&mut self.current)
                };

                self.result.push(InstructionBlock {
                    instructions: condition_instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                let body_instructions = {
                    self.lower_statement(*body);

                    if self.current_terminator.is_none() {
                        self.terminate(Terminator::Jump(condition_id));
                    }

                    std::mem::take(&mut self.current)
                };

                self.result.push(InstructionBlock {
                    instructions: body_instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                self.current = previous;
                self.current_terminator = previous_terminator;

                self.loops = prev_loop_context;

                None
            }

            Repeat(amount, opt_as, body) => {
                let condition_id = BlockId(self.result.len());
                let body_id = BlockId(self.result.len() + 1);
                let exit_id = BlockId(self.result.len() + 2);

                let previous = std::mem::take(&mut self.current);
                let previous_terminator = self.current_terminator.take();
                let previous_registry = self.registry.clone();

                let prev_loop_context = std::mem::replace(
                    &mut self.loops,
                    LoopContext {
                        condition: condition_id,
                        exit: exit_id,
                    },
                );

                // Evaluate amount once.
                let amount = self.lower_expression(amount);

                // Internal counter.
                let counter = self.register_variable(format!("$repeat_counter_{}", self.variables));

                let counter_loc = Location::Variable(counter);

                let zero = Location::Constant(self.register_const(Value::Integer(0)));

                self.emit(InstructionType::Store(counter_loc, zero), stmt.s, stmt.e);

                // Expose counter to body if requested.
                if let Some(name) = opt_as {
                    let crate::semantic::TypedExpressionKind::Atom(token) = name.k else {
                        ice!(
                            "Repeat index binding is not an identifier atom; parser and semantic analysis must keep the `as` binding as one name."
                        )
                    };

                    self.registry.insert(token.v, Registered::Variable(counter));
                }

                self.terminate(Terminator::Jump(condition_id));

                // Condition block.
                let condition_instructions = {
                    //let counter_value = self.register_temporary();
                    let condition = self.register_temporary();

                    self.emit(
                        InstructionType::Lt(condition, counter_loc, amount),
                        stmt.s,
                        stmt.e,
                    );

                    self.terminate(Terminator::JumpIf(body_id, exit_id, condition));

                    std::mem::take(&mut self.current)
                };

                self.result.push(InstructionBlock {
                    instructions: condition_instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                // Body block.
                let body_instructions = {
                    self.lower_statement(*body);

                    if self.current_terminator.is_none() {
                        // Increment counter.
                        let one = Location::Constant(self.register_const(Value::Integer(1)));
                        let next = self.register_temporary();

                        self.emit(InstructionType::Add(next, counter_loc, one), stmt.s, stmt.e);

                        self.emit(InstructionType::Store(counter_loc, next), stmt.s, stmt.e);

                        self.terminate(Terminator::Jump(condition_id));
                    }

                    std::mem::take(&mut self.current)
                };

                self.result.push(InstructionBlock {
                    instructions: body_instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                self.current = previous;
                self.current_terminator = previous_terminator;
                self.registry = previous_registry;
                self.loops = prev_loop_context;

                None
            }

            Break => Some(Lowered::Terminator(Terminator::Jump(self.loops.exit))),

            Continue => Some(Lowered::Terminator(Terminator::Jump(self.loops.condition))),

            Return(expr) => {
                let value = expr.map(|expr| self.lower_expression(expr));

                Some(Lowered::Terminator(Terminator::Return(value)))
            }

            Function(name, params, body, _ret_type) => {
                let function_id = FunctionId(self.functions.len());

                self.register_function(name, function_id);

                // save state
                let previous_current = std::mem::take(&mut self.current);
                let previous_terminator = self.current_terminator.take();
                let previous_registry = self.registry.clone();
                let previous_loops = std::mem::replace(
                    &mut self.loops,
                    LoopContext {
                        condition: BlockId(0),
                        exit: BlockId(0),
                    },
                );

                let entry = BlockId(self.result.len());

                self.functions.push(crate::ir::Function {
                    entry,
                    params: params.len(),
                });

                for param in params {
                    let crate::semantic::TypedExpressionKind::Atom(token) = param.k else {
                        ice!(
                            "Function parameter is not an identifier atom; semantic analysis must validate parameter names before IR lowering."
                        )
                    };

                    self.register_variable(token.v);
                }

                for stmt in body {
                    self.lower_statement(stmt);
                }

                let instructions = std::mem::take(&mut self.current);

                self.result.push(InstructionBlock {
                    instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                // restore state
                self.current = previous_current;
                self.current_terminator = previous_terminator;
                self.registry = previous_registry;
                self.loops = previous_loops;

                None
            }

            If(condition, body, els) => {
                let then_id = BlockId(self.result.len());
                let else_id = BlockId(self.result.len() + 1);
                let continuation_id = BlockId(self.result.len() + 2);

                let condition_value = self.lower_expression(condition);

                self.terminate(Terminator::JumpIf(then_id, else_id, condition_value));

                let previous = std::mem::take(&mut self.current);
                let previous_terminator = self.current_terminator.take();

                // then
                self.lower_statement(*body);

                if self.current_terminator.is_none() {
                    self.terminate(Terminator::Jump(continuation_id));
                }

                let then_instructions = std::mem::take(&mut self.current);

                self.result.push(InstructionBlock {
                    instructions: then_instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                // else
                if let Some(els) = els {
                    self.lower_statement(*els);
                }

                if self.current_terminator.is_none() {
                    self.terminate(Terminator::Jump(continuation_id));
                }

                let else_instructions = std::mem::take(&mut self.current);

                self.result.push(InstructionBlock {
                    instructions: else_instructions,
                    terminator: self
                        .current_terminator
                        .take()
                        .unwrap_or(Terminator::Return(None)),
                });

                self.current = previous;
                self.current_terminator = previous_terminator;

                None
            }

            IncDec(target, if_inc, if_int) => {
                let one = Location::Constant(self.register_const(if if_int {
                    Value::Integer(1)
                } else {
                    Value::Float(1.0)
                }));

                match target.k {
                    crate::semantic::TypedExpressionKind::Atom(token) => {
                        let qualified = self
                            .current_namespace
                            .as_ref()
                            .map(|ns| format!("{ns}.{}", token.v));

                        let registered = qualified
                            .as_ref()
                            .and_then(|name| self.registry.get(name))
                            .or_else(|| self.registry.get(&token.v))
                            .copied();

                        let old = match registered {
                            Some(Registered::Variable(id)) => Location::Variable(id),
                            _ => ice!("Increment/decrement target is not a registered variable."),
                        };

                        let next = self.register_temporary();

                        if if_inc {
                            self.emit(InstructionType::Add(next, old, one), stmt.s, stmt.e);
                        } else {
                            self.emit(InstructionType::Sub(next, old, one), stmt.s, stmt.e);
                        }

                        let assign_to = self.shadow_variable(token.v);

                        Some(Lowered::Instruction(InstructionType::Store(
                            Location::Variable(assign_to),
                            next,
                        )))
                    }

                    crate::semantic::TypedExpressionKind::Index(array, index) => {
                        let array = self.lower_expression(*array);
                        let index = self.lower_expression(*index);

                        let old = self.register_temporary();

                        self.emit(InstructionType::GetIndex(old, array, index), stmt.s, stmt.e);

                        let next = self.register_temporary();

                        if if_inc {
                            self.emit(InstructionType::Add(next, old, one), stmt.s, stmt.e);
                        } else {
                            self.emit(InstructionType::Sub(next, old, one), stmt.s, stmt.e);
                        }

                        Some(Lowered::Instruction(InstructionType::SetIndex(
                            array, index, next,
                        )))
                    }

                    crate::semantic::TypedExpressionKind::Property(object, property) => {
                        let object = self.lower_expression(*object);

                        let crate::semantic::TypedExpressionKind::Atom(token) = property.k else {
                            ice!(
                                "Assignment property target is not an identifier atom; semantic analysis must validate and preserve its member name."
                            )
                        };

                        let old = self.register_temporary();

                        self.emit(
                            InstructionType::GetProperty(old, object, token.v.clone()),
                            stmt.s,
                            stmt.e,
                        );

                        let next = self.register_temporary();

                        if if_inc {
                            self.emit(InstructionType::Add(next, old, one), stmt.s, stmt.e);
                        } else {
                            self.emit(InstructionType::Sub(next, old, one), stmt.s, stmt.e);
                        }

                        Some(Lowered::Instruction(InstructionType::SetProperty(
                            object, token.v, next,
                        )))
                    }

                    _ => {
                        ice!(
                            "Non-targetable expression reached increment/decrement lowering; semantic analysis must reject unsupported targets first."
                        )
                    }
                }
            }

            Error => {
                ice!(
                    "Error statement reached IR lowering; earlier compiler stages must stop after reporting typed-AST errors."
                )
            }
        };

        if let Some(ik) = inst_kind {
            match ik {
                Lowered::Instruction(ik) => self.emit(ik, stmt.s, stmt.e),
                Lowered::Terminator(terminator) => self.terminate(terminator),
            }
        }
    }

    fn lower_statement_vec(&mut self, stmts: crate::semantic::TypedProgram) -> InstructionBlock {
        // self.current has been mem::taked so is default value

        for stmt in stmts {
            self.lower_statement(stmt)
        }

        InstructionBlock {
            instructions: std::mem::take(&mut self.current),
            terminator: self
                .current_terminator
                .take()
                .unwrap_or(Terminator::Return(None)),
        }
    }
}

pub fn lower(typed_program: crate::semantic::TypedProgram, id: usize) -> InstructionSet {
    let mut lowerer = Lowerer::new(id);

    let result = lowerer.lower_statement_vec(typed_program);
    lowerer.result.push(result);

    lowerer.finish()
}
