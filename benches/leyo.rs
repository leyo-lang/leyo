use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use std::hint::black_box;

use leyo::{concrete, lexer, newlines, parser, semantic};

const SOURCE_ID: usize = 0;

const SMALL: &str = include_str!("../benches/small.leyo");
const MEDIUM: &str = include_str!("../benches/medium.leyo");
const LARGE: &str = include_str!("../benches/large.leyo");
const COMPLEX: &str = include_str!("../benches/complex.leyo");

fn benchmark_source(c: &mut Criterion, name: &str, source: &'static str) {
    let mut group = c.benchmark_group(name);

    group.bench_function("lexer", |b| {
        b.iter_batched(
            || source.to_string(),
            |source| {
                black_box(lexer::lex(black_box(source), SOURCE_ID));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("newlines", |b| {
        b.iter_batched(
            || lexer::lex(source.to_string(), SOURCE_ID),
            |tokens| {
                black_box(newlines::newlines(black_box(tokens), SOURCE_ID));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("parser", |b| {
        b.iter_batched(
            || {
                let tokens = lexer::lex(source.to_string(), SOURCE_ID);
                newlines::newlines(tokens, SOURCE_ID)
            },
            |tokens| {
                black_box(parser::parse(black_box(tokens), SOURCE_ID));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("semantic", |b| {
        b.iter_batched(
            || {
                let tokens = lexer::lex(source.to_string(), SOURCE_ID);
                let tokens = newlines::newlines(tokens, SOURCE_ID);
                parser::parse(tokens, SOURCE_ID)
            },
            |ast| {
                black_box(semantic::analyse(black_box(ast), SOURCE_ID));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("concrete", |b| {
        b.iter_batched(
            || {
                let tokens = lexer::lex(source.to_string(), SOURCE_ID);
                let tokens = newlines::newlines(tokens, SOURCE_ID);
                let ast = parser::parse(tokens, SOURCE_ID);
                semantic::analyse(ast, SOURCE_ID)
            },
            |(substitutions, typed_ast)| {
                black_box(concrete::concrete(
                    black_box(typed_ast),
                    black_box(substitutions),
                    SOURCE_ID,
                ));
            },
            BatchSize::SmallInput,
        );
    });

    group.bench_function("full_pipeline", |b| {
        b.iter_batched(
            || source.to_string(),
            |source| {
                let tokens = lexer::lex(black_box(source), SOURCE_ID);
                let tokens = newlines::newlines(tokens, SOURCE_ID);
                let ast = parser::parse(tokens, SOURCE_ID);

                let (substitutions, typed_ast) = semantic::analyse(ast, SOURCE_ID);

                black_box(concrete::concrete(typed_ast, substitutions, SOURCE_ID));
            },
            BatchSize::SmallInput,
        );
    });

    group.finish();
}

fn small_program(c: &mut Criterion) {
    benchmark_source(c, "small_program", SMALL);
}

fn medium_program(c: &mut Criterion) {
    benchmark_source(c, "medium_program", MEDIUM);
}

fn large_program(c: &mut Criterion) {
    benchmark_source(c, "large_program", LARGE);
}

fn complex_program(c: &mut Criterion) {
    benchmark_source(c, "complex_program", COMPLEX);
}

criterion_group!(
    benches,
    small_program,
    medium_program,
    large_program,
    complex_program,
);

criterion_main!(benches);
