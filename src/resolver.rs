use crate::parser::Program as Ast;
use crate::{error, fatal, ice};

use std::collections::HashMap;
use std::ffi::OsString;
use std::fmt::Write;
use std::path::{Path, PathBuf};

type ModuleId = usize;

fn module_pipeline(contents: String, name: String) -> (Ast, usize) {
    let id = crate::errors::add_source(name.clone(), Some(name), contents.clone());

    let lexer_result = crate::lexer::lex(contents, id);

    if crate::errors::has_errors() {
        fatal!("Errors Found After Lexing Module");
    }

    let newlines_result = crate::newlines::newlines(lexer_result, id);

    if crate::errors::has_errors() {
        fatal!("Errors Found After Newlines Module");
    }

    let parser_result = crate::parser::parse(newlines_result, id);

    if crate::errors::has_errors() {
        fatal!("Errors Found After Parsing Module");
    }

    (parser_result, id)
}

struct Import {
    module: ModuleId,
    ident: String,
}

struct Module {
    //id: ModuleId,
    path: PathBuf,
    ast: Option<Ast>,
    source_id: usize,

    imports: HashMap<usize, Import>,

    state: ModuleState,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModuleState {
    Unresolved,
    Resolving,
    Resolved,
    Failed,
}

enum ResolvedPath {
    File(PathBuf),
    Stdlib(String),
}

struct ModuleResolver {
    modules: Vec<Module>,
    module_map: HashMap<PathBuf, ModuleId>,
    import_stack: Vec<ModuleId>,
}

impl ModuleResolver {
    fn new(path: PathBuf, ast: Ast, source_id: usize) -> Self {
        let path = std::fs::canonicalize(&path).unwrap_or(path);

        let main_module = Module {
            //id: 0,
            path: path.clone(),
            ast: Some(ast),
            source_id,
            imports: HashMap::new(),
            state: ModuleState::Unresolved,
        };

        let mut module_map = HashMap::new();
        module_map.insert(path, 0);

        Self {
            modules: vec![main_module],
            module_map,
            import_stack: Vec::new(),
        }
    }

    fn register_module(&mut self, path: PathBuf, ast: Ast, source_id: usize) -> ModuleId {
        if let Some(&id) = self.module_map.get(&path) {
            return id;
        }

        let id = self.modules.len();

        self.modules.push(Module {
            //id,
            path: path.clone(),
            ast: Some(ast),
            source_id,
            imports: HashMap::new(),
            state: ModuleState::Unresolved,
        });

        self.module_map.insert(path, id);

        id
    }

    fn expr_to_filepath(
        &self,
        module_id: ModuleId,
        expr: &crate::parser::Expression,
    ) -> Option<PathBuf> {
        use crate::parser::ExpressionKind;

        match &expr.k {
            ExpressionKind::Atom(t) => {
                if t.t != crate::lexer::TokenType::Identifier {
                    error!(
                        "Unknown Atom In Import Path",
                        self.modules[module_id].source_id, expr.s, expr.e
                    );

                    return None;
                }

                Some(PathBuf::from(&t.v))
            }

            ExpressionKind::Property(lhs, rhs) => {
                let mut path = self.expr_to_filepath(module_id, lhs)?;

                path.push(self.expr_to_filepath(module_id, rhs)?);

                Some(path)
            }

            _ => {
                error!(
                    "Invalid Import Path",
                    self.modules[module_id].source_id, expr.s, expr.e
                );

                None
            }
        }
    }

    fn expr_to_ident(
        &self,
        module_id: ModuleId,
        expr: &crate::parser::Expression,
    ) -> Option<String> {
        use crate::parser::ExpressionKind;

        match &expr.k {
            ExpressionKind::Atom(t) if t.t == crate::lexer::TokenType::Identifier => {
                Some(t.v.clone())
            }

            _ => {
                error!(
                    "Invalid Import Identifier",
                    self.modules[module_id].source_id, expr.s, expr.e
                );

                None
            }
        }
    }

    fn expr_default_ident(
        &self,
        module_id: ModuleId,
        expr: &crate::parser::Expression,
    ) -> Option<String> {
        use crate::parser::ExpressionKind;

        match &expr.k {
            ExpressionKind::Atom(t) if t.t == crate::lexer::TokenType::Identifier => {
                Some(t.v.clone())
            }

            ExpressionKind::Property(_, rhs) => self.expr_default_ident(module_id, rhs),

            _ => {
                error!(
                    "Invalid Default Import Identifier",
                    self.modules[module_id].source_id, expr.s, expr.e
                );

                None
            }
        }
    }

    fn resolve_path(&self, path: PathBuf, parent: &Path) -> Option<ResolvedPath> {
        // std.io -> embedded "io"
        if let Ok(relative) = path.strip_prefix("std") {
            let name = relative.to_string_lossy().replace('\\', "/");

            if name.is_empty() {
                return None;
            }

            if crate::stdlib::get(&name).is_some() {
                return Some(ResolvedPath::Stdlib(name));
            }

            return None;
        }

        let path = parent.join(path);

        // foo/bar -> foo/bar.leyo

        let file_name = path.file_name()?;

        let mut file_name = OsString::from(file_name);
        file_name.push(".leyo");

        let file = path.with_file_name(file_name);

        if file.is_file() {
            return std::fs::canonicalize(&file).ok().map(ResolvedPath::File);
        }

        // foo -> foo/init.leyo

        let init = path.join("init.leyo");

        if init.is_file() {
            return std::fs::canonicalize(&init).ok().map(ResolvedPath::File);
        }

        None
    }

    fn report_circular_import(&self, id: ModuleId) {
        let Some(start) = self.import_stack.iter().position(|&x| x == id) else {
            return;
        };

        let involved = &self.import_stack[start..];

        let mut buf = String::from("Circular Import:\n");

        for pair in involved.windows(2) {
            let Ok(_) = writeln!(
                buf,
                "    `{}` imports `{}`",
                self.modules[pair[0]].path.display(),
                self.modules[pair[1]].path.display()
            ) else {
                ice!(
                    "Failed to append an import-edge line while formatting a circular-import diagnostic; writing to the in-memory string unexpectedly returned a formatting error."
                );
            };
        }

        let Ok(_) = writeln!(
            buf,
            "    `{}` imports `{}`",
            self.modules[involved[involved.len() - 1]].path.display(),
            self.modules[id].path.display()
        ) else {
            ice!(
                "Failed to append the closing import edge while formatting a circular-import diagnostic; writing to the in-memory string unexpectedly returned a formatting error."
            );
        };

        fatal!(buf.as_str());
    }

    fn resolve_module(&mut self, id: ModuleId) -> bool {
        match self.modules[id].state {
            ModuleState::Resolved => return true,

            ModuleState::Resolving => {
                self.report_circular_import(id);
                return false;
            }

            ModuleState::Failed => return false,

            ModuleState::Unresolved => {}
        }

        self.modules[id].state = ModuleState::Resolving;
        self.import_stack.push(id);

        let Some(ast) = self.modules[id].ast.take() else {
            self.modules[id].state = ModuleState::Failed;
            self.import_stack.pop();

            return false;
        };

        let mut success = true;

        for (index, stmt) in ast.iter().enumerate() {
            let crate::parser::StatementKind::Import(name, ident) = &stmt.k else {
                continue;
            };

            let Some(path) = self.expr_to_filepath(id, name) else {
                success = false;
                continue;
            };

            let ident = match ident {
                Some(expr) => {
                    let Some(ident) = self.expr_to_ident(id, expr) else {
                        success = false;
                        continue;
                    };

                    ident
                }

                None => {
                    let Some(ident) = self.expr_default_ident(id, name) else {
                        success = false;
                        continue;
                    };

                    ident
                }
            };

            let parent = self.modules[id]
                .path
                .parent()
                .unwrap_or(Path::new("."))
                .to_path_buf();

            let Some(resolved) = self.resolve_path(path, &parent) else {
                error!(
                    "Could Not Find Imported Module",
                    self.modules[id].source_id, stmt.s, stmt.e
                );

                success = false;
                continue;
            };

            let child_id = match resolved {
                ResolvedPath::File(path) => {
                    if let Some(&existing) = self.module_map.get(&path) {
                        existing
                    } else {
                        let Ok(contents) = std::fs::read_to_string(&path) else {
                            error!(
                                "Could Not Read Imported Module",
                                self.modules[id].source_id, stmt.s, stmt.e
                            );

                            success = false;
                            continue;
                        };

                        let (imported_ast, source_id) =
                            module_pipeline(contents, path.display().to_string());

                        self.register_module(path, imported_ast, source_id)
                    }
                }

                ResolvedPath::Stdlib(name) => {
                    let key = PathBuf::from("@stdlib").join(&name);

                    if let Some(&existing) = self.module_map.get(&key) {
                        existing
                    } else {
                        let Some(contents) = crate::stdlib::get(&name) else {
                            success = false;
                            continue;
                        };

                        let (imported_ast, source_id) =
                            module_pipeline(contents.to_string(), format!("<std/{name}>"));

                        self.register_module(key, imported_ast, source_id)
                    }
                }
            };

            self.modules[id].imports.insert(
                index,
                Import {
                    module: child_id,
                    ident,
                },
            );

            if !self.resolve_module(child_id) {
                success = false;
            }
        }

        self.import_stack.pop();

        self.modules[id].ast = Some(ast);

        self.modules[id].state = if success {
            ModuleState::Resolved
        } else {
            ModuleState::Failed
        };

        success
    }

    fn build_ast(&self, id: ModuleId) -> Ast {
        let module = &self.modules[id];

        let Some(ast) = &module.ast else {
            return Ast::new();
        };

        let mut result = Ast::new();

        for (index, stmt) in ast.iter().enumerate() {
            if let Some(import) = module.imports.get(&index) {
                let child_ast = self.build_ast(import.module);

                result.push(crate::parser::Statement::new(
                    crate::parser::StatementKind::Block(
                        Some(import.ident.clone()),
                        child_ast,
                        false,
                    ),
                    stmt.s,
                    stmt.e,
                ));

                continue;
            }

            if matches!(&stmt.k, crate::parser::StatementKind::Import(_, _)) {
                continue;
            }

            result.push(stmt.clone());
        }

        result
    }
}

pub fn resolve(parser_result: Ast, path: PathBuf, id: usize) -> Ast {
    let mut resolver = ModuleResolver::new(path, parser_result, id);

    if !resolver.resolve_module(0) {
        fatal!("Failed To Resolve Modules");
    }

    resolver.build_ast(0)
}
