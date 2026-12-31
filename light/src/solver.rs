//! Finds a few lights whose sum comes closest to the painting, among many with known light (engine/solver.py).
use crate::bounce::dot;

/// Solves a x = b for a small symmetric matrix (Cholesky, with a hint of damping when it is nearly singular).
pub fn solve(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = b.len(); let mut l = vec![vec![0f64; n]; n]; let big = (0..n).map(|i| a[i][i]).fold(1e-300, f64::max);
    for i in 0..n { for j in 0..=i { let s = a[i][j] - (0..j).map(|k| l[i][k] * l[j][k]).sum::<f64>(); if i == j { l[i][i] = s.max(1e-12 * big).sqrt(); } else { l[i][j] = s / l[j][j]; } } }
    let mut y = vec![0f64; n]; for i in 0..n { y[i] = (b[i] - (0..i).map(|k| l[i][k] * y[k]).sum::<f64>()) / l[i][i]; } for i in (0..n).rev() { y[i] = (y[i] - (i + 1..n).map(|k| l[k][i] * y[k]).sum::<f64>()) / l[i][i]; } y
}
/// Best mix without negative lights: minimise x'Gx - 2c'x with x >= 0 (Lawson and Hanson 1974).
pub fn nnls(g: &[Vec<f64>], c: &[f64]) -> Vec<f64> {
    let n = c.len(); let mut x = vec![0f64; n]; let mut on = vec![false; n]; let tol = 1e-9 * c.iter().fold(1e-30, |a: f64, b| a.max(b.abs()));
    for _ in 0..5 * n + 10 {
        let w: Vec<f64> = (0..n).map(|i| c[i] - (0..n).map(|j| g[i][j] * x[j]).sum::<f64>()).collect(); let Some(k) = (0..n).filter(|i| !on[*i]).max_by(|a, b| w[*a].total_cmp(&w[*b])) else { break }; if w[k] <= tol { break; } on[k] = true;
        loop {
            let at: Vec<usize> = (0..n).filter(|i| on[*i]).collect(); let z = solve(&at.iter().map(|i| at.iter().map(|j| g[*i][*j]).collect()).collect::<Vec<_>>(), &at.iter().map(|i| c[*i]).collect::<Vec<_>>());
            if z.iter().all(|z| *z > 0.0) { x.fill(0.0); for (i, z) in at.iter().zip(&z) { x[*i] = *z; } break; }
            let k = at.iter().zip(&z).filter(|(_, z)| **z <= 0.0).map(|(i, z)| x[*i] / (x[*i] - z).max(1e-300)).fold(f64::INFINITY, f64::min).clamp(0.0, 1.0); for (i, z) in at.iter().zip(&z) { x[*i] += k * (z - x[*i]); }
            let mut gone = false; for i in &at { if x[*i] <= 1e-14 { on[*i] = false; x[*i] = 0.0; gone = true; } } if !gone || !on.contains(&true) { break; }
        }
    } x
}

/// Adds lights one by one, each time trying to swap earlier choices for better ones. a: light of each candidate, times the root of the weight. Returns the chosen ones and their strengths.
pub fn choose(a: &[Vec<f32>], b: &[f32], most: usize, worth: f64) -> (Vec<usize>, Vec<f64>) {
    let n = a.len(); if n == 0 { return (vec![], vec![]); } let c: Vec<f64> = a.iter().map(|a| dot(a, b) as f64).collect(); let own: Vec<f64> = a.iter().map(|a| dot(a, a) as f64).collect(); let bb = dot(b, b) as f64; let mut rows: Vec<Option<Vec<f64>>> = vec![None; n];
    let need = |s: &[usize], rows: &mut Vec<Option<Vec<f64>>>| for i in s { if rows[*i].is_none() { rows[*i] = Some(a.iter().map(|v| dot(&a[*i], v) as f64).collect()); } };
    let part = |s: &[usize], rows: &Vec<Option<Vec<f64>>>| -> Vec<Vec<f64>> { s.iter().map(|i| s.iter().map(|j| rows[*i].as_ref().unwrap()[*j]).collect()).collect() };
    let miss = |s: &[usize], rows: &mut Vec<Option<Vec<f64>>>| { need(s, rows); let t: Vec<f64> = s.iter().map(|i| c[*i]).collect(); let x = nnls(&part(s, rows), &t); (bb - t.iter().zip(&x).map(|(a, b)| a * b).sum::<f64>(), x) };
    let add = |s: &[usize], rows: &mut Vec<Option<Vec<f64>>>| -> usize {
        need(s, rows); let g = part(s, rows); let m = s.len(); let x = if m > 0 { solve(&g, &s.iter().map(|i| c[*i]).collect::<Vec<_>>()) } else { vec![] };      // the inverse once, then every candidate is quick
        let inv: Vec<Vec<f64>> = (0..m).map(|k| solve(&g, &(0..m).map(|i| (i == k) as u8 as f64).collect::<Vec<_>>())).collect(); let r: Vec<&Vec<f64>> = s.iter().map(|i| rows[*i].as_ref().unwrap()).collect(); let mut best = (0, -1.0);
        for k in 0..n { if s.contains(&k) { continue; } let mut e = c[k]; let mut d = own[k]; for i in 0..m { e -= r[i][k] * x[i]; let mut t = 0.0; for j in 0..m { t += inv[i][j] * r[j][k]; } d -= r[i][k] * t; } if e > 0.0 && d > 1e-9 * own[k] { let gain = e * e / d.max(1e-30); if gain > best.1 { best = (k, gain); } } } best.0
    };
    let (mut s, mut e, mut x): (Vec<usize>, f64, Vec<f64>) = (vec![], bb, vec![]);
    while s.len() < most {
        let mut t = s.clone(); t.push(add(&s, &mut rows)); let (mut et, mut xt) = miss(&t, &mut rows);
        for _ in 0..20 { let mut better = false; for i in 0..t.len() { let mut u = t.clone(); u.remove(i); let k = add(&u, &mut rows); u.push(k); let (eu, xu) = miss(&u, &mut rows); if eu < et * (1.0 - 1e-6) { (t, et, xt, better) = (u, eu, xu, true); break; } } if !better { break; } }
        if !s.is_empty() && e.max(0.0).sqrt() - et.max(0.0).sqrt() < worth * bb.sqrt() { break; } (s, e, x) = (t, et, xt);
    }
    let keep: Vec<usize> = (0..s.len()).filter(|i| x[*i] > 0.0).collect(); (keep.iter().map(|i| s[*i]).collect(), keep.iter().map(|i| x[*i]).collect())
}
