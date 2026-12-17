use crate::ice;
use std::{
    process::exit,
    sync::{Mutex, OnceLock},
};

#[derive(Debug, Clone, PartialEq)]
pub enum Severity {
    Error,
    Warning,
    Info,
    Fatal,
}

#[derive(Debug, Clone)]
pub struct Diagnostic {
    pub severity: Severity,
    pub message: String,

    pub file_id: Option<usize>,
    pub start: usize,
    pub end: usize,

    pub help: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SourceFile {
    pub name: String,
    pub path: Option<String>,
    pub source: String,
}

const MAX_TERMINAL_DIAGNOSTICS: usize = 20;
const ERROR_REPORT_FILE: &str = "leyo-errors.log";

static ERRORS: OnceLock<Mutex<Vec<Diagnostic>>> = OnceLock::new();
static SOURCES: OnceLock<Mutex<Vec<SourceFile>>> = OnceLock::new();

static PEDANTIC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static UNSAFE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn error_pool() -> &'static Mutex<Vec<Diagnostic>> {
    ERRORS.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn add(diagnostic: Diagnostic) {
    let Ok(mut ep) = error_pool().lock() else {
        ice!(
            "Could not lock the diagnostic list because its mutex is poisoned; a previous panic occurred while diagnostics were being accessed."
        )
    };

    ep.push(diagnostic);
}

pub fn get() -> Vec<Diagnostic> {
    let Ok(mut errors) = error_pool().lock() else {
        ice!(
            "Could not lock the diagnostic list because its mutex is poisoned; a previous panic occurred while diagnostics were being accessed."
        )
    };

    std::mem::take(&mut *errors)
}

fn source_pool() -> &'static Mutex<Vec<SourceFile>> {
    SOURCES.get_or_init(|| Mutex::new(Vec::new()))
}

pub fn add_source(name: String, path: Option<String>, source: String) -> usize {
    let Ok(mut files) = source_pool().lock() else {
        ice!(
            "Could not lock the source-file registry because its mutex is poisoned; a previous panic occurred while sources were being registered."
        )
    };

    let id = files.len();

    files.push(SourceFile { name, path, source });

    id
}

pub fn get_source(id: usize) -> Option<SourceFile> {
    let Ok(files) = source_pool().lock() else {
        ice!(
            "Could not lock the source-file registry because its mutex is poisoned; a previous panic occurred while sources were being accessed."
        )
    };

    files.get(id).cloned()
}

//pub fn clear() {
//    error_pool().lock().unwrap().clear();
//    source_pool().lock().unwrap().clear();
//}

pub fn error(message: &str, file_id: Option<usize>, start: usize, end: usize, help: Option<&str>) {
    add(Diagnostic {
        severity: Severity::Error,
        message: message.to_string(),
        file_id,
        start,
        end,
        help: help.map(String::from),
    });
}

pub fn warn(message: &str, file_id: Option<usize>, start: usize, end: usize, help: Option<&str>) {
    add(Diagnostic {
        severity: if !PEDANTIC.load(std::sync::atomic::Ordering::Relaxed) {
            Severity::Warning
        } else {
            Severity::Error
        },
        message: message.to_string(),
        file_id,
        start,
        end,
        help: help.map(String::from),
    });
}

pub fn info(message: &str, file_id: Option<usize>, start: usize, end: usize, help: Option<&str>) {
    add(Diagnostic {
        severity: Severity::Info,
        message: message.to_string(),
        file_id,
        start,
        end,
        help: help.map(String::from),
    });
}

pub fn instant_info(
    message: &str,
    file_id: Option<usize>,
    start: usize,
    end: usize,
    help: Option<&str>,
) {
    let diagnostic = Diagnostic {
        severity: Severity::Info,
        message: message.to_string(),
        file_id,
        start,
        end,
        help: help.map(String::from),
    };

    print_diagnostic(&diagnostic, &mut std::io::stdout(), true);

    use std::io::Write;
    let _ = std::io::stdout().flush();
}

pub fn fatal(
    message: &str,
    file_id: Option<usize>,
    start: usize,
    end: usize,
    help: Option<&str>,
) -> ! {
    add(Diagnostic {
        severity: Severity::Fatal,
        message: message.to_string(),
        file_id,
        start,
        end,
        help: help.map(String::from),
    });

    print_all();
    exit(1);
}

#[macro_export]
macro_rules! error {
    ($msg:expr, $file:expr, $start:expr, $end:expr, $help:expr) => {
        $crate::errors::error($msg, Some($file), $start, $end, Some($help))
    };
    ($msg:expr, $file:expr, $start:expr, $end:expr) => {
        $crate::errors::error($msg, Some($file), $start, $end, None)
    };
    ($msg:expr, $help:expr) => {
        $crate::errors::error($msg, None, 0, 0, Some($help))
    };
    ($msg:expr) => {
        $crate::errors::error($msg, None, 0, 0, None)
    };
}

#[macro_export]
macro_rules! warn {
    ($msg:expr, $file:expr, $start:expr, $end:expr, $help:expr) => {
        $crate::errors::warn($msg, Some($file), $start, $end, Some($help))
    };
    ($msg:expr, $file:expr, $start:expr, $end:expr) => {
        $crate::errors::warn($msg, Some($file), $start, $end, None)
    };
    ($msg:expr, $help:expr) => {
        $crate::errors::warn($msg, None, 0, 0, Some($help))
    };
    ($msg:expr) => {
        $crate::errors::warn($msg, None, 0, 0, None)
    };
}

#[macro_export]
macro_rules! info {
    ($msg:expr, $file:expr, $start:expr, $end:expr, $help:expr) => {
        $crate::errors::info($msg, Some($file), $start, $end, Some($help))
    };
    ($msg:expr, $file:expr, $start:expr, $end:expr) => {
        $crate::errors::info($msg, Some($file), $start, $end, None)
    };
    ($msg:expr, $help:expr) => {
        $crate::errors::info($msg, None, 0, 0, Some($help))
    };
    ($msg:expr) => {
        $crate::errors::info($msg, None, 0, 0, None)
    };
}

#[macro_export]
macro_rules! instant_info {
    ($msg:expr, $file:expr, $start:expr, $end:expr, $help:expr) => {
        $crate::errors::instant_info($msg, Some($file), $start, $end, Some($help))
    };
    ($msg:expr, $file:expr, $start:expr, $end:expr) => {
        $crate::errors::instant_info($msg, Some($file), $start, $end, None)
    };
    ($msg:expr, $help:expr) => {
        $crate::errors::instant_info($msg, None, 0, 0, Some($help))
    };
    ($msg:expr) => {
        $crate::errors::instant_info($msg, None, 0, 0, None)
    };
}

#[macro_export]
macro_rules! fatal {
    ($msg:expr, $file:expr, $start:expr, $end:expr, $help:expr) => {
        $crate::errors::fatal($msg, Some($file), $start, $end, Some($help))
    };
    ($msg:expr, $file:expr, $start:expr, $end:expr) => {
        $crate::errors::fatal($msg, Some($file), $start, $end, None)
    };
    ($msg:expr, source: $file:expr) => {
        $crate::errors::fatal($msg, Some($file), 0, 0, None)
    };
    ($msg:expr, $help:expr) => {
        $crate::errors::fatal($msg, None, 0, 0, Some($help))
    };
    ($msg:expr) => {
        $crate::errors::fatal($msg, None, 0, 0, None)
    };
}

#[track_caller]
pub fn ice_wrapper(message: Option<&str>) -> ! {
    let location = std::panic::Location::caller();

    println!("\x1b[1;38;2;192;132;252mINTERNAL COMPILER ERROR\x1b[0m");

    if let Some(msg) = message {
        println!("{msg}")
    };

    println!(
        "Found At {}:{}:{}",
        location.file(),
        location.line(),
        location.column()
    );

    println!("Please Report This Along With Above Metadata");

    if UNSAFE.load(std::sync::atomic::Ordering::Relaxed) {
        println!("Note: this may be a result of using the --unsafe flag")
    }

    exit(1);
}

#[macro_export]
macro_rules! ice {
    () => {
        $crate::errors::ice_wrapper(None)
    };
    ($msg:expr) => {
        $crate::errors::ice_wrapper(Some($msg))
    };
}

pub fn has_errors() -> bool {
    if UNSAFE.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }

    let Ok(errors) = error_pool().lock() else {
        return false;
    };

    errors.iter().any(|d| d.severity == Severity::Error)
}

pub fn has_any() -> bool {
    if UNSAFE.load(std::sync::atomic::Ordering::Relaxed) {
        return false;
    }

    match error_pool().lock() {
        Err(_) => ice!(
            "Could not inspect whether diagnostics contain errors because the diagnostic-list mutex is poisoned."
        ),
        Ok(x) if x.is_empty() => false,
        Ok(_) => true,
    }
}

fn char_width(c: char) -> usize {
    let cp = c as u32;

    match cp {
        // Combining marks (zero-width).
        0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F => {
            0
        }

        // Wide characters and common emoji.
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF
        | 0x20000..=0x3FFFF => 2,

        _ => 1,
    }
}

fn display_width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

fn severity_color(severity: &Severity, colors: bool) -> &'static str {
    if !colors {
        return "";
    }

    match severity {
        Severity::Error => "\x1b[1;38;2;239;68;68m",
        Severity::Warning => "\x1b[1;38;2;245;158;11m",
        Severity::Info => "\x1b[1;38;2;59;130;246m",
        Severity::Fatal => "\x1b[1;38;2;220;38;38m",
    }
}

fn print_diagnostic<W: std::io::Write>(diagnostic: &Diagnostic, out: &mut W, colors: bool) {
    let reset = if colors { "\x1b[0m" } else { "" };
    let color = severity_color(&diagnostic.severity, colors);

    let _ = writeln!(
        out,
        "{}{}{}: {}",
        color,
        format!("{:?}", diagnostic.severity).to_uppercase(),
        reset,
        diagnostic.message
    );

    let Some(file_id) = diagnostic.file_id else {
        if let Some(help) = &diagnostic.help {
            let _ = writeln!(out, "  = help: {}", help);
        }
        return;
    };

    let Some(source) = get_source(file_id) else {
        if let Some(help) = &diagnostic.help {
            let _ = writeln!(out, "  = help: {}", help);
        }
        return;
    };

    let start = diagnostic.start;
    let end = diagnostic.end;

    let char_count = source.source.chars().count();

    if start > end || end > char_count {
        return;
    }

    let char_to_byte = |index: usize| -> usize {
        source
            .source
            .char_indices()
            .nth(index)
            .map_or(source.source.len(), |(byte, _)| byte)
    };

    let start_byte = char_to_byte(start);
    let end_byte = char_to_byte(end);

    let start_line_start = source.source[..start_byte].rfind('\n').map_or(0, |i| i + 1);

    let last_byte = if end_byte > start_byte {
        end_byte - 1
    } else {
        end_byte
    };

    let end_line_start = source.source[..last_byte].rfind('\n').map_or(0, |i| i + 1);

    let start_line = source.source[..start_line_start].matches('\n').count() + 1;

    let end_line = source.source[..end_line_start].matches('\n').count() + 1;

    let column = source.source[start_line_start..start_byte].chars().count() + 1;

    let _ = writeln!(out, " --> {}:{}:{}", source.name, start_line, column);

    let mut line_start = start_line_start;

    for line_number in start_line..=end_line {
        let line_end = source.source[line_start..]
            .find('\n')
            .map_or(source.source.len(), |i| line_start + i);

        let line = &source.source[line_start..line_end];

        let span_start = if line_number == start_line {
            start_byte
        } else {
            line_start
        };

        let span_end = if line_number == end_line {
            end_byte.min(line_end)
        } else {
            line_end
        };

        let prefix = &source.source[line_start..span_start];
        let highlighted = &source.source[span_start..span_end];

        let prefix_width = display_width(prefix);
        let underline_width = display_width(highlighted).max(1);

        let _ = writeln!(out, "{:4} | {}", line_number, line);

        let _ = writeln!(
            out,
            "     | {}{}{}{}",
            " ".repeat(prefix_width),
            color,
            "^".repeat(underline_width),
            reset
        );

        line_start = line_end.saturating_add(1);
    }

    if let Some(help) = &diagnostic.help {
        let _ = writeln!(out, "  = help: {}", help);
    }
}

pub fn print_all() {
    let mut diagnostics = get();

    diagnostics.sort_by_key(|d| match d.file_id.and_then(get_source) {
        Some(source) => (source.name, 0usize, d.start),
        None => (String::new(), 1usize, d.start),
    });

    if diagnostics.len() > MAX_TERMINAL_DIAGNOSTICS {
        let mut output = Vec::new();

        for diagnostic in &diagnostics {
            print_diagnostic(diagnostic, &mut output, false);
            output.push(b'\n');
        }

        match std::fs::write(ERROR_REPORT_FILE, &output) {
            Ok(()) => {
                let errors = diagnostics
                    .iter()
                    .filter(|d| matches!(d.severity, Severity::Error | Severity::Fatal))
                    .count();

                let warnings = diagnostics
                    .iter()
                    .filter(|d| d.severity == Severity::Warning)
                    .count();

                println!(
                    "Found {} diagnostics ({} errors, {} warnings)",
                    diagnostics.len(),
                    errors,
                    warnings
                );

                println!();
                println!("Full report written to:");
                println!("  {}", ERROR_REPORT_FILE);
            }

            Err(e) => {
                eprintln!("Could not write diagnostic report: {}", e);

                for diagnostic in &diagnostics {
                    print_diagnostic(diagnostic, &mut std::io::stdout(), true);
                }
            }
        }

        return;
    }

    let mut stdout = std::io::stdout();

    for diagnostic in &diagnostics {
        print_diagnostic(diagnostic, &mut stdout, true);
    }
}

pub fn init(options: &crate::cli::Options) {
    let _ = ERRORS.set(Mutex::new(Vec::new()));
    let _ = SOURCES.set(Mutex::new(Vec::new()));

    if options.pedantic {
        PEDANTIC.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    if options.unsafe_flag {
        UNSAFE.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}
