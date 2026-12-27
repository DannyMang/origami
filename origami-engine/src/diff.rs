pub fn diff<T: PartialEq>(a: &[T], b: &[T]) -> Vec<(Option<usize>, Option<usize>)> {
    let head = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    let (x, y) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let (n, m) = (x.len() as isize, y.len() as isize);
    let at = |k: isize| (k + n + m) as usize;
    let far = n == 0 || m == 0 || n + m > 1 << 20;
    let (mut v, mut trace, mut kept) = (vec![0isize; if far { 0 } else { 2 * (n + m) as usize + 2 }], vec![], 0);
    'walk: for d in 0..=n + m {
        let (lo, hi) = ((n + m - d - 1).max(0) as usize, at(d + 1));
        kept += hi - lo + 1;
        if far || kept > 1 << 22 {
            trace.clear();
            break;
        }
        trace.push((lo, v[lo..=hi].to_vec()));
        for k in (-d..=d).step_by(2) {
            let mut i = if k == -d || k != d && v[at(k - 1)] < v[at(k + 1)] {
                v[at(k + 1)]
            } else {
                v[at(k - 1)] + 1
            };
            let mut j = i - k;
            while i < n && j < m && x[i as usize] == y[j as usize] {
                (i, j) = (i + 1, j + 1);
            }
            v[at(k)] = i;
            if i >= n && j >= m {
                break 'walk;
            }
        }
    }
    let mut mid = vec![];
    let (mut i, mut j) = (n, m);
    for (d, (lo, v)) in trace.iter().enumerate().rev() {
        let get = |k: isize| v[at(k) - lo];
        let (d, k) = (d as isize, i - j);
        let p = if k == -d || k != d && get(k - 1) < get(k + 1) {
            k + 1
        } else {
            k - 1
        };
        let (pi, pj) = (get(p), get(p) - p);
        while i > pi && j > pj {
            (i, j) = (i - 1, j - 1);
            mid.push((Some(i), Some(j)));
        }
        if d > 0 && i == pi {
            j -= 1;
            mid.push((None, Some(j)));
        } else if d > 0 {
            i -= 1;
            mid.push((Some(i), None));
        }
    }
    if trace.is_empty() {
        mid = (0..m)
            .rev()
            .map(|j| (None, Some(j)))
            .chain((0..n).rev().map(|i| (Some(i), None)))
            .collect();
    }
    let shift = |o: Option<isize>| o.map(|o| o as usize + head);
    (0..head)
        .map(|i| (Some(i), Some(i)))
        .chain(mid.into_iter().rev().map(|(i, j)| (shift(i), shift(j))))
        .chain((0..tail).map(|t| (Some(a.len() - tail + t), Some(b.len() - tail + t))))
        .collect()
}
