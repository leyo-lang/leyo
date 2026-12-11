use crate::fatal;

#[derive(Default)]
pub struct Config {
    pub tokens: bool,
    pub newlines: bool,
    pub ast: bool,
    pub modules: bool,
    pub semantic: bool,
    pub concrete: bool,
    pub ir: bool,
    pub time: bool,
}

impl Config {
    pub fn all(&mut self) {
        self.tokens = true;
        self.newlines = true;
        self.ast = true;
        self.modules = true;
        self.time = true;
        self.semantic = true;
        self.concrete = true;
        self.ir = true;
    }

    pub fn any(&self) -> bool {
        self.tokens
            || self.newlines
            || self.ast
            || self.modules
            || self.semantic
            || self.concrete
            || self.ir
    }

    pub fn enable_flag(&mut self, name: &str) {
        match name.trim() {
            "all" => self.all(),
            "tokens" => self.tokens = true,
            "asi" | "newlines" => self.newlines = true,
            "ast" => self.ast = true,
            "semantic" => self.semantic = true,
            "time" | "timings" => self.time = true,
            "concrete" => self.concrete = true,
            "modules" => self.modules = true,
            "ir" => self.ir = true,
            other => {
                fatal!(
                    format!("Unknown debug flag: '{other}'").as_str(),
                    "Valid flags: all, tokens, newlines, ast, semantic, concrete, modules, time"
                );
            }
        }
    }
}
