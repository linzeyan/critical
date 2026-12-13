pub struct Lu {
    n: usize,
    a: Vec<f64>,
    perm: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Singular {
    pub column: usize,
    pub null: Vec<f64>,
}

impl Lu {
    pub fn factor(mut a: Vec<f64>, n: usize) -> Result<Lu, Singular> {
        assert_eq!(a.len(), n * n);
        let scale = (0..n).map(|i| a[i * n + i].abs()).fold(0.0, f64::max);
        let tol = if scale > 0.0 { scale * 1e-9 } else { 1e-300 };
        let mut perm: Vec<usize> = (0..n).collect();
        for k in 0..n {
            let (p, best) = (k..n)
                .map(|i| (i, a[i * n + k].abs()))
                .fold((k, -1.0), |acc, x| if x.1 > acc.1 { x } else { acc });
            if best < tol {
                return Err(Singular {
                    column: k,
                    null: null_vector(&a, n, k),
                });
            }
            if p != k {
                for j in 0..n {
                    a.swap(k * n + j, p * n + j);
                }
                perm.swap(k, p);
            }
            let pivot = a[k * n + k];
            for i in k + 1..n {
                let f = a[i * n + k] / pivot;
                if f == 0.0 {
                    continue;
                }
                a[i * n + k] = f;
                for j in k + 1..n {
                    a[i * n + j] -= f * a[k * n + j];
                }
            }
        }
        Ok(Lu { n, a, perm })
    }

    pub fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = self.n;
        let mut x: Vec<f64> = self.perm.iter().map(|&p| b[p]).collect();
        for i in 0..n {
            let mut s = x[i];
            for j in 0..i {
                s -= self.a[i * n + j] * x[j];
            }
            x[i] = s;
        }
        for i in (0..n).rev() {
            let mut s = x[i];
            for j in i + 1..n {
                s -= self.a[i * n + j] * x[j];
            }
            x[i] = s / self.a[i * n + i];
        }
        x
    }
}

fn null_vector(a: &[f64], n: usize, k: usize) -> Vec<f64> {
    let mut v = vec![0.0; n];
    v[k] = 1.0;
    for i in (0..k).rev() {
        let mut s = 0.0;
        for j in i + 1..=k {
            s += a[i * n + j] * v[j];
        }
        v[i] = -s / a[i * n + i];
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matvec(a: &[f64], x: &[f64], n: usize) -> Vec<f64> {
        (0..n)
            .map(|i| (0..n).map(|j| a[i * n + j] * x[j]).sum())
            .collect()
    }

    #[test]
    fn solves_a_system_that_needs_pivoting() {
        let a = vec![0.0, 2.0, 1.0, 1.0, 1.0, 1.0, 2.0, 1.0, 3.0];
        let b = vec![5.0, 6.0, 13.0];
        let lu = Lu::factor(a.clone(), 3).unwrap();
        let x = lu.solve(&b);
        let back = matvec(&a, &x, 3);
        for (u, v) in back.iter().zip(&b) {
            assert!((u - v).abs() < 1e-12);
        }
    }

    #[test]
    fn singular_matrix_reports_a_null_vector() {
        let a = vec![1.0, 2.0, 3.0, 2.0, 4.0, 6.0, 1.0, 0.0, 1.0];
        let err = Lu::factor(a.clone(), 3).err().expect("singular");
        let r = matvec(&a, &err.null, 3);
        assert!(r.iter().all(|v| v.abs() < 1e-9), "{r:?}");
        assert!(err.null.iter().any(|v| v.abs() > 0.5));
    }
}
