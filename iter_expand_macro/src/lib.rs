/// Deforest and fuse an iterator method chain.
///
/// # Example
/// ```rust
/// use fuse_iter::fuse;
///
/// let v = vec![1, 2, 3, 4, 5];
/// let result = fuse!(v.iter().filter(|&&x| x > 2).map(|&x| x * 10).collect::<Vec<_>>());
/// assert_eq!(result, vec![30, 40, 50]);
/// ```
///
/// The macro expands to an equivalent block that uses only `for` loops —
/// no `Iterator` trait methods, no `next()` calls, no intermediate
/// allocations for the pipeline itself.
#[proc_macro]
pub fn fuse(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    iter_expand_core::fuse(input.into()).into()
}
