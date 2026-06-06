use std::mem;

use crate::{
    ir::{IrConsumer, IrStep, IterIR, Segment, VarInd},
    parse::{Consumer, FullPipeline, Step},
};

struct Counter(usize);
impl Counter {
    fn fresh(&mut self) -> VarInd {
        let v = VarInd::new(self.0);
        self.0 += 1;
        v
    }
}

struct OpenSegment {
    seg: Segment,
    current: VarInd,
}

impl OpenSegment {
    fn new(source: syn::Expr, source_var: VarInd) -> Self {
        Self::from_seg_parts(source, source_var, Vec::new(), source_var)
    }
    fn from_seg(seg: Segment, current: VarInd) -> Self {
        OpenSegment { seg, current }
    }
    fn close(self) -> Segment {
        self.seg
    }
    fn push_rebind(&mut self, rebind_var: VarInd) {
        let input = self.current;
        self.seg.steps.push(IrStep::Rebind {
            input,
            output: rebind_var,
        })
    }
    fn from_seg_parts(
        source: syn::Expr,
        source_var: VarInd,
        steps: Vec<IrStep>,
        current: VarInd,
    ) -> OpenSegment {
        Self::from_seg(
            Segment {
                source,
                source_var,
                steps,
            },
            current,
        )
    }
    fn open_and_lower_segments(
        source: syn::Expr,
        source_var: VarInd,
        steps: Vec<Step>,
        ctr: &mut Counter,
    ) -> OpenSegment {
        let mut seg = OpenSegment::new(source, source_var);
        for s in steps {
            seg.lower_step_into(s, ctr);
        }
        seg
    }
    fn lower_step_into(&mut self, step: Step, ctr: &mut Counter) -> IrStep {
        match step {
            Step::Map(f) => {
                let output = ctr.fresh();
                let ir = IrStep::Map {
                    input: self.current,
                    output,
                    f,
                };
                self.seg.steps.push(ir.clone());
                self.current = output;
                ir
            }
            Step::FilterMap(f) => {
                let output = ctr.fresh();
                let ir = IrStep::FilterMap {
                    input: self.current,
                    output,
                    f,
                };
                self.seg.steps.push(ir.clone());
                self.current = output;
                ir
            }
            Step::Filter(p) => {
                let ir = IrStep::Filter {
                    var: self.current,
                    p,
                };
                self.seg.steps.push(ir.clone());
                ir
            }
            Step::Take(n) => {
                let counter = ctr.fresh();
                let ir = IrStep::Take { n, counter };
                self.seg.steps.push(ir.clone());
                ir
            }
            Step::Skip(n) => {
                let counter = ctr.fresh();
                let ir = IrStep::Skip { n, counter };
                self.seg.steps.push(ir.clone());
                ir
            }
            Step::Enumerate => {
                let counter = ctr.fresh();
                let output = ctr.fresh();
                let ir = IrStep::Enumerate {
                    input: self.current,
                    counter,
                    output,
                };
                self.seg.steps.push(ir.clone());
                self.current = output;
                ir
            }
            Step::FlatMap(f) => {
                let inner = ctr.fresh();
                let ir = IrStep::FlatMap {
                    input: self.current,
                    inner,
                    f,
                };
                self.seg.steps.push(ir.clone());
                self.current = inner;
                ir
            }
            Step::Flatten => {
                let inner = ctr.fresh();
                let ir = IrStep::Flatten {
                    input: self.current,
                    inner,
                };
                self.seg.steps.push(ir.clone());
                self.current = inner;
                ir
            }
            Step::Copied => {
                let output = ctr.fresh();
                let ir = IrStep::Copied {
                    input: self.current,
                    output,
                };
                self.seg.steps.push(ir.clone());
                self.current = output;
                ir
            }
            Step::Cloned => {
                let output = ctr.fresh();
                let ir = IrStep::Cloned {
                    input: self.current,
                    output,
                };
                self.seg.steps.push(ir.clone());
                self.current = output;
                ir
            }
            Step::Chain { other: _ } => todo!("handle nested chains"),
        }
    }
}

impl IrStep {
    fn replace_input(&mut self, new_input: VarInd) -> Option<VarInd> {
        match self {
            IrStep::Map { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::Cloned { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::Rebind { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::Copied { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::FilterMap { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::Enumerate { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::FlatMap { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::Flatten { input, .. } => Some(mem::replace(input, new_input)),
            IrStep::Filter { var, .. } => Some(mem::replace(var, new_input)),
            _ => None,
        }
    }
}

fn lower_consumer(consumer: Consumer, current: VarInd, ctr: &mut Counter) -> IrConsumer {
    match consumer {
        Consumer::Collect(ty) => {
            let acc = ctr.fresh();
            IrConsumer::Collect {
                var: current,
                ty,
                acc,
            }
        }
        Consumer::Fold { init, f } => {
            let acc = ctr.fresh();
            IrConsumer::Fold {
                var: current,
                acc,
                init,
                f,
            }
        }
        Consumer::ForEach(f) => IrConsumer::ForEach { var: current, f },
        Consumer::Count => {
            let counter = ctr.fresh();
            IrConsumer::Count { counter }
        }
        Consumer::Sum => {
            let acc = ctr.fresh();
            IrConsumer::Sum { var: current, acc }
        }
        Consumer::Any(p) => {
            let result = ctr.fresh();
            IrConsumer::Any {
                var: current,
                result,
                p,
            }
        }
        Consumer::All(p) => {
            let result = ctr.fresh();
            IrConsumer::All {
                var: current,
                result,
                p,
            }
        }
        Consumer::Find(p) => {
            let result = ctr.fresh();
            IrConsumer::Find {
                var: current,
                result,
                p,
            }
        }
    }
}
pub fn lower(pipeline: FullPipeline) -> IterIR {
    let mut ctr = Counter(0);
    let source_var = ctr.fresh();
    let mut open_segments = vec![OpenSegment::new(pipeline.segment.source, source_var)]; //may add in a with capacity here instead
    let mut chained = false;

    for step in pipeline.segment.steps {
        match step {
            Step::Chain { other } => {
                let mut new_seg = OpenSegment::open_and_lower_segments(
                    other.source,
                    source_var,
                    other.steps,
                    &mut ctr,
                );

                let rebind_var = if !chained {
                    chained = true;

                    let rebind_var = ctr.fresh();

                    open_segments[0].push_rebind(rebind_var);

                    rebind_var
                } else {
                    open_segments[0].current
                };

                new_seg.push_rebind(rebind_var);
                open_segments.push(new_seg);
            }
            other_step => {
                if !chained {
                    open_segments[0].lower_step_into(other_step, &mut ctr);
                } else {
                    let ir_step = open_segments[0].lower_step_into(other_step, &mut ctr);
                    let new_current = open_segments[0].current;
                    for seg in open_segments.iter_mut().skip(1) {
                        let mut ir_step = ir_step.clone();
                        ir_step.replace_input(seg.current);
                        seg.seg.steps.push(ir_step);
                        seg.current = new_current;
                    }
                }
            }
        }
    }
    let consumer_var = open_segments[0].current;
    let segments = open_segments.into_iter().map(OpenSegment::close).collect();
    let consumer = lower_consumer(pipeline.consumer, consumer_var, &mut ctr);
    IterIR { segments, consumer }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ir::IrConsumer, parse::parse_pipeline};
    use syn::parse_quote;

    // ── helpers ───────────────────────────────────────────────────────────────

    fn lower_expr(expr: syn::Expr) -> IterIR {
        let pipeline = parse_pipeline(expr).expect("parse failed");
        lower(pipeline)
    }

    fn ir_step_name(s: &IrStep) -> &'static str {
        match s {
            IrStep::Map { .. } => "map",
            IrStep::FilterMap { .. } => "filter_map",
            IrStep::Filter { .. } => "filter",
            IrStep::Take { .. } => "take",
            IrStep::Skip { .. } => "skip",
            IrStep::Enumerate { .. } => "enumerate",
            IrStep::FlatMap { .. } => "flat_map",
            IrStep::Flatten { .. } => "flatten",
            IrStep::Copied { .. } => "copied",
            IrStep::Cloned { .. } => "cloned",
            IrStep::Rebind { .. } => "rebind",
        }
    }

    fn seg_step_names(ir: &IterIR, seg: usize) -> Vec<&'static str> {
        ir.segments[seg].steps.iter().map(ir_step_name).collect()
    }

    // Collect all VarInd indices used in the IR to check uniqueness.
    fn all_output_vars(ir: &IterIR) -> Vec<usize> {
        let mut vars = Vec::new();
        for seg in &ir.segments {
            vars.push(seg.source_var.0);
            for step in &seg.steps {
                match step {
                    IrStep::Map { output, .. }
                    | IrStep::FilterMap { output, .. }
                    | IrStep::Copied { output, .. }
                    | IrStep::Cloned { output, .. }
                    | IrStep::Rebind { output, .. } => vars.push(output.0),
                    IrStep::Enumerate {
                        counter, output, ..
                    } => {
                        vars.push(counter.0);
                        vars.push(output.0);
                    }
                    IrStep::FlatMap { inner, .. } | IrStep::Flatten { inner, .. } => {
                        vars.push(inner.0)
                    }
                    IrStep::Take { counter, .. } | IrStep::Skip { counter, .. } => {
                        vars.push(counter.0)
                    }
                    IrStep::Filter { .. } => {}
                }
            }
        }
        vars
    }

    fn no_duplicate_vars(ir: &IterIR) -> bool {
        let vars = all_output_vars(ir);
        let mut seen = std::collections::HashSet::new();
        vars.iter().all(|v| seen.insert(v))
    }

    // ── single-segment step shape ─────────────────────────────────────────────

    #[test]
    fn lower_map() {
        let ir = lower_expr(parse_quote!(v.iter().map(|x| x).collect::<Vec<_>>()));
        assert_eq!(ir.segments.len(), 1);
        assert_eq!(seg_step_names(&ir, 0), ["map"]);
        assert!(matches!(ir.segments[0].steps[0], IrStep::Map { .. }));
    }

    #[test]
    fn lower_filter() {
        let ir = lower_expr(parse_quote!(
            v.iter().filter(|x| *x > 0).collect::<Vec<_>>()
        ));
        assert_eq!(seg_step_names(&ir, 0), ["filter"]);
    }

    #[test]
    fn lower_filter_map() {
        let ir = lower_expr(parse_quote!(
            v.iter().filter_map(|x| Some(x)).collect::<Vec<_>>()
        ));
        assert_eq!(seg_step_names(&ir, 0), ["filter_map"]);
    }

    #[test]
    fn lower_take() {
        let ir = lower_expr(parse_quote!(v.iter().take(3).collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["take"]);
    }

    #[test]
    fn lower_skip() {
        let ir = lower_expr(parse_quote!(v.iter().skip(2).collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["skip"]);
    }

    #[test]
    fn lower_enumerate() {
        let ir = lower_expr(parse_quote!(v.iter().enumerate().collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["enumerate"]);
        // Enumerate allocates two fresh vars: counter + output
        assert!(matches!(ir.segments[0].steps[0], IrStep::Enumerate { .. }));
    }

    #[test]
    fn lower_flat_map() {
        let ir = lower_expr(parse_quote!(
            v.iter().flat_map(|x| x.iter()).collect::<Vec<_>>()
        ));
        assert_eq!(seg_step_names(&ir, 0), ["flat_map"]);
    }

    #[test]
    fn lower_flatten() {
        let ir = lower_expr(parse_quote!(v.iter().flatten().collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["flatten"]);
    }

    #[test]
    fn lower_copied() {
        let ir = lower_expr(parse_quote!(v.iter().copied().collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["copied"]);
    }

    #[test]
    fn lower_cloned() {
        let ir = lower_expr(parse_quote!(v.iter().cloned().collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["cloned"]);
    }

    // ── multi-step ordering ───────────────────────────────────────────────────

    #[test]
    fn lower_map_filter_preserves_order() {
        let ir = lower_expr(parse_quote!(
            v.iter().map(|x| *x).filter(|x| *x > 0).collect::<Vec<_>>()
        ));
        assert_eq!(seg_step_names(&ir, 0), ["map", "filter"]);
    }

    #[test]
    fn lower_skip_take_preserves_order() {
        let ir = lower_expr(parse_quote!(v.iter().skip(1).take(3).collect::<Vec<_>>()));
        assert_eq!(seg_step_names(&ir, 0), ["skip", "take"]);
    }

    #[test]
    fn lower_long_pipeline() {
        let ir = lower_expr(parse_quote!(
            v.iter()
                .copied()
                .filter(|&x| x > 0)
                .map(|x| x * 2)
                .skip(1)
                .take(5)
                .collect::<Vec<_>>()
        ));
        assert_eq!(
            seg_step_names(&ir, 0),
            ["copied", "filter", "map", "skip", "take"]
        );
    }

    // ── var uniqueness ────────────────────────────────────────────────────────

    #[test]
    fn lower_all_vars_unique_simple() {
        let ir = lower_expr(parse_quote!(
            v.iter().map(|x| x).filter(|x| *x > &0).collect::<Vec<_>>()
        ));
        assert!(no_duplicate_vars(&ir), "duplicate VarInd found");
    }
    /*
        #[test]
        fn lower_all_vars_unique_with_chain() {
            let ir = lower_expr(parse_quote!(
                a.iter().map(|x| x).chain(b.iter().map(|y| y)).collect::<Vec<_>>()
            ));
            assert!(no_duplicate_vars(&ir), "duplicate VarInd found in chained IR");
        }
    */
    // ── data-flow: input/output wiring ────────────────────────────────────────

    #[test]
    fn lower_map_input_is_source_var() {
        let ir = lower_expr(parse_quote!(v.iter().map(|x| x).collect::<Vec<_>>()));
        let source_var = ir.segments[0].source_var.0;
        let IrStep::Map { input, .. } = &ir.segments[0].steps[0] else {
            panic!("expected Map");
        };
        assert_eq!(
            input.0, source_var,
            "map input should be the for-loop binding"
        );
    }

    #[test]
    fn lower_two_maps_chain_data_flow() {
        // map → map: second map's input must be the first map's output
        let ir = lower_expr(parse_quote!(
            v.iter().map(|x| *x + 1).map(|x| x * 2).collect::<Vec<_>>()
        ));
        let IrStep::Map { output: out0, .. } = &ir.segments[0].steps[0] else {
            panic!()
        };
        let IrStep::Map { input: in1, .. } = &ir.segments[0].steps[1] else {
            panic!()
        };
        assert_eq!(
            out0.0, in1.0,
            "second map's input must equal first map's output"
        );
    }

    #[test]
    fn lower_consumer_var_matches_last_step_output() {
        let ir = lower_expr(parse_quote!(
            v.iter().map(|x| *x).filter(|x| *x > 0).collect::<Vec<_>>()
        ));
        // filter does not change the current var; consumer should see the map's output
        let IrStep::Map { output, .. } = &ir.segments[0].steps[0] else {
            panic!()
        };
        let IrConsumer::Collect { var, .. } = &ir.consumer else {
            panic!()
        };
        assert_eq!(
            output.0, var.0,
            "consumer var should be last transform output"
        );
    }

    // ── chain: segment count ──────────────────────────────────────────────────

    #[test]
    fn lower_chain_produces_two_segments() {
        let ir = lower_expr(parse_quote!(a.iter().chain(b.iter()).collect::<Vec<_>>()));
        assert_eq!(ir.segments.len(), 2);
    }

    #[test]
    fn lower_two_chains_produce_three_segments() {
        let ir = lower_expr(parse_quote!(
            a.iter().chain(b.iter()).chain(c.iter()).collect::<Vec<_>>()
        ));
        assert_eq!(ir.segments.len(), 3);
    }

    // ── chain: post-chain steps are broadcast to all segments ─────────────────

    #[test]
    fn lower_post_chain_map_appears_in_both_segments() {
        let ir = lower_expr(parse_quote!(
            a.iter().chain(b.iter()).map(|x| x).collect::<Vec<_>>()
        ));
        assert_eq!(ir.segments.len(), 2);
        // Both segments should end with a map (after the rebind)
        for (i, seg) in ir.segments.iter().enumerate() {
            let names: Vec<_> = seg.steps.iter().map(ir_step_name).collect();
            assert!(
                names.contains(&"map"),
                "segment {i} missing post-chain map; steps: {names:?}"
            );
        }
    }

    #[test]
    fn lower_post_chain_rebind_added_to_first_segment() {
        let ir = lower_expr(parse_quote!(
            a.iter().chain(b.iter()).map(|x| x).collect::<Vec<_>>()
        ));
        let seg0_names = seg_step_names(&ir, 0);
        assert!(
            seg0_names.contains(&"rebind"),
            "first segment should get a rebind when chained; got {seg0_names:?}"
        );
    }

    #[test]
    fn lower_chain_pre_chain_steps_only_in_own_segment() {
        // Steps before chain() belong only to their own segment
        let ir = lower_expr(parse_quote!(
            a.iter().map(|x| *x + 1).chain(b.iter()).collect::<Vec<_>>()
        ));
        let seg0 = seg_step_names(&ir, 0);
        let seg1 = seg_step_names(&ir, 1);
        assert!(seg0.contains(&"map"), "seg0 should have pre-chain map");
        assert!(
            !seg1.contains(&"map"),
            "seg1 should NOT have seg0's pre-chain map"
        );
    }

    // ── consumer shapes ───────────────────────────────────────────────────────

    #[test]
    fn lower_consumer_fold() {
        let ir = lower_expr(parse_quote!(v.iter().fold(0, |acc, x| acc + x)));
        assert!(matches!(ir.consumer, IrConsumer::Fold { .. }));
    }

    #[test]
    fn lower_consumer_for_each() {
        let ir = lower_expr(parse_quote!(v.iter().for_each(|x| drop(x))));
        assert!(matches!(ir.consumer, IrConsumer::ForEach { .. }));
    }

    #[test]
    fn lower_consumer_count() {
        let ir = lower_expr(parse_quote!(v.iter().count()));
        assert!(matches!(ir.consumer, IrConsumer::Count { .. }));
    }

    #[test]
    fn lower_consumer_sum() {
        let ir = lower_expr(parse_quote!(v.iter().sum()));
        assert!(matches!(ir.consumer, IrConsumer::Sum { .. }));
    }

    #[test]
    fn lower_consumer_any() {
        let ir = lower_expr(parse_quote!(v.iter().any(|x| *x > 0)));
        assert!(matches!(ir.consumer, IrConsumer::Any { .. }));
    }

    #[test]
    fn lower_consumer_all() {
        let ir = lower_expr(parse_quote!(v.iter().all(|x| *x > 0)));
        assert!(matches!(ir.consumer, IrConsumer::All { .. }));
    }

    #[test]
    fn lower_consumer_find() {
        let ir = lower_expr(parse_quote!(v.iter().find(|x| **x > 0)));
        assert!(matches!(ir.consumer, IrConsumer::Find { .. }));
    }
}
