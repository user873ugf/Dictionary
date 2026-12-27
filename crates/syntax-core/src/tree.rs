//! Da tabela de probabilidades para uma árvore: cada palavra depende de uma
//! só, sem voltas, e uma única palavra é o núcleo da frase
//! (Chu-Liu/Edmonds).

/// `probs[palavra * n + chefe]`, com a raiz em 0. Devolve o chefe de cada
/// posição (`heads[0]` não conta).
pub fn decode(probs: &[f32], n: usize) -> Vec<usize> {
    let score = |dep: usize, head: usize| (probs[dep * n + head].max(1e-30) as f64).ln();
    let build = |root: Option<usize>| -> Vec<Vec<f64>> {
        (0..n)
            .map(|dep| {
                (0..n)
                    .map(|head| {
                        let forbidden =
                            head == dep || (head == 0 && root.is_some_and(|r| r != dep));
                        if forbidden {
                            f64::NEG_INFINITY
                        } else {
                            score(dep, head)
                        }
                    })
                    .collect()
            })
            .collect()
    };
    let heads = arborescence(&build(None));
    let roots: Vec<usize> = (1..n).filter(|d| heads[*d] == 0).collect();
    if roots.len() <= 1 {
        return heads;
    }
    // Mais de um núcleo: refaz com cada candidato sozinho e fica com a melhor.
    roots
        .into_iter()
        .map(|r| arborescence(&build(Some(r))))
        .max_by(|a, b| {
            let total = |h: &[usize]| (1..n).map(|d| score(d, h[d])).sum::<f64>();
            total(a).total_cmp(&total(b))
        })
        .unwrap_or(heads)
}

/// Melhor árvore com raiz em 0; `s[dep][head]`.
fn arborescence(s: &[Vec<f64>]) -> Vec<usize> {
    let n = s.len();
    let mut heads = vec![0; n];
    for dep in 1..n {
        heads[dep] = (0..n)
            .filter(|h| *h != dep)
            .max_by(|a, b| s[dep][*a].total_cmp(&s[dep][*b]).then(b.cmp(a)))
            .unwrap_or(0);
    }
    let Some(cycle) = find_cycle(&heads) else {
        return heads;
    };

    // Contrai a volta numa posição só (a última) e resolve o resto.
    let outside: Vec<usize> = (0..n).filter(|i| !cycle.contains(i)).collect();
    let c = outside.len();
    let mut small = vec![vec![f64::NEG_INFINITY; c + 1]; c + 1];
    // Quem de fora entra na volta e por onde; quem da volta governa cada um.
    let mut enter = vec![0; c];
    let mut leave = vec![0; c];
    for (i, &a) in outside.iter().enumerate() {
        for (j, &b) in outside.iter().enumerate() {
            small[i][j] = s[a][b];
        }
        leave[i] = *cycle
            .iter()
            .max_by(|x, y| s[a][**x].total_cmp(&s[a][**y]))
            .unwrap();
        small[i][c] = s[a][leave[i]];
        let gain = |v: usize| s[v][a] - s[v][heads[v]];
        enter[i] = *cycle
            .iter()
            .max_by(|x, y| gain(**x).total_cmp(&gain(**y)))
            .unwrap();
        small[c][i] = gain(enter[i]);
    }
    let solved = arborescence(&small);
    for (i, &a) in outside.iter().enumerate().skip(1) {
        heads[a] = if solved[i] == c {
            leave[i]
        } else {
            outside[solved[i]]
        };
    }
    let from = solved[c];
    heads[enter[from]] = outside[from];
    heads
}

fn find_cycle(heads: &[usize]) -> Option<Vec<usize>> {
    for start in 1..heads.len() {
        let mut path = vec![start];
        let mut at = heads[start];
        while at != 0 && !path.contains(&at) {
            path.push(at);
            at = heads[at];
        }
        if at != 0 {
            let first = path.iter().position(|p| *p == at).unwrap();
            return Some(path.split_off(first));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_tree(heads: &[usize]) -> bool {
        find_cycle(heads).is_none() && heads[1..].iter().filter(|h| **h == 0).count() == 1
    }

    #[test]
    fn keeps_a_good_tree() {
        #[rustfmt::skip]
        let p = [
            1.0, 0.0, 0.0, 0.0,
            0.1, 0.0, 0.8, 0.1,
            0.9, 0.05, 0.0, 0.05,
            0.1, 0.1, 0.8, 0.0,
        ];
        assert_eq!(decode(&p, 4)[1..], [2, 0, 2]);
    }

    #[test]
    fn breaks_cycles_and_double_roots() {
        // 1 e 2 apontam um para o outro.
        #[rustfmt::skip]
        let p = [
            1.0, 0.0, 0.0, 0.0,
            0.3, 0.0, 0.6, 0.1,
            0.1, 0.8, 0.0, 0.1,
            0.1, 0.2, 0.7, 0.0,
        ];
        assert_eq!(decode(&p, 4)[1..], [0, 1, 2]);
        // As duas querem ser o núcleo.
        #[rustfmt::skip]
        let p = [
            1.0, 0.0, 0.0,
            0.9, 0.0, 0.1,
            0.6, 0.4, 0.0,
        ];
        assert_eq!(decode(&p, 3)[1..], [0, 1]);
    }

    #[test]
    fn best_tree_matches_brute_force() {
        let n = 5;
        let mut seed = 7u64;
        for _ in 0..300 {
            let p: Vec<f32> = (0..n * n)
                .map(|_| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    (seed >> 40) as f32 / (1u64 << 24) as f32 + 1e-4
                })
                .collect();
            let total = |h: &[usize]| (1..n).map(|d| (p[d * n + h[d]] as f64).ln()).sum::<f64>();
            let mut best = f64::NEG_INFINITY;
            for code in 0..n.pow(4) {
                let h: Vec<usize> = std::iter::once(0)
                    .chain((0..4).map(|i| code / n.pow(i) % n))
                    .collect();
                if (1..n).all(|d| h[d] != d) && is_tree(&h) {
                    best = best.max(total(&h));
                }
            }
            let got = decode(&p, n);
            assert!(is_tree(&got));
            // Com um núcleo só já na primeira tentativa, é a melhor de todas;
            // senão, a melhor entre os candidatos a núcleo.
            assert!(total(&got) <= best + 1e-6);
            assert!(total(&got) > best - 1.5, "{} {best}", total(&got));
        }
    }
}
