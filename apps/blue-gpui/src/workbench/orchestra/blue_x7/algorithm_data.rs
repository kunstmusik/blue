//! Operator positions, connections and feedback from the GPL-3.0-or-later
//! Electron algorithm-svg.tsx at 42f583104. Operators are stored in DX7 order.
pub(super) struct Spec {
    pub(super) ops: [(f32, f32, bool); 6],
    pub(super) links: &'static [(usize, usize)],
    pub(super) feedback: (usize, usize),
}

#[rustfmt::skip]
pub(super) const ALGORITHMS: [Spec; 32] = [
    // Algorithm 1
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (1., 1., false), (1., 0., false)], links: &[(2, 1), (6, 5), (5, 4), (4, 3)], feedback: (6, 6) },
    // Algorithm 2
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (1., 1., false), (1., 0., false)], links: &[(2, 1), (6, 5), (5, 4), (4, 3)], feedback: (2, 2) },
    // Algorithm 3
    Spec { ops: [(0., 3., true), (0., 2., false), (0., 1., false), (1., 3., true), (1., 2., false), (1., 1., false)], links: &[(3, 2), (2, 1), (6, 5), (5, 4)], feedback: (6, 6) },
    // Algorithm 4
    Spec { ops: [(0., 3., true), (0., 2., false), (0., 1., false), (1., 3., true), (1., 2., false), (1., 1., false)], links: &[(3, 2), (2, 1), (6, 5), (5, 4)], feedback: (4, 6) },
    // Algorithm 5
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (2., 3., true), (2., 2., false)], links: &[(2, 1), (4, 3), (6, 5)], feedback: (6, 6) },
    // Algorithm 6
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (2., 3., true), (2., 2., false)], links: &[(2, 1), (4, 3), (6, 5)], feedback: (5, 6) },
    // Algorithm 7
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (2., 2., false), (2., 1., false)], links: &[(2, 1), (6, 5), (4, 3), (5, 3)], feedback: (6, 6) },
    // Algorithm 8
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (2., 2., false), (2., 1., false)], links: &[(2, 1), (6, 5), (4, 3), (5, 3)], feedback: (4, 4) },
    // Algorithm 9
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (2., 2., false), (2., 1., false)], links: &[(2, 1), (6, 5), (4, 3), (5, 3)], feedback: (2, 2) },
    // Algorithm 10
    Spec { ops: [(2., 3., true), (2., 2., false), (2., 1., false), (1., 3., true), (0., 2., false), (1., 2., false)], links: &[(3, 2), (2, 1), (5, 4), (6, 4)], feedback: (3, 3) },
    // Algorithm 11
    Spec { ops: [(2., 3., true), (2., 2., false), (2., 1., false), (1., 3., true), (0., 2., false), (1., 2., false)], links: &[(3, 2), (2, 1), (5, 4), (6, 4)], feedback: (6, 6) },
    // Algorithm 12
    Spec { ops: [(3., 3., true), (3., 2., false), (1., 3., true), (0., 2., false), (1., 2., false), (2., 2., false)], links: &[(2, 1), (4, 3), (5, 3), (6, 3)], feedback: (2, 2) },
    // Algorithm 13
    Spec { ops: [(3., 3., true), (3., 2., false), (1., 3., true), (0., 2., false), (1., 2., false), (2., 2., false)], links: &[(2, 1), (4, 3), (5, 3), (6, 3)], feedback: (6, 6) },
    // Algorithm 14
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (0., 1., false), (1., 1., false)], links: &[(2, 1), (5, 4), (6, 4), (4, 3)], feedback: (6, 6) },
    // Algorithm 15
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (0., 1., false), (1., 1., false)], links: &[(2, 1), (5, 4), (6, 4), (4, 3)], feedback: (2, 2) },
    // Algorithm 16
    Spec { ops: [(1., 3., true), (0., 2., false), (1., 2., false), (1., 1., false), (2., 2., false), (2., 1., false)], links: &[(4, 3), (6, 5), (2, 1), (3, 1), (5, 1)], feedback: (6, 6) },
    // Algorithm 17
    Spec { ops: [(1., 3., true), (0., 2., false), (1., 2., false), (1., 1., false), (2., 2., false), (2., 1., false)], links: &[(4, 3), (6, 5), (2, 1), (3, 1), (5, 1)], feedback: (2, 2) },
    // Algorithm 18
    Spec { ops: [(1., 3., true), (0., 2., false), (1., 2., false), (2., 2., false), (2., 1., false), (2., 0., false)], links: &[(6, 5), (5, 4), (2, 1), (3, 1), (4, 1)], feedback: (3, 3) },
    // Algorithm 19
    Spec { ops: [(0., 3., true), (0., 2., false), (0., 1., false), (1., 3., true), (2., 3., true), (1., 2., false)], links: &[(3, 2), (2, 1), (6, 4), (6, 5)], feedback: (6, 6) },
    // Algorithm 20
    Spec { ops: [(0., 3., true), (1., 3., true), (0., 2., false), (2.2, 3., true), (1.2, 2., false), (2.2, 2., false)], links: &[(3, 1), (3, 2), (5, 4), (6, 4)], feedback: (3, 3) },
    // Algorithm 21
    Spec { ops: [(0., 3., true), (1., 3., true), (0., 2., false), (2., 3., true), (3., 3., true), (2., 2., false)], links: &[(3, 1), (3, 2), (6, 4), (6, 5)], feedback: (3, 3) },
    // Algorithm 22
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (2., 3., true), (3., 3., true), (2., 2., false)], links: &[(2, 1), (6, 3), (6, 4), (6, 5)], feedback: (6, 6) },
    // Algorithm 23
    Spec { ops: [(0., 3., true), (1., 3., true), (1., 2., false), (2., 3., true), (3., 3., true), (2., 2., false)], links: &[(3, 2), (6, 4), (6, 5)], feedback: (6, 6) },
    // Algorithm 24
    Spec { ops: [(0., 3., true), (1., 3., true), (2., 3., true), (3., 3., true), (4., 3., true), (3., 2., false)], links: &[(6, 3), (6, 4), (6, 5)], feedback: (6, 6) },
    // Algorithm 25
    Spec { ops: [(0., 3., true), (1., 3., true), (2., 3., true), (3., 3., true), (4., 3., true), (3., 2., false)], links: &[(6, 4), (6, 5)], feedback: (6, 6) },
    // Algorithm 26
    Spec { ops: [(0., 3., true), (1., 3., true), (1., 2., false), (3., 3., true), (2., 2., false), (3., 2., false)], links: &[(3, 4), (5, 4), (6, 4)], feedback: (6, 6) },
    // Algorithm 27
    Spec { ops: [(0., 3., true), (1., 3., true), (1., 2., false), (3., 3., true), (2., 2., false), (3., 2., false)], links: &[(3, 4), (5, 4), (6, 4)], feedback: (3, 3) },
    // Algorithm 28
    Spec { ops: [(0., 3., true), (0., 2., false), (1., 3., true), (1., 2., false), (1., 1., false), (2., 3., true)], links: &[(2, 1), (5, 4), (4, 3)], feedback: (5, 5) },
    // Algorithm 29
    Spec { ops: [(0., 3., true), (1., 3., true), (2., 3., true), (2., 2., false), (3., 3., true), (3., 2., false)], links: &[(4, 3), (6, 5)], feedback: (6, 6) },
    // Algorithm 30
    Spec { ops: [(0., 3., true), (1., 3., true), (2., 3., true), (2., 2., false), (2., 1., false), (3., 3., true)], links: &[(5, 4), (4, 3)], feedback: (5, 5) },
    // Algorithm 31
    Spec { ops: [(0., 3., true), (1., 3., true), (2., 3., true), (3., 3., true), (4., 3., true), (4., 2., false)], links: &[(6, 5)], feedback: (6, 6) },
    // Algorithm 32
    Spec { ops: [(0., 3., true), (1., 3., true), (2., 3., true), (3., 3., true), (4., 3., true), (5., 3., true)], links: &[], feedback: (6, 6) },
];
