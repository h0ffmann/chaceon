// SPDX-License-Identifier: MPL-2.0
//! WW3@c0eacbc4 w3triamd.F90 READMSH, SPATIAL_GRID, NVECTRI and SETUGIOBP.
//! Regional Gmsh 2 ASCII meshes with contiguous, one-based vertex numbers.
use std::collections::HashMap;

#[derive(Default)]
pub(crate) struct Mesh {
    pub xy: Vec<[f64; 2]>,
    pub triangles: Vec<[usize; 3]>,
    pub area: Vec<f64>,
    pub lengths: Vec<[f64; 3]>,
    pub normals: Vec<[f64; 6]>,
    pub status: Vec<i16>,
    pub directions: Vec<u8>,
    pub max_conn: i32,
    pub solver: Vec<u8>,
}

impl Mesh {
    pub fn read(path: &str, scale: f32, depth: &mut Vec<f32>) -> Self {
        let input = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
        let mut lines = input.lines().map(str::trim);
        assert_eq!(lines.next(), Some("$MeshFormat"));
        let mut fmt = lines.next().unwrap().split_whitespace();
        assert!(fmt.next().unwrap().starts_with('2') && fmt.next() == Some("0"));
        assert!(lines.any(|l| l == "$Nodes"));
        let n = lines.next().unwrap().parse::<usize>().unwrap();
        let mut m = Self::default();
        for id in 1..=n {
            let mut v = lines.next().unwrap().split_whitespace();
            assert_eq!(v.next().unwrap().parse::<usize>().unwrap(), id);
            m.xy.push(std::array::from_fn(|_| v.next().unwrap().parse().unwrap()));
            depth.push(scale * v.next().unwrap().parse::<f32>().unwrap());
        }
        assert!(lines.any(|l| l == "$Elements"));
        let ne = lines.next().unwrap().parse::<usize>().unwrap();
        let mut edges = HashMap::new();
        let mut counts = vec![0; n];
        for _ in 0..ne {
            let v: Vec<usize> = lines
                .next()
                .unwrap()
                .split_whitespace()
                .map(|s| s.parse().unwrap())
                .collect();
            if v[1] == 15 || v[1] == 1 {
                continue;
            }
            assert_eq!(v[1], 2, "expected triangular elements");
            let mut t: [usize; 3] = std::array::from_fn(|i| v[3 + v[2] + i] - 1);
            let [a, b, c] = t.map(|i| m.xy[i]);
            assert!(
                (a[0] - b[0]).abs() < 180.
                    && (a[0] - c[0]).abs() < 180.
                    && (b[0] - c[0]).abs() < 180.,
                "periodic mesh"
            );
            let mut area =
                ((b[1] - a[1]) * (a[0] - c[0]) + (c[1] - a[1]) * (b[0] - a[0])) as f32 * 0.5;
            if area < f32::MIN_POSITIVE {
                t.swap(1, 2);
                area = -area;
            }
            m.triangles.push(t);
            m.area.push(area as f64);
            let mut normals = [0.; 6];
            let mut lengths = [0.; 3];
            for i in 0..3 {
                counts[t[i]] += 1;
                let (j, k) = (t[(i + 1) % 3], t[(i + 2) % 3]);
                *edges.entry((j.min(k), j.max(k))).or_insert(0) += 1;
                let dx = m.xy[k][0] - m.xy[j][0];
                let dy = m.xy[k][1] - m.xy[j][1];
                lengths[i] = (dx * dx + dy * dy).sqrt();
                normals[2 * i] = -dy;
                normals[2 * i + 1] = dx;
            }
            m.lengths.push(lengths);
            m.normals.push(normals);
        }
        m.max_conn = *counts.iter().max().unwrap();
        m.status = vec![1; n];
        for ((j, k), count) in edges {
            if count == 1 {
                m.status[j] = 0;
                m.status[k] = 0;
            }
        }
        m
    }

    pub fn boundaries(&mut self, sta: &[i32], cos: &[f32], sin: &[f32]) {
        let nth = cos.len();
        self.directions = vec![0; nth * sta.len()];
        for (i, &s) in sta.iter().enumerate() {
            if s == 2 {
                self.status[i] = 2;
            }
        }
        let tiny = f32::MIN_POSITIVE as f64;
        for (t, n) in self.triangles.iter().zip(&self.normals) {
            for i in 0..3 {
                let ip = t[i];
                let a = 2 * ((i + 2) % 3);
                let b = 2 * ((i + 1) % 3);
                for j in 0..nth {
                    let (x, y) = (cos[j] as f64, sin[j] as f64);
                    if self.status[ip] != 0
                        || (tiny - n[a + 1] * y - n[a] * x > 0.
                            && tiny - n[b + 1] * y - n[b] * x > 0.)
                    {
                        self.directions[ip * nth + j] = 1;
                    }
                }
            }
        }
    }
}
