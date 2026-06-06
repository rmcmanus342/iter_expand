use crate::{
    ir::{IrConsumer, IrStep, IterIR},
    parse::NCallable,
};
use proc_macro2::TokenStream;
use quote::quote;

struct Preamble(TokenStream);
impl quote::ToTokens for Preamble {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        self.0.to_tokens(tokens)
    }
}
pub fn codegen(ir: IterIR) -> TokenStream {
    // 1. Consumer preamble + inner body + result.
    let ConsumerCode {
        preamble: cons_preamble,
        body: cons_body,
        result,
    } = consumer_code(&ir.consumer);

    // 2. For each segment, wrap the terminal body with that segment's steps,
    //    then emit a for-loop.  All preambles are collected for hoisting.
    let mut all_preambles: Vec<Preamble> = Vec::new();

    let loop_bodies: TokenStream = ir
        .segments
        .iter()
        .map(|seg| {
            let (seg_preamble, seg_body) = wrap_steps(&seg.steps, cons_body.clone());
            all_preambles.extend(seg_preamble);
            let lv = &seg.source_var.to_ident();
            let src = &seg.source;
            quote! {
                for #lv in #src {
                    #seg_body
                }
            }
        })
        .collect();

    // 3. Preamble order: step counters → terminal accumulator.
    let preamble: Vec<Preamble> = all_preambles.into_iter().chain(cons_preamble).collect();

    let loops = quote! {
        '__fuse_loop: {
            #loop_bodies
        }
    };

    quote! {
        {
            #(#preamble)*
            #loops
            #result
        }
    }
}
fn wrap_steps(steps: &[IrStep], inner: TokenStream) -> (Vec<Preamble>, TokenStream) {
    let mut body = inner;
    let mut preambles: Vec<Preamble> = Vec::with_capacity(steps.len());

    for step in steps.iter().rev() {
        let (pre, new_body) = wrap_step(step, body);
        if let Some(p) = pre {
            preambles.push(p);
        }
        body = new_body;
    }

    preambles.shrink_to_fit();
    preambles.reverse();
    (preambles, body)
}

fn wrap_step(step: &IrStep, inner: TokenStream) -> (Option<Preamble>, TokenStream) {
    match step {
        IrStep::Map { input, output, f } => {
            let inp = input.to_ident();
            let out = output.to_ident();
            let call = f.call_one(quote!(#inp));
            (
                None,
                quote! {
                    let #out = #call;
                    #inner
                },
            )
        }
        IrStep::FilterMap { input, output, f } => {
            let inp = input.to_ident();
            let out = output.to_ident();
            let call = f.call_one(quote!(#inp));
            (
                None,
                quote! {
                    let Some(#out) = #call else {continue;}
                    #inner
                },
            )
        }
        IrStep::Filter { var, p } => {
            let v = var.to_ident();
            let call = p.call_one(quote!(&#v));
            (
                None,
                quote! {
                    if !(#call) { continue; }
                    #inner
                },
            )
        }

        IrStep::Take { n, counter } => {
            let c = counter.to_ident();
            (
                Some(Preamble(quote! { let mut #c: usize = 0; })),
                quote! {
                    if #c >= (#n as usize) { break '__fuse_loop; }
                    #c += 1;
                    #inner
                },
            )
        }

        IrStep::Skip { n, counter } => {
            let c = counter.to_ident();
            (
                Some(Preamble(quote! { let mut #c: usize = 0; })),
                quote! {
                    if #c < (#n as usize) { #c += 1; continue; }
                    #inner
                },
            )
        }

        IrStep::Enumerate {
            input,
            counter,
            output,
        } => {
            let inp = input.to_ident();
            let cnt = counter.to_ident();
            let out = output.to_ident();
            (
                Some(Preamble(quote! { let mut #cnt: usize = 0; })),
                quote! {
                    let #out = (#cnt, #inp);
                    #cnt += 1;
                    #inner
                },
            )
        }

        IrStep::FlatMap {
            input,
            inner: inner_var,
            f,
        } => {
            let inp = input.to_ident();
            let iv = inner_var.to_ident();
            let call = f.call_one(quote!(#inp));
            (
                None,
                quote! {
                    for #iv in #call {
                        #inner
                    }
                },
            )
        }

        IrStep::Flatten {
            input,
            inner: inner_var,
        } => {
            let inp = input.to_ident();
            let iv = inner_var.to_ident();
            (
                None,
                quote! {
                    for #iv in #inp {
                        #inner
                    }
                },
            )
        }

        IrStep::Copied { input, output } => {
            let inp = input.to_ident();
            let out = output.to_ident();
            (
                None,
                quote! {
                    let #out = *#inp;
                    #inner
                },
            )
        }

        IrStep::Cloned { input, output } => {
            let inp = input.to_ident();
            let out = output.to_ident();
            (
                None,
                quote! {
                    let #out = #inp.clone();
                    #inner
                },
            )
        }
        IrStep::Rebind { input, output } => {
            let inp = input.to_ident();
            let out = output.to_ident();
            (
                None,
                quote! {
                    let #out = #inp;
                    #inner
                },
            )
        }
    }
}

// ── consumer code generation ──────────────────────────────────────────────────

struct ConsumerCode {
    preamble: Option<Preamble>,
    body: TokenStream,
    result: TokenStream,
}

fn consumer_code(t: &IrConsumer) -> ConsumerCode {
    match t {
        IrConsumer::Collect { var, ty, acc } => {
            let v = var.to_ident();
            let out = acc.to_ident();
            let ty_annotation = match ty {
                Some(t) => quote!(: #t),
                None => quote!(),
            };
            ConsumerCode {
                preamble: Some(Preamble(
                    quote! { let mut #out #ty_annotation = Vec::new(); },
                )),
                body: quote! { #out.push(#v); },
                result: quote! { #out },
            }
        }

        IrConsumer::Fold { var, acc, init, f } => {
            let v = var.to_ident();
            let a = acc.to_ident();
            let call = f.call_two(quote!(#a), quote!(&#v));
            ConsumerCode {
                preamble: Some(Preamble(quote! { let mut #a = #init; })),
                body: quote! { #a = #call; },
                result: quote! { #a },
            }
        }

        IrConsumer::ForEach { var, f } => {
            let v = var.to_ident();
            let call = f.call_one(quote!(#v));
            ConsumerCode {
                preamble: None,
                body: quote! { #call; },
                result: quote! { () },
            }
        }

        IrConsumer::Count { counter } => {
            let c = counter.to_ident();
            ConsumerCode {
                preamble: Some(Preamble(quote! { let mut #c: usize = 0; })),
                body: quote! { #c += 1; },
                result: quote! { #c },
            }
        }

        IrConsumer::Sum { var, acc } => {
            let v = var.to_ident();
            let a = acc.to_ident();
            ConsumerCode {
                preamble: Some(Preamble(quote! { let mut #a = Default::default(); })),
                body: quote! { #a += #v; },
                result: quote! { #a },
            }
        }

        IrConsumer::Any { var, result, p } => {
            let v = var.to_ident();
            let r = result.to_ident();
            let call = p.call_one(quote!(&#v));
            ConsumerCode {
                preamble: Some(Preamble(quote! { let mut #r = false; })),
                body: quote! { if #call { #r = true; break '__fuse_loop; } },
                result: quote! { #r },
            }
        }

        IrConsumer::All { var, result, p } => {
            let v = var.to_ident();
            let r = result.to_ident();
            let call = p.call_one(quote!(&#v));
            ConsumerCode {
                preamble: Some(Preamble(quote! { let mut #r = true; })),
                body: quote! { if !(#call) { #r = false; break '__fuse_loop; } },
                result: quote! { #r },
            }
        }

        IrConsumer::Find { var, result, p } => {
            let v = var.to_ident();
            let r = result.to_ident();
            let call = p.call_one(quote!(&#v));
            ConsumerCode {
                preamble: Some(Preamble(quote! { let mut #r = None; })),
                body: quote! { if #call { #r = Some(#v); break '__fuse_loop; } },
                result: quote! { #r },
            }
        }
    }
}

// ── callable helpers ──────────────────────────────────────────────────────────
impl NCallable<1> {
    fn call_one(&self, arg: TokenStream) -> TokenStream {
        self.call(&[arg])
    }
}
impl NCallable<2> {
    fn call_two(&self, arg1: TokenStream, arg2: TokenStream) -> TokenStream {
        self.call(&[arg1, arg2])
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{lower::lower, parse::parse_pipeline};
    use syn::parse_quote;

    // ── helpers ───────────────────────────────────────────────────────────────

    /// Run the full pipeline: parse → lower → codegen → token string.
    fn expand(expr: syn::Expr) -> String {
        let pipeline = parse_pipeline(expr).expect("parse failed");
        let ir = lower(pipeline);
        codegen(ir).to_string()
    }

    fn contains_all(s: &str, needles: &[&str]) -> bool {
        needles.iter().all(|n| s.contains(n))
    }

    // ── structural invariants ─────────────────────────────────────────────────

    #[test]
    fn output_is_wrapped_in_block() {
        let out = expand(parse_quote!(v.iter().map(|x| x).collect::<Vec<_>>()));
        assert!(
            out.starts_with('{'),
            "output should start with a block: {out}"
        );
    }

    #[test]
    fn output_contains_fuse_loop_label() {
        let out = expand(parse_quote!(v.iter().collect::<Vec<_>>()));
        assert!(
            out.contains("__fuse_loop"),
            "output should contain '__fuse_loop' label: {out}"
        );
    }

    #[test]
    fn output_contains_for_loop() {
        let out = expand(parse_quote!(v.iter().collect::<Vec<_>>()));
        assert!(
            out.contains("for"),
            "output should contain a for loop: {out}"
        );
    }

    // ── consumer preamble + result ────────────────────────────────────────────

    #[test]
    fn collect_emits_vec_new_and_push() {
        let out = expand(parse_quote!(v.iter().collect::<Vec<_>>()));
        assert!(contains_all(&out, &["Vec :: new", "push"]), "{out}");
    }

    #[test]
    fn collect_typed_includes_type_annotation() {
        let out = expand(parse_quote!(v.iter().collect::<Vec<i32>>()));
        assert!(
            out.contains("i32"),
            "typed collect should include i32: {out}"
        );
    }

    #[test]
    fn fold_emits_init_and_accumulator() {
        let out = expand(parse_quote!(v.iter().fold(0i32, |acc, x| acc + x)));
        assert!(out.contains("0i32"), "fold init: {out}");
    }

    #[test]
    fn for_each_no_accumulator() {
        let out = expand(parse_quote!(v.iter().for_each(|x| drop(x))));
        assert!(
            !out.contains("Vec :: new"),
            "for_each should not emit Vec::new: {out}"
        );
    }

    #[test]
    fn count_emits_counter_and_increment() {
        let out = expand(parse_quote!(v.iter().count()));
        assert!(
            out.contains("+= 1"),
            "count should increment a counter: {out}"
        );
    }

    #[test]
    fn sum_emits_default_and_add_assign() {
        let out = expand(parse_quote!(v.iter().sum()));
        assert!(contains_all(&out, &["Default :: default", "+="]), "{out}");
    }

    #[test]
    fn any_emits_break_on_true() {
        let out = expand(parse_quote!(v.iter().any(|x| *x > 0)));
        assert!(
            contains_all(&out, &["break", "__fuse_loop"]),
            "any should break on true: {out}"
        );
    }

    #[test]
    fn all_emits_break_on_false() {
        let out = expand(parse_quote!(v.iter().all(|x| *x > 0)));
        assert!(
            contains_all(&out, &["break", "__fuse_loop"]),
            "all should break on false: {out}"
        );
    }

    #[test]
    fn find_emits_some_and_break() {
        let out = expand(parse_quote!(v.iter().find(|x| **x > 0)));
        assert!(
            contains_all(&out, &["Some", "break", "__fuse_loop"]),
            "find should wrap in Some and break: {out}"
        );
    }

    // ── adapter code shapes ───────────────────────────────────────────────────

    #[test]
    fn map_emits_let_binding() {
        let out = expand(parse_quote!(v.iter().map(|x| *x + 1).collect::<Vec<_>>()));
        assert!(out.contains("let"), "map should emit a let binding: {out}");
    }

    #[test]
    fn filter_emits_if_continue() {
        let out = expand(parse_quote!(
            v.iter().filter(|x| *x > 0).collect::<Vec<_>>()
        ));
        assert!(
            contains_all(&out, &["if", "continue"]),
            "filter should emit if/continue: {out}"
        );
    }

    #[test]
    fn filter_map_emits_let_some_else_continue() {
        let out = expand(parse_quote!(
            v.iter().filter_map(|x| Some(*x)).collect::<Vec<_>>()
        ));
        assert!(
            contains_all(&out, &["Some", "continue"]),
            "filter_map should emit let Some(...) else continue: {out}"
        );
    }

    #[test]
    fn take_emits_break_and_counter() {
        let out = expand(parse_quote!(v.iter().take(3).collect::<Vec<_>>()));
        assert!(
            contains_all(&out, &["break", "__fuse_loop", "+= 1"]),
            "take should emit a break and counter increment: {out}"
        );
    }

    #[test]
    fn skip_emits_continue_and_counter() {
        let out = expand(parse_quote!(v.iter().skip(2).collect::<Vec<_>>()));
        assert!(
            contains_all(&out, &["continue", "+= 1"]),
            "skip should emit continue and counter increment: {out}"
        );
    }

    #[test]
    fn enumerate_emits_tuple_and_counter() {
        let out = expand(parse_quote!(v.iter().enumerate().collect::<Vec<_>>()));
        assert!(
            contains_all(&out, &["+= 1", "("]),
            "enumerate should emit a tuple and counter: {out}"
        );
    }

    #[test]
    fn flat_map_emits_inner_for_loop() {
        let out = expand(parse_quote!(
            v.iter().flat_map(|x| x.iter()).collect::<Vec<_>>()
        ));
        let for_count = out.matches("for").count();
        assert!(
            for_count >= 2,
            "flat_map should emit an outer + inner for loop: {out}"
        );
    }

    #[test]
    fn flatten_emits_inner_for_loop() {
        let out = expand(parse_quote!(v.iter().flatten().collect::<Vec<_>>()));
        let for_count = out.matches("for").count();
        assert!(
            for_count >= 2,
            "flatten should emit an outer + inner for loop: {out}"
        );
    }

    #[test]
    fn copied_emits_deref() {
        let out = expand(parse_quote!(v.iter().copied().collect::<Vec<_>>()));
        assert!(out.contains('*'), "copied should emit a dereference: {out}");
    }

    #[test]
    fn cloned_emits_clone_call() {
        let out = expand(parse_quote!(v.iter().cloned().collect::<Vec<_>>()));
        assert!(out.contains("clone"), "cloned should emit .clone(): {out}");
    }

    // ── chain ─────────────────────────────────────────────────────────────────

    #[test]
    fn chain_emits_two_for_loops() {
        let out = expand(parse_quote!(a.iter().chain(b.iter()).collect::<Vec<_>>()));
        let for_count = out.matches("for").count();
        assert_eq!(
            for_count, 2,
            "chain should emit exactly two for loops: {out}"
        );
    }

    #[test]
    fn chain_both_sources_appear_in_output() {
        let out = expand(parse_quote!(a.iter().chain(b.iter()).collect::<Vec<_>>()));
        assert!(out.contains('a'), "source 'a' should appear: {out}");
        assert!(out.contains('b'), "source 'b' should appear: {out}");
    }

    #[test]
    fn two_chains_emit_three_for_loops() {
        let out = expand(parse_quote!(
            a.iter().chain(b.iter()).chain(c.iter()).collect::<Vec<_>>()
        ));
        let for_count = out.matches("for").count();
        assert_eq!(
            for_count, 3,
            "two chains should emit three for loops: {out}"
        );
    }

    #[test]
    fn post_chain_single_vec_preamble() {
        // Only one Vec::new should be emitted even with multiple segments
        let out = expand(parse_quote!(
            a.iter().chain(b.iter()).map(|x| *x + 1).collect::<Vec<_>>()
        ));
        let vec_count = out.matches("Vec :: new").count();
        assert_eq!(vec_count, 1, "only one Vec::new preamble expected: {out}");
    }

    // ── callable variants in output ───────────────────────────────────────────

    #[test]
    fn function_callable_emits_call_syntax() {
        let out = expand(parse_quote!(v.iter().map(some_fn).collect::<Vec<_>>()));
        assert!(
            out.contains("some_fn"),
            "function callable should emit 'some_fn(...)': {out}"
        );
    }

    #[test]
    fn macro_callable_emits_bang_syntax() {
        let out = expand(parse_quote!(
            v.iter()
                .map(
                    #[mac]
                    my_mac
                )
                .collect::<Vec<_>>()
        ));
        assert!(
            out.contains("my_mac !"),
            "macro callable should emit 'my_mac!(...)': {out}"
        );
    }
}
