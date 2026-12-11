use std::path::PathBuf;
use std::time::Instant;

use leyo::{cli, concrete, debug, errors, ir, lexer, newlines, parser, resolver, semantic};
use leyo::{fatal, instant_info};

#[derive(Clone)]
struct FileData {
    contents: String,
    id: usize,
}

fn register_file(filepath: &str) -> FileData {
    let Ok(contents) = std::fs::read_to_string(filepath) else {
        fatal!(
            format!("Could Not Open File {filepath}").as_str(),
            "Check there is not a typo in the name and that the file exists."
        );
    };

    let id = errors::add_source(
        filepath.to_string(),
        Some(filepath.to_string()),
        contents.clone(),
    );

    FileData { contents, id }
}

fn output_timings(
    o: &cli::Options,
    filepath: &String,
    stage: &str,
    total: Instant,
    split: Instant,
) {
    if o.debug.time {
        instant_info!(
            format!(
                "Finished {} \"{}\": {} (Total: {})",
                stage,
                filepath,
                debug::printing::DisplayDuration(split.elapsed()),
                debug::printing::DisplayDuration(total.elapsed())
            )
            .as_str()
        );
    }
}

fn pipeline(o: &cli::Options, filepath: &String) {
    let start = std::time::Instant::now();

    let filedata = register_file(filepath);

    // LEXING

    let split = Instant::now();

    let lexer_result = lexer::lex(filedata.contents, filedata.id);

    if o.debug.tokens {
        debug::logging::write_to(
            "lexer_result",
            &debug::printing::print_lexer_result(&lexer_result),
        );
        debug::logging::write_to(
            "lexer_reconstruct",
            &debug::reconstruct::token_stream(&lexer_result),
        );
    }

    output_timings(o, filepath, "Lexing", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After Lexing")
    }

    if o.stop_at == cli::Stage::Lexing {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // NEWLINES

    let split = Instant::now();

    let newlines_result = newlines::newlines(lexer_result, filedata.id);

    if o.debug.newlines {
        debug::logging::write_to(
            "newlines_result",
            &debug::printing::print_lexer_result(&newlines_result),
        );
        debug::logging::write_to(
            "newlines_reconstruct",
            &debug::reconstruct::token_stream(&newlines_result),
        );
    }

    output_timings(o, filepath, "Newlines", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After Newlines")
    }

    if o.stop_at == cli::Stage::Newlines {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // PARSING

    let split = Instant::now();

    let parser_result = parser::parse(newlines_result, filedata.id);

    if o.debug.ast {
        debug::logging::write_to(
            "parser_result",
            &debug::printing::ast_pretty_print(&parser_result),
        );
    }

    output_timings(o, filepath, "Parsing", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After Parsing")
    }

    if o.stop_at == cli::Stage::Parsing {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // MODULES

    let split = Instant::now();

    let module_result = resolver::resolve(parser_result, PathBuf::from(filepath), filedata.id);

    if o.debug.modules {
        debug::logging::write_to(
            "module_result",
            &debug::printing::ast_pretty_print(&module_result),
        );
    }

    output_timings(o, filepath, "Modules", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After Modules")
    }

    if o.stop_at == cli::Stage::Modules {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // SEMANTIC

    let split = Instant::now();

    let semantic_result = semantic::analyse(module_result, filedata.id);

    if o.debug.semantic {
        debug::logging::write_to(
            "semantic_result",
            &debug::printing::typed_ast_pretty_print(&semantic_result.1),
        );
    }

    output_timings(o, filepath, "Semantic", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After Semantic")
    }

    if o.stop_at == cli::Stage::PreBuild {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // CONCRETE

    let split = Instant::now();

    let concrete_result = concrete::concrete(semantic_result.1, semantic_result.0, filedata.id);

    if o.debug.concrete {
        debug::logging::write_to(
            "concrete_result",
            &debug::printing::typed_ast_pretty_print(&concrete_result),
        );
    }

    output_timings(o, filepath, "Concrete", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After Concrete")
    }

    if o.stop_at == cli::Stage::Concrete {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // IR

    let split = Instant::now();

    let ir_result = ir::lower(concrete_result, filedata.id);

    if o.debug.ir {
        debug::logging::write_to("ir_initial", &debug::printing::print_ir(&ir_result));
    }

    output_timings(o, filepath, "IR", start, split);

    if errors::has_errors() {
        fatal!("Errors Found After IR Lowering")
    }

    if o.stop_at == cli::Stage::IR {
        if errors::has_any() {
            errors::print_all();
        }
        return;
    }

    // finish

    if errors::has_any() {
        errors::print_all();
    }

    if o.debug.time {
        instant_info!(
            format!(
                "Finished \"{}\" in {}",
                filepath,
                debug::printing::DisplayDuration(start.elapsed())
            )
            .as_str()
        );
    }
}

fn main() {
    let o = cli::parse();

    errors::init(&o); // only needed for warnings (cli::parse only has fatals)
    if o.debug.any() {
        debug::logging::init()
    }

    for filepath in &o.files {
        pipeline(&o, filepath);
    }
}
