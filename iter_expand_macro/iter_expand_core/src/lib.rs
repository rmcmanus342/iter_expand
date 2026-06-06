use proc_macro2::TokenStream;


pub mod codegen;
pub mod ir;
pub mod lower;
pub mod parse;


pub fn fuse(input: TokenStream) -> TokenStream {
    // 1. Parse the raw token stream into a syn expression.
    let expr: syn::Expr = match syn::parse2(input) {
        Ok(e) => e,
        Err(e) => return e.to_compile_error(),
    };

    // 2. Walk the method-call spine → MethodChain.
    let chain = match parse::parse_pipeline(expr) {
        Ok(c) => c,
        Err(e) => return e.to_compile_error().into(),
    };

    // 3. Semantic analysis: assign VarIds → IterIR.
    let ir = lower::lower(chain);

    // 4. Code generation: IterIR → TokenStream.
    let output = codegen::codegen(ir);

    output.into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use proc_macro2::TokenStream;
    use quote::quote;
 
    // ── helpers ───────────────────────────────────────────────────────────────
 
    /// Expand a token stream and return the output as a string.
    fn expand(input: TokenStream) -> String {
        fuse(input).to_string()
    }
 
    /// Expand and assert no compile_error! token appears in the output,
    /// returning the expanded string for further assertions.
    fn expand_ok(input: TokenStream) -> String {
        let out = expand(input);
        assert!(
            !out.contains("compile_error"),
            "expansion produced an error: {out}"
        );
        out
    }
 
    /// Expand and assert a compile_error! IS present, returning its text.
    fn expand_err(input: TokenStream) -> String {
        let out = expand(input);
        assert!(
            out.contains("compile_error"),
            "expected an error but got: {out}"
        );
        out
    }
 
    fn contains_all(s: &str, needles: &[&str]) -> bool {
        needles.iter().all(|n| s.contains(n))
    }
 
    // ── well-formed inputs produce non-error output ───────────────────────────
 
    #[test]
    fn end_to_end_collect() {
        let out = expand_ok(quote! { v.iter().collect::<Vec<i32>>() });
        assert!(contains_all(&out, &["Vec :: new", "push", "for"]));
    }
 
    #[test]
    fn end_to_end_map_collect() {
        let out = expand_ok(quote! { v.iter().map(|x| *x + 1).collect::<Vec<i32>>() });
        assert!(contains_all(&out, &["for", "let", "push"]));
    }
 
    #[test]
    fn end_to_end_filter_collect() {
        let out = expand_ok(quote! { v.iter().filter(|&&x| x > 0).collect::<Vec<i32>>() });
        assert!(contains_all(&out, &["if", "continue", "push"]));
    }
 
    #[test]
    fn end_to_end_map_filter_collect() {
        let out = expand_ok(quote! {
            v.iter().map(|x| *x * 2).filter(|&x| x > 4).collect::<Vec<i32>>()
        });
        assert!(contains_all(&out, &["for", "let", "if", "continue", "push"]));
    }
 
    #[test]
    fn end_to_end_fold() {
        let out = expand_ok(quote! { v.iter().fold(0i32, |acc, x| acc + x) });
        assert!(contains_all(&out, &["0i32", "for"]));
    }
 
    #[test]
    fn end_to_end_count() {
        let out = expand_ok(quote! { v.iter().count() });
        assert!(contains_all(&out, &["for", "+= 1"]));
    }
 
    #[test]
    fn end_to_end_sum() {
        let out = expand_ok(quote! { v.iter().sum() });
        assert!(contains_all(&out, &["Default :: default", "+="]));
    }
 
    #[test]
    fn end_to_end_for_each() {
        let out = expand_ok(quote! { v.iter().for_each(|x| println!("{}", x)) });
        assert!(out.contains("for"));
    }
 
    #[test]
    fn end_to_end_any() {
        let out = expand_ok(quote! { v.iter().any(|x| *x > 0) });
        assert!(contains_all(&out, &["false", "break", "__fuse_loop"]));
    }
 
    #[test]
    fn end_to_end_all() {
        let out = expand_ok(quote! { v.iter().all(|x| *x > 0) });
        assert!(contains_all(&out, &["true", "break", "__fuse_loop"]));
    }
 
    #[test]
    fn end_to_end_find() {
        let out = expand_ok(quote! { v.iter().find(|x| **x > 0) });
        assert!(contains_all(&out, &["None", "Some", "break", "__fuse_loop"]));
    }
 
    #[test]
    fn end_to_end_take() {
        let out = expand_ok(quote! { v.iter().take(3).collect::<Vec<_>>() });
        assert!(contains_all(&out, &["break", "__fuse_loop"]));
    }
 
    #[test]
    fn end_to_end_skip() {
        let out = expand_ok(quote! { v.iter().skip(2).collect::<Vec<_>>() });
        assert!(contains_all(&out, &["continue", "+= 1"]));
    }
 
    #[test]
    fn end_to_end_enumerate() {
        let out = expand_ok(quote! { v.iter().enumerate().collect::<Vec<_>>() });
        assert!(contains_all(&out, &["for", "+= 1", "("]));
    }
 
    #[test]
    fn end_to_end_flat_map() {
        let out = expand_ok(quote! { v.iter().flat_map(|x| x.iter()).collect::<Vec<_>>() });
        let for_count = out.matches("for").count();
        assert!(for_count >= 2, "flat_map needs outer+inner for: {out}");
    }
 
    #[test]
    fn end_to_end_flatten() {
        let out = expand_ok(quote! { v.iter().flatten().collect::<Vec<_>>() });
        let for_count = out.matches("for").count();
        assert!(for_count >= 2, "flatten needs outer+inner for: {out}");
    }
 
    #[test]
    fn end_to_end_copied() {
        let out = expand_ok(quote! { v.iter().copied().collect::<Vec<_>>() });
        assert!(out.contains('*'));
    }
 
    #[test]
    fn end_to_end_cloned() {
        let out = expand_ok(quote! { v.iter().cloned().collect::<Vec<_>>() });
        assert!(out.contains("clone"));
    }
 
    // ── chain ─────────────────────────────────────────────────────────────────
 
    #[test]
    fn end_to_end_single_chain() {
        let out = expand_ok(quote! { a.iter().chain(b.iter()).collect::<Vec<_>>() });
        assert_eq!(out.matches("for").count(), 2);
        assert!(out.contains('a') && out.contains('b'));
    }
 
    #[test]
    fn end_to_end_chain_with_post_map() {
        let out = expand_ok(quote! {
            a.iter().chain(b.iter()).map(|x| *x + 1).collect::<Vec<i32>>()
        });
        assert_eq!(out.matches("for").count(), 2);
        // Only one Vec::new preamble despite two segments
        assert_eq!(out.matches("Vec :: new").count(), 1);
    }
 
    // The exact pipeline shape from test_chain: two chains with steps between them.
    // This is the case that exposed the push_rebind / current-not-updated bug.
    #[test]
    fn end_to_end_two_chains_with_interleaved_maps() {
        let out = expand_ok(quote! {
            a.iter()
                .map(|x| *x + 1)
                .chain(b.iter().map(|x| *x * 2))
                .map(|x| x / 2)
                .chain(c.iter().map(|x| x * x))
                .map(|x| x + 7)
                .collect::<Vec<i32>>()
        });
        assert_eq!(out.matches("for").count(), 3, "expected 3 for loops: {out}");
        assert_eq!(out.matches("Vec :: new").count(), 1, "expected 1 Vec::new: {out}");
        // All three sources must appear
        assert!(out.contains('a') && out.contains('b') && out.contains('c'), "{out}");
    }
    #[test]
    fn use_unknown_adapter_as_source() {
        let out = expand_ok(quote! { v.iter().zip(other.iter()).collect::<Vec<_>>() });
        
        assert!(out.contains("v . iter () . zip (other . iter ())"))
    }
    #[test]
    fn end_to_end_two_chains_no_steps() {
        let out = expand_ok(quote! {
            a.iter().chain(b.iter()).chain(c.iter()).collect::<Vec<_>>()
        });
        assert_eq!(out.matches("for").count(), 3);
    }
 
    // ── error cases return compile_error, not a panic ─────────────────────────
 
    #[test]
    fn error_on_bare_expression() {
        expand_err(quote! { v });
    }
 
    #[test]
    fn error_on_unknown_consumer() {
        expand_err(quote! { v.iter().last() });
    }
 
    #[test]
    fn error_on_map_with_no_args() {
        expand_err(quote! { v.iter().map().collect::<Vec<_>>() });
    }
 
    #[test]
    fn error_on_enumerate_with_args() {
        expand_err(quote! { v.iter().enumerate(42).collect::<Vec<_>>() });
    }
 
    // ── output is always a block ──────────────────────────────────────────────
 
    #[test]
    fn output_always_starts_with_brace() {
        for input in [
            quote! { v.iter().collect::<Vec<_>>() },
            quote! { v.iter().map(|x| x).collect::<Vec<_>>() },
            quote! { v.iter().count() },
        ] {
            let out = expand_ok(input);
            assert!(out.starts_with('{'), "output should be a block: {out}");
        }
    }
}
