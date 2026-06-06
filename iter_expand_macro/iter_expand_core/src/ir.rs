use proc_macro2::Span;
use syn::{Expr, Type};

use crate::parse::NCallable;

/// A unique variable name, e.g. `__v0`, `__v1`, …
#[derive(Debug, Clone, Copy)]
pub struct VarInd(pub usize);

impl VarInd {
    pub fn new(n: usize) -> Self {
        VarInd(n)
    }
    pub fn to_ident(self) -> proc_macro2::Ident {
        proc_macro2::Ident::new(&format!("__v{}", self.0), Span::call_site())
    }
}
#[derive(Debug, Clone)]
pub enum IrStep {
    //type 1: Transforms they are of the form let output = do_something(input);
    /// `let output = f(input);
    Map {
        input: VarInd,
        output: VarInd,
        f: NCallable<1>,
    },

    ///outputs "let Some(output) = f(input) else {continue;};"
    /// this means it is structurally a Transform even though it behaves somewhat like a Gate
    FilterMap {
        input: VarInd,
        output: VarInd,
        f: NCallable<1>,
    },
    /// let output = (input, counter);
    Enumerate {
        input: VarInd,
        counter: VarInd,
        output: VarInd,
    },
    ///let output = input;
    Rebind { input: VarInd, output: VarInd },
    /// `let output = *input;` — inline deref, avoids closure type inference issues
    Copied { input: VarInd, output: VarInd },
    /// `let output = input.clone();`
    Cloned { input: VarInd, output: VarInd },
    //type 2: potentially takes in the main variable but does not replace main variable.
    /// `if !p(&__vN) { continue; }` if !p(&var) {continue;}
    Filter { var: VarInd, p: NCallable<1> },
    /// counter + early-break
    Take { n: Expr, counter: VarInd },
    /// counter + early-continue
    Skip { n: Expr, counter: VarInd },
    //type 3: makes a new for loop in the for loop
    /// for inner in f(input) { <rest> }
    FlatMap {
        input: VarInd,
        inner: VarInd,
        f: NCallable<1>,
    },
    /// for inner in input { <rest> }
    Flatten { input: VarInd, inner: VarInd },
}

#[derive(Debug, Clone)]
pub enum IrConsumer {
    Collect {
        var: VarInd,
        ty: Option<Type>,
        acc: VarInd,
    },
    Fold {
        var: VarInd,
        acc: VarInd,
        init: Expr,
        f: NCallable<2>,
    },
    ForEach {
        var: VarInd,
        f: NCallable<1>,
    },
    Count {
        counter: VarInd,
    },
    Sum {
        var: VarInd,
        acc: VarInd,
    },
    Any {
        var: VarInd,
        result: VarInd,
        p: NCallable<1>,
    },
    All {
        var: VarInd,
        result: VarInd,
        p: NCallable<1>,
    },
    Find {
        var: VarInd,
        result: VarInd,
        p: NCallable<1>,
    },
}

#[derive(Debug, Clone)]
pub struct IterIR {
    /// One entry per chain arm (exactly one entry when there is no chain).
    pub segments: Vec<Segment>,
    /// The consuming terminal.
    pub consumer: IrConsumer,
}
/// One arm of a (possibly chained) pipeline.
/// Each segment has its own source expression and its own pre-chain steps,
/// but all segments in an `IterIR` share the same post-chain steps and terminal.
///
/// for source_var in source {
///     steps
/// }
#[derive(Debug, Clone)]
pub struct Segment {
    /// The iterable expression that drives this for-loop.
    pub source: Expr,
    /// The loop variable bound by the for-loop (`__v0` for every segment).
    pub source_var: VarInd,
    /// Steps that belong exclusively to this segment (before the chain point).
    pub steps: Vec<IrStep>,
}
