#[cfg(test)]
mod tests {
    use iter_expand_macro::fuse;

    use super::*;
    #[test]
    fn test_chain() {
        let a = vec![1, 2, 3];
        let b = vec![4, 5, 6];
        let c = vec![7, 8, 9];
        let f = |x: &i32| *x + 1;
        let g = |x: &i32| (*x) * 2;
        let h = |x: i32| x / 2;
        let k = |x: &i32| x * x;
        let j = |x: i32| x + 7;
        let expected = a
            .iter()
            .map(f)
            .chain(b.iter().map(g))
            .map(h)
            .chain(c.iter().map(k))
            .map(j)
            .collect::<Vec<i32>>();
        let got: Vec<i32> = fuse!(
            a.iter()
                .map(f)
                .chain(b.iter().map(g))
                .map(h)
                .chain(c.iter().map(k))
                .map(j)
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
    }

    // ── map ───────────────────────────────────────────────────────────────────
    #[test]
    fn test_map_collect() {
        macro_rules! mul_two {
            ($x: expr) => {
                *$x * 2
            };
        }
        let v = vec![1, 2, 3];
        let expected: Vec<i32> = v.iter().map(|&x| x * 2).collect();
        let got = fuse!(
            v.iter()
                .map(
                    #[mac]
                    mul_two
                )
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
    }

    // ── filter ────────────────────────────────────────────────────────────────

    #[test]
    fn test_filter_collect() {
        let v = vec![1, 2, 3, 4, 5];
        let expected: Vec<i32> = v.clone().into_iter().filter(|&x| x % 2 == 0).collect();
        let v = v.into_iter();
        let got: Vec<i32> = fuse!(v.filter(|&x| x % 2 == 0).collect());
        assert_eq!(got, expected);
    }

    // ── map + filter ──────────────────────────────────────────────────────────

    #[test]
    fn test_map_filter_collect() {
        let v = vec![1, 2, 3, 4, 5];
        let expected: Vec<i32> = v.iter().map(|&x| x * 3).filter(|&x| x > 6).collect();
        let got = fuse!(
            v.iter()
                .map(|&x| x * 3)
                .filter(|&x| x > 6)
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
    }

    // ── fold ──────────────────────────────────────────────────────────────────
    #[test]
    fn hi() {
        (|&x| x * 2)(&0i32);
    }
    #[test]
    fn test_fold_sum() {
        let v = vec![1, 2, 3, 4, 5];
        let expected = v.iter().fold(0i32, |acc, &x| acc + x);
        let got = fuse!(v.iter().fold(0i32, |acc, &x| acc + x));
        assert_eq!(got, expected);
    }

    // ── for_each ──────────────────────────────────────────────────────────────

    #[test]
    fn test_for_each() {
        let v = vec![1, 2, 3];
        let mut baseline = Vec::new();
        v.iter().for_each(|&x| baseline.push(x * 10));
        let mut got = Vec::new();
        fuse!(v.iter().for_each(|&x| got.push(x * 10)));
        assert_eq!(got, baseline);
    }

    // ── count ─────────────────────────────────────────────────────────────────

    #[test]
    fn test_count() {
        let v = vec![1, 2, 3, 4, 5];
        let expected = v.iter().filter(|&&x| x > 2).count();
        let got = fuse!(v.iter().filter(|&&x| x > 2).count());
        assert_eq!(got, expected);
    }

    // ── sum ───────────────────────────────────────────────────────────────────

    #[test]
    fn test_sum() {
        let v = vec![1i32, 2, 3, 4, 5];
        let expected: i32 = v.iter().copied().sum();
        let got: i32 = fuse!(v.iter().copied().sum());
        assert_eq!(got, expected);
    }

    // ── take ──────────────────────────────────────────────────────────────────

    #[test]
    fn test_take() {
        let v = vec![10, 20, 30, 40, 50];
        let expected: Vec<i32> = v.iter().copied().take(3).collect();
        let got = fuse!(v.iter().copied().take(3).collect::<Vec<i32>>());
        assert_eq!(got, expected);
    }

    // ── skip ──────────────────────────────────────────────────────────────────

    #[test]
    fn test_skip() {
        let v = vec![10, 20, 30, 40, 50];
        let expected: Vec<i32> = v.iter().copied().skip(2).collect();
        let got = fuse!(v.iter().copied().skip(2).collect::<Vec<i32>>());
        assert_eq!(got, expected);
    }

    // ── skip + take ───────────────────────────────────────────────────────────

    #[test]
    fn test_skip_take() {
        let v: Vec<i32> = (0..20).collect();
        let expected: Vec<i32> = v.iter().copied().skip(3).take(4).collect();
        let got = fuse!(v.iter().copied().skip(3).take(4).collect::<Vec<i32>>());
        assert_eq!(got, expected);
    }

    // ── enumerate ─────────────────────────────────────────────────────────────

    #[test]
    fn test_enumerate_collect() {
        let v = vec!["a", "b", "c"];
        let expected: Vec<(usize, &&str)> = v.iter().enumerate().collect();
        let got = fuse!(v.iter().enumerate().collect::<Vec<(usize, &&str)>>());
        assert_eq!(got, expected);
    }

    // ── flat_map ──────────────────────────────────────────────────────────────

    #[test]
    fn test_flat_map_collect() {
        macro_rules! iter_copied {
            ($iterator: expr) => {
                $iterator.iter().copied()
            };
        }
        let v = vec![vec![1i32, 2], vec![3, 4], vec![5]];
        let expected: Vec<i32> = v.iter().flat_map(|inner| inner.iter().copied()).collect();
        let got = fuse!(
            v.iter()
                .flat_map(
                    #[mac]
                    iter_copied
                )
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
    }

    // ── flatten ───────────────────────────────────────────────────────────────

    #[test]
    fn test_flatten_collect() {
        let v = vec![vec![1i32, 2], vec![3, 4]];
        let expected: Vec<i32> = v.iter().flatten().copied().collect();
        let got = fuse!(v.iter().flatten().copied().collect::<Vec<i32>>());
        assert_eq!(got, expected);
    }

    // ── chain ─────────────────────────────────────────────────────────────────
    // Steps inside chain()'s argument are that arm's private steps.
    // Steps after chain() in the outer pipeline are broadcast to all open arms.
    // So `a.copied().chain(b.copied()).collect()` expands to:
    //   loop over a: copied → push
    //   loop over b: copied → push
    /*
        #[test]
        fn test_chain_collect() {
            let a = vec![1i32, 2, 3];
            let b = vec![4i32, 5, 6];
            let expected: Vec<i32> = a.iter().copied().chain(b.iter().copied()).collect();
            // Both .copied() calls are now transparent — each is the private step
            // of its own arm, parsed from inside the chain argument.
            let got = fuse!(a
                .iter()
                .copied()
                .chain(b.iter().copied())
                .collect::<Vec<i32>>());
            assert_eq!(got, expected);
        }
    */
    #[test]
    fn test_chain_per_arm_map() {
        // a gets *2, b gets *10, then both get +1 and are collected.
        // chain(b.iter().map(...)) is now transparent — map(g) is b's private step.
        let a = vec![1i32, 2, 3];
        let b = vec![4i32, 5];
        let expected: Vec<i32> = a
            .iter()
            .map(|&x| x * 2)
            .chain(b.iter().map(|&x| x * 10))
            .map(|x| x + 1)
            .collect();
        let got = fuse!(
            a.iter()
                .map(|&x| x * 2)
                .chain(b.iter().map(|&x| x * 10))
                .map(|x| x + 1)
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
        {
            let mut __v5: Vec<i32> = Vec::new();
            '__fuse_loop: {
                for __v0 in a.iter() {
                    let __v1 = (|&x| x * 2)(__v0);
                    let __v3 = __v1; //unnecessary
                    let __v4 = (|x| x + 1)(__v1);
                    __v5.push(__v4);
                }
                for __v0 in b.iter() {
                    let __v2 = (|&x| x * 10)(__v0);
                    let __v3 = __v2; //unnecessary
                    let __v4 = (|x| x + 1)(__v2);
                    __v5.push(__v4);
                }
            }
            __v5
        };
    }

    // ── any ───────────────────────────────────────────────────────────────────

    #[test]
    fn test_any_true() {
        let v = vec![1, 2, 3, 4, 5];
        let expected = v.iter().any(|&x| x == 3);
        let got = fuse!(v.iter().any(|x: &i32| *x == 3));
        assert_eq!(got, expected);
    }

    #[test]
    fn test_any_false() {
        let v = vec![1, 2, 3];
        let expected = v.iter().any(|&x| x > 10);
        let got = fuse!(v.iter().any(|x: &i32| *x > 10));
        assert_eq!(got, expected);
    }

    // ── all ───────────────────────────────────────────────────────────────────

    #[test]
    fn test_all_true() {
        let v = vec![2, 4, 6];
        let expected = v.iter().all(|&x| x % 2 == 0);
        let got = fuse!(v.iter().all(|&x| x % 2 == 0));
        assert_eq!(got, expected);
    }

    #[test]
    fn test_all_false() {
        let v = vec![2, 3, 6];
        let expected = v.iter().all(|&x| x % 2 == 0);
        let got = fuse!(v.iter().all(|&x| x % 2 == 0));
        assert_eq!(got, expected);
    }

    // ── find ──────────────────────────────────────────────────────────────────

    #[test]
    fn test_find_some() {
        let v = vec![1i32, 2, 3, 4];
        let expected = v.iter().copied().find(|&x| x > 2);
        let got = fuse!(v.iter().copied().find(|&x| x > 2));
        assert_eq!(got, expected);
    }

    #[test]
    fn test_find_none() {
        let v = vec![1i32, 2, 3];
        let expected = v.iter().copied().find(|&x| x > 10);
        let got = fuse!(v.iter().copied().find(|&x| x > 10));
        assert_eq!(got, expected);
    }

    // ── composed pipeline ─────────────────────────────────────────────────────

    #[test]
    fn test_complex_pipeline() {
        let v: Vec<i32> = (0..20).collect();
        let expected: Vec<i32> = v
            .iter()
            .copied()
            .filter(|&x| x % 2 == 0)
            .map(|x| x * x)
            .skip(2)
            .take(4)
            .collect();
        let got = fuse!(
            v.iter()
                .copied()
                .filter(|&x| x % 2 == 0)
                .map(|x| x * x)
                .skip(2)
                .take(4)
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
    }

    // ── flat_map with inner iterator expression ────────────────────────────────

    #[test]
    fn test_nested_flat_map() {
        macro_rules! filter_mapping {
            ($row: expr) => {
                $row.iter().copied().filter(move |&x| x % 2 != 0)
            };
        }
        let matrix = vec![vec![1i32, 2, 3], vec![4, 5, 6]];
        let expected: Vec<i32> = matrix
            .iter()
            .flat_map(|row| row.iter().copied().filter(|&x| x % 2 != 0))
            .collect();
        // The inner filter closure must be `move` so it doesn't try to borrow
        // `row` beyond its lifetime when returned from flat_map.
        let got = fuse!(
            matrix
                .iter()
                .flat_map(
                    #[mac]
                    filter_mapping
                )
                .collect::<Vec<i32>>()
        );
        assert_eq!(got, expected);
    }
}
