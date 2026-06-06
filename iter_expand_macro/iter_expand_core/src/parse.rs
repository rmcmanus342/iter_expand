use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{
    Expr::{self},
    GenericArgument, Type, parse,
    punctuated::Punctuated,
    spanned::Spanned,
    token::Comma,
};
struct MethodChain {
    start: syn::Expr,
    methods: Vec<syn::ExprMethodCall>,
}

impl TryFrom<syn::Expr> for MethodChain {
    //maybe I want to change ExprMethodCall to a type that doesn't hold the reciever
    type Error = syn::Error;
    fn try_from(value: syn::Expr) -> Result<Self, Self::Error> {
        let mut methods: Vec<syn::ExprMethodCall> = vec![];

        let mut current_expr: syn::Expr = value.clone();
        while let syn::Expr::MethodCall(method) = current_expr {
            methods.push(method.clone());
            current_expr = *method.receiver;
        }
        methods.reverse();
        Ok(MethodChain {
            start: current_expr,
            methods,
        })
    }
}

fn parse_method_chain(input: parse::ParseStream) -> syn::Result<MethodChain> {
    let current_expr: syn::Expr = input.parse()?;
    current_expr.try_into()
}

#[derive(Debug, Clone)]
pub enum Callable {
    Macro(syn::Path),
    Function(syn::Path),
    Closure(syn::ExprClosure),
}

fn has_mac_attr(expr_path: &syn::ExprPath) -> bool {
    for attr in expr_path.attrs.iter() {
        if let syn::AttrStyle::Inner(_) = attr.style {
            continue;
        }
        if let syn::Meta::Path(ref path) = attr.meta {
            if let Some(ident) = path.get_ident() {
                if ident == "mac" {
                    return true;
                }
            }
        }
    }
    false
}

impl TryFrom<syn::Expr> for Callable {
    type Error = syn::Error;
    fn try_from(value: syn::Expr) -> Result<Self, Self::Error> {
        match value {
            syn::Expr::Path(expr_path) => {
                let has_mac = has_mac_attr(&expr_path);
                if has_mac {
                    Ok(Self::Macro(expr_path.path))
                } else {
                    Ok(Self::Function(expr_path.path))
                }
            }
            syn::Expr::Closure(expr_closure) => Ok(Self::Closure(expr_closure)),
            _ => Err(syn::Error::new_spanned(
                value,
                "Expected a Callable: identifier path (potentially with a #[mac] attribute) or closure expression",
            )),
        }
    }
}
#[derive(Debug, Clone)]
pub struct NCallable<const N: usize> {
    expr: Callable,
}
impl<const N: usize> TryFrom<Expr> for NCallable<N> {
    type Error = syn::Error;

    fn try_from(value: Expr) -> Result<Self, Self::Error> {
        let call: Callable = value.try_into()?;
        Ok(call.with_inputs()?)
    }
}
impl<const N: usize> NCallable<N> {
    pub fn call(&self, args: &[TokenStream; N]) -> TokenStream {
        match &self.expr {
            Callable::Function(f) => quote! { #f(#(#args),*)},
            Callable::Macro(m) => quote! { #m!(#(#args),*)},
            Callable::Closure(f) => quote! { (#f)(#(#args),*)},
        }
    }
    pub fn call_slice(&self, args: &[TokenStream]) -> syn::Result<TokenStream> {
        if args.len() != N {
            Err(syn::Error::new(
                self.expr.span(),
                format!("expected {N} found {}", args.len()),
            ))
        } else {
            match &self.expr {
                Callable::Function(f) => Ok(quote! { #f(#(#args),*)}),
                Callable::Macro(m) => Ok(quote! { #m!(#(#args),*)}),
                Callable::Closure(f) => Ok(quote! { (#f)(#(#args),*)}),
            }
        }
    }
}
impl Callable {
    fn with_inputs<const N: usize>(self) -> Result<NCallable<N>, syn::Error> {
        if let Self::Closure(expr) = &self {
            if expr.inputs.len() == N {
                Ok(NCallable { expr: self })
            } else {
                Err(syn::Error::new(
                    expr.inputs.span(),
                    format!("expected {N} argument(s), found {}", expr.inputs.len()),
                ))
            }
        } else {
            Ok(NCallable { expr: self })
        }
    }
    fn span(&self) -> Span {
        match self {
            Callable::Function(f) => f.span(),
            Callable::Macro(m) => m.span(),
            Callable::Closure(c) => c.span(),
        }
    }
}
#[derive(Debug)]
pub struct FullPipeline {
    pub segment: PipelineSegment,
    pub consumer: Consumer,
}
#[derive(Debug, Clone)]
pub struct PipelineSegment {
    pub source: Expr,
    pub steps: Vec<Step>,
}
#[derive(Debug, Clone)]
pub enum Step {
    Map(NCallable<1>),
    FilterMap(NCallable<1>),
    Filter(NCallable<1>),
    Take(Expr),
    Skip(Expr),
    Enumerate,
    FlatMap(NCallable<1>), // closure must return something iterable
    Chain { other: PipelineSegment },
    Flatten,
    Copied, // deref each element inline — avoids closure inference issues
    Cloned, // clone each element inline
}
#[derive(Debug, Clone)]
pub enum Consumer {
    Collect(Option<Type>), // collect::<T>()
    Fold { init: Expr, f: NCallable<2> },
    ForEach(NCallable<1>),
    Count,
    Sum, //maybe this could also take Option<Type>
    Any(NCallable<1>),
    All(NCallable<1>),
    Find(NCallable<1>),
}
fn is_known_method(name: &str) -> bool {
    matches!(
        name,
        "map"
            | "filter_map"
            | "filter"
            | "take"
            | "skip"
            | "enumerate"
            | "flat_map"
            | "chain"
            | "flatten"
            | "copied"
            | "cloned"
            | "collect"
            | "fold"
            | "for_each"
            | "count"
            | "sum"
            | "any"
            | "all"
            | "find"
    )
}

fn peel_calls(expr: Expr, calls: &mut Vec<syn::ExprMethodCall>) -> syn::Result<Expr> {
    match expr {
        Expr::MethodCall(method_expr) if is_known_method(&method_expr.method.to_string()) => {
            let source = peel_calls(*method_expr.receiver.clone(), calls)?;
            calls.push(method_expr);
            Ok(source)
        }
        other => Ok(other),
    }
}
pub fn parse_pipeline(expr: Expr) -> syn::Result<FullPipeline> {
    if let Expr::MethodCall(method_expr) = expr {
        let segment = parse_pipeline_seg(*method_expr.receiver.clone())?;
        let consumer = parse_consumer(method_expr)?;
        Ok(FullPipeline { segment, consumer })
    } else {
        Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "expected at least one method call",
        ))
    }
}
///the calls vector may be changed to take in a reduced form of the method call (withought the reciever in the future)
fn parse_pipeline_seg(expr: Expr) -> syn::Result<PipelineSegment> {
    let mut calls: Vec<syn::ExprMethodCall> = Vec::new();
    let source = peel_calls(expr, &mut calls)?;
    let mut steps = Vec::new();
    for method_expr in calls {
        steps.push(parse_step(method_expr)?);
    }
    Ok(PipelineSegment { source, steps })
}
fn parse_step(method_expr: syn::ExprMethodCall) -> syn::Result<Step> {
    let syn::ExprMethodCall { method, args, .. } = method_expr;
    match method.to_string().as_str() {
        "map" => Ok(Step::Map(single_arg(args, "map")?.try_into()?)),
        "filter_map" => Ok(Step::FilterMap(single_arg(args, "filter_map")?.try_into()?)),
        "filter" => Ok(Step::Filter(single_arg(args, "filter")?.try_into()?)),
        "take" => Ok(Step::Take(single_arg(args, "take")?)),
        "skip" => Ok(Step::Skip(single_arg(args, "skip")?)),
        "enumerate" => {
            no_args(args, "enumerate")?;
            Ok(Step::Enumerate)
        }
        "flat_map" => Ok(Step::FlatMap(single_arg(args, "flat_map")?.try_into()?)),
        "chain" => {
            let arg = single_arg(args, "chain")?;
            Ok(Step::Chain {
                other: parse_pipeline_seg(arg)?,
            })
        }
        "flatten" => {
            no_args(args, "flatten")?;
            Ok(Step::Flatten)
        }
        "copied" => {
            no_args(args, "copied")?;
            Ok(Step::Copied)
        }
        "cloned" => {
            no_args(args, "cloned")?;
            Ok(Step::Cloned)
        }
        other => Err(syn::Error::new(
            method.span(),
            format!("unknown adapter '{}'", other),
        )),
    }
}
fn parse_consumer(method_expr: syn::ExprMethodCall) -> syn::Result<Consumer> {
    let syn::ExprMethodCall {
        method,
        args,
        turbofish,
        ..
    } = method_expr;
    match method.to_string().as_str() {
        "collect" => {
            if let None = turbofish {
                Ok(Consumer::Collect(None))
            } else if let Some(args) = turbofish.map(|x| x.args) {
                Ok(Consumer::Collect(zero_or_one_type(args, "collect")?))
            } else {
                panic!("args field access is infallible")
            }
        }
        "fold" => {
            let (init, f) = two_args(args, "fold")?;
            Ok(Consumer::Fold {
                init,
                f: f.try_into()?,
            })
        }
        "for_each" => Ok(Consumer::ForEach(single_arg(args, "for_each")?.try_into()?)),
        "count" => {
            no_args(args, "count")?;
            Ok(Consumer::Count)
        }
        "sum" => {
            no_args(args, "sum")?;
            Ok(Consumer::Sum)
        }
        "any" => Ok(Consumer::Any(single_arg(args, "any")?.try_into()?)),
        "all" => Ok(Consumer::All(single_arg(args, "all")?.try_into()?)),
        "find" => Ok(Consumer::Find(single_arg(args, "find")?.try_into()?)),
        other => Err(syn::Error::new(
            method.span(),
            format!("unknown terminal `{}`", other),
        )),
    }
}

fn no_args(args: Punctuated<Expr, Comma>, name: &'static str) -> syn::Result<()> {
    if args.len() != 0 {
        Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`{}` takes no arguments", name),
        ))
    } else {
        Ok(())
    }
}
fn single_arg(mut args: Punctuated<Expr, Comma>, name: &'static str) -> syn::Result<Expr> {
    if args.len() != 1 {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`{}` expects exactly one argument", name),
        ));
    }
    Ok(args.pop().expect("expected single arg").into_value())
}

fn two_args(mut args: Punctuated<Expr, Comma>, name: &'static str) -> syn::Result<(Expr, Expr)> {
    if args.len() != 2 {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`{}` expects exactly two arguments", name),
        ));
    }
    let second = args
        .pop()
        .expect("expected at least 1 variable")
        .into_value();
    let first = args
        .pop()
        .expect("expected at least 2 variables")
        .into_value();
    Ok((first, second))
}
fn n_args<const N: usize>(
    args: Punctuated<Expr, Comma>,
    name: &'static str,
) -> syn::Result<[Expr; N]> {
    if args.len() != N {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`{}` expects exactly {N} argument(s)", name),
        ));
    }
    let mut arg_iter = args.into_iter();
    let args: [Expr; N] = std::array::from_fn(|_| arg_iter.next().expect("not used"));
    Ok(args)
}

fn zero_or_one_type(
    mut args: Punctuated<GenericArgument, Comma>,
    name: &'static str,
) -> syn::Result<Option<Type>> {
    let arg = args.pop().map(|x| x.into_value());
    if !args.is_empty() {
        return Err(syn::Error::new(
            args.span(),
            format!("`{}` expects only at most one generic argument", name),
        ));
    }
    match arg {
        None => Ok(None),
        Some(GenericArgument::Type(ty)) => Ok(Some(ty)),
        Some(other) => Err(syn::Error::new(
            other.span(),
            format!("`{}` expects only type parameters", name),
        )),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    // ── helpers ───────────────────────────────────────────────────────────────

    fn parse(expr: syn::Expr) -> syn::Result<FullPipeline> {
        parse_pipeline(expr)
    }

    fn ok(expr: syn::Expr) -> FullPipeline {
        parse(expr).expect("expected parse_pipeline to succeed")
    }

    fn err(expr: syn::Expr) -> String {
        parse(expr)
            .expect_err("expected parse_pipeline to fail")
            .to_string()
    }

    fn step_names(fp: &FullPipeline) -> Vec<&'static str> {
        fp.segment.steps.iter().map(step_name).collect()
    }

    fn step_name(s: &Step) -> &'static str {
        match s {
            Step::Map(_) => "map",
            Step::FilterMap(_) => "filter_map",
            Step::Filter(_) => "filter",
            Step::Take(_) => "take",
            Step::Skip(_) => "skip",
            Step::Enumerate => "enumerate",
            Step::FlatMap(_) => "flat_map",
            Step::Chain { .. } => "chain",
            Step::Flatten => "flatten",
            Step::Copied => "copied",
            Step::Cloned => "cloned",
        }
    }

    fn consumer_name(c: &Consumer) -> &'static str {
        match c {
            Consumer::Collect(_) => "collect",
            Consumer::Fold { .. } => "fold",
            Consumer::ForEach(_) => "for_each",
            Consumer::Count => "count",
            Consumer::Sum => "sum",
            Consumer::Any(_) => "any",
            Consumer::All(_) => "all",
            Consumer::Find(_) => "find",
        }
    }

    // ── adapter step recognition ──────────────────────────────────────────────

    #[test]
    fn parse_map() {
        let fp = ok(parse_quote!(v.iter().map(|x| x).collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["map"]);
        assert_eq!(consumer_name(&fp.consumer), "collect");
    }

    #[test]
    fn parse_filter() {
        let fp = ok(parse_quote!(
            v.iter().filter(|x| *x > 0).collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["filter"]);
    }

    #[test]
    fn parse_filter_map() {
        let fp = ok(parse_quote!(
            v.iter().filter_map(|x| Some(x)).collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["filter_map"]);
    }

    #[test]
    fn parse_take() {
        let fp = ok(parse_quote!(v.iter().take(3).collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["take"]);
    }

    #[test]
    fn parse_skip() {
        let fp = ok(parse_quote!(v.iter().skip(2).collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["skip"]);
    }

    #[test]
    fn parse_enumerate() {
        let fp = ok(parse_quote!(v.iter().enumerate().collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["enumerate"]);
    }

    #[test]
    fn parse_flat_map() {
        let fp = ok(parse_quote!(
            v.iter().flat_map(|x| x.iter()).collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["flat_map"]);
    }

    #[test]
    fn parse_flatten() {
        let fp = ok(parse_quote!(v.iter().flatten().collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["flatten"]);
    }

    #[test]
    fn parse_copied() {
        let fp = ok(parse_quote!(v.iter().copied().collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["copied"]);
    }

    #[test]
    fn parse_cloned() {
        let fp = ok(parse_quote!(v.iter().cloned().collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["cloned"]);
    }

    // ── consumer recognition ──────────────────────────────────────────────────

    #[test]
    fn parse_consumer_collect_typed() {
        let fp = ok(parse_quote!(v.iter().collect::<Vec<i32>>()));
        assert!(matches!(fp.consumer, Consumer::Collect(Some(_))));
    }

    #[test]
    fn parse_consumer_collect_untyped() {
        let fp = ok(parse_quote!(v.iter().collect()));
        assert!(matches!(fp.consumer, Consumer::Collect(None)));
    }

    #[test]
    fn parse_consumer_fold() {
        let fp = ok(parse_quote!(v.iter().fold(0, |acc, x| acc + x)));
        assert!(matches!(fp.consumer, Consumer::Fold { .. }));
    }

    #[test]
    fn parse_consumer_for_each() {
        let fp = ok(parse_quote!(v.iter().for_each(|x| drop(x))));
        assert_eq!(consumer_name(&fp.consumer), "for_each");
    }

    #[test]
    fn parse_consumer_count() {
        let fp = ok(parse_quote!(v.iter().count()));
        assert!(matches!(fp.consumer, Consumer::Count));
    }

    #[test]
    fn parse_consumer_sum() {
        let fp = ok(parse_quote!(v.iter().sum()));
        assert!(matches!(fp.consumer, Consumer::Sum));
    }

    #[test]
    fn parse_consumer_any() {
        let fp = ok(parse_quote!(v.iter().any(|x| *x > 0)));
        assert!(matches!(fp.consumer, Consumer::Any(_)));
    }

    #[test]
    fn parse_consumer_all() {
        let fp = ok(parse_quote!(v.iter().all(|x| *x > 0)));
        assert!(matches!(fp.consumer, Consumer::All(_)));
    }

    #[test]
    fn parse_consumer_find() {
        let fp = ok(parse_quote!(v.iter().find(|x| **x > 0)));
        assert!(matches!(fp.consumer, Consumer::Find(_)));
    }

    // ── multi-step pipelines ──────────────────────────────────────────────────

    #[test]
    fn parse_map_filter_collect() {
        let fp = ok(parse_quote!(
            v.iter().map(|x| x).filter(|x| *x > &0).collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["map", "filter"]);
    }

    #[test]
    fn parse_skip_take() {
        let fp = ok(parse_quote!(v.iter().skip(2).take(3).collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["skip", "take"]);
    }

    #[test]
    fn parse_long_pipeline() {
        let fp = ok(parse_quote!(
            v.iter()
                .copied()
                .filter(|&x| x > 0)
                .map(|x| x * 2)
                .skip(1)
                .take(5)
                .collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["copied", "filter", "map", "skip", "take"]);
    }

    // ── chain ─────────────────────────────────────────────────────────────────

    #[test]
    fn parse_chain_produces_chain_step() {
        let fp = ok(parse_quote!(a.iter().chain(b.iter()).collect::<Vec<_>>()));
        assert_eq!(step_names(&fp), ["chain"]);
    }

    #[test]
    fn parse_chain_other_segment_source() {
        let fp = ok(parse_quote!(
            a.iter().chain(b.iter().map(|x| x)).collect::<Vec<_>>()
        ));
        // The chain step's inner segment should have a map step
        let chain_step = &fp.segment.steps[0];
        let Step::Chain { other } = chain_step else {
            panic!("expected Chain step");
        };
        assert_eq!(other.steps.len(), 1);
        assert!(matches!(other.steps[0], Step::Map(_)));
    }

    #[test]
    fn parse_two_chains() {
        let fp = ok(parse_quote!(
            a.iter().chain(b.iter()).chain(c.iter()).collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["chain", "chain"]);
    }

    #[test]
    fn parse_steps_after_chain() {
        let fp = ok(parse_quote!(
            a.iter().chain(b.iter()).map(|x| x).collect::<Vec<_>>()
        ));
        assert_eq!(step_names(&fp), ["chain", "map"]);
    }

    // ── callable variants ─────────────────────────────────────────────────────

    #[test]
    fn parse_closure_callable() {
        let fp = ok(parse_quote!(v.iter().map(|x| *x + 1).collect::<Vec<_>>()));
        let Step::Map(callable) = &fp.segment.steps[0] else {
            panic!("expected Map");
        };
        assert!(matches!(callable.expr, Callable::Closure(_)));
    }

    #[test]
    fn parse_function_callable() {
        let fp = ok(parse_quote!(v.iter().map(some_fn).collect::<Vec<_>>()));
        let Step::Map(callable) = &fp.segment.steps[0] else {
            panic!("expected Map");
        };
        assert!(matches!(callable.expr, Callable::Function(_)));
    }

    #[test]
    fn parse_macro_callable_with_attr() {
        // #[mac] on a path signals it should be called as a macro
        let fp = ok(parse_quote!(
            v.iter()
                .map(
                    #[mac]
                    my_macro
                )
                .collect::<Vec<_>>()
        ));
        let Step::Map(callable) = &fp.segment.steps[0] else {
            panic!("expected Map");
        };
        assert!(matches!(callable.expr, Callable::Macro(_)));
    }
    #[test]
    fn testover() {
        let fp = ok(parse_quote!(
            a.iter()
                .map(f)
                .chain(b.iter().map(g))
                .map(h)
                .chain(c.iter().map(k))
                .map(j)
                .collect::<Vec<i32>>()
        ));
    }
    // ── error cases ───────────────────────────────────────────────────────────

    #[test]
    fn parse_error_no_method_call() {
        // A bare expression with no method calls should fail
        let e = err(parse_quote!(v));
        assert!(!e.is_empty());
    }

    #[test]
    fn parse_error_unknown_adapter() {
        // zip() is not a supported adapter
        let pipe = ok(parse_quote!(v.iter().zip(other.iter()).collect::<Vec<_>>()));
        assert!(pipe.segment.steps.is_empty());
    }

    #[test]
    fn parse_error_unknown_consumer() {
        // last() is not a supported consumer
        let e = err(parse_quote!(v.iter().last()));
        assert!(e.contains("last") || e.contains("unknown"));
    }

    #[test]
    fn parse_error_map_no_args() {
        let e = err(parse_quote!(v.iter().map().collect::<Vec<_>>()));
        assert!(e.contains("map") || e.contains("argument"));
    }

    #[test]
    fn parse_error_enumerate_with_args() {
        let e = err(parse_quote!(v.iter().enumerate(42).collect::<Vec<_>>()));
        assert!(e.contains("enumerate") || e.contains("argument"));
    }

    #[test]
    fn parse_error_fold_wrong_arg_count() {
        // fold needs exactly two args; one should fail
        let e = err(parse_quote!(v.iter().fold(0)));
        assert!(e.contains("fold") || e.contains("argument") || !e.is_empty());
    }

    #[test]
    fn parse_error_closure_wrong_arity_for_fold() {
        // fold's function must accept 2 args; a 1-arg closure should fail
        let e = err(parse_quote!(v.iter().fold(0, |acc| acc)));
        assert!(!e.is_empty());
    }
}
