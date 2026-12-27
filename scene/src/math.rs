//! # Math
//!
//! Vectors, turns and matrices in single precision, columns first.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/math.rs` | Scene | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Vec3`], [`Mat`], [`Turn`] | type | three numbers; a 4 by 4 matrix, columns first; a quaternion w, x, y, z |
//! | `mul`, `place`, `rotation`, `shift`, `about` | fn | products of matrices and the matrices of a node, a turn and a shift |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// A point or a direction.
pub(crate) type Vec3 = [f32; 3];
/// A 4 by 4 matrix, columns first.
pub(crate) type Mat = [f32; 16];
/// A quaternion: w, x, y, z.
pub(crate) type Turn = [f32; 4];

/// A matrix that puts every point in one place, so nothing is drawn.
pub(crate) const GONE: Mat = [0.0; 16];

/// `a` after `b`.
pub(crate) fn mul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}
/// The matrix with these axes and this origin.
pub(crate) fn frame(axes: [Vec3; 3], at: Vec3) -> Mat {
    let [x, y, z] = axes;
    [
        x[0], x[1], x[2], 0.0, y[0], y[1], y[2], 0.0, z[0], z[1], z[2], 0.0, at[0], at[1], at[2],
        1.0,
    ]
}
/// A node's matrix: scaled, turned, then moved.
pub(crate) fn place(at: Vec3, turn: Turn, scale: Vec3) -> Mat {
    let [x, y, z] = [0, 1, 2].map(|k| {
        let mut axis = [0.0; 3];
        axis[k] = scale[k];
        rotate(turn, axis)
    });
    frame([x, y, z], at)
}
/// A shift.
pub(crate) fn shift(at: Vec3) -> Mat {
    place(at, [1.0, 0.0, 0.0, 0.0], [1.0; 3])
}
/// A turn by `degrees` about `axis`.
pub(crate) fn about(axis: Vec3, degrees: f32) -> Mat {
    let (s, c) = (degrees.to_radians() * 0.5).sin_cos();
    let a = unit(axis);
    place([0.0; 3], [c, a[0] * s, a[1] * s, a[2] * s], [1.0; 3])
}
/// `v` turned by `q`.
pub(crate) fn rotate(q: Turn, v: Vec3) -> Vec3 {
    let u = [q[1], q[2], q[3]];
    let t = cross(u, v).map(|c| 2.0 * c);
    add(add(v, t.map(|c| c * q[0])), cross(u, t))
}
/// A point through a matrix.
pub(crate) fn point(m: &Mat, p: Vec3) -> Vec3 {
    std::array::from_fn(|i| m[i] * p[0] + m[i + 4] * p[1] + m[i + 8] * p[2] + m[i + 12])
}
/// A direction through a matrix.
pub(crate) fn direction(m: &Mat, d: Vec3) -> Vec3 {
    std::array::from_fn(|i| m[i] * d[0] + m[i + 4] * d[1] + m[i + 8] * d[2])
}
/// The sum.
pub(crate) fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
/// The difference.
pub(crate) fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
/// The dot product.
pub(crate) fn dot(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
/// The cross product.
pub(crate) fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
/// The same direction, one long; one without a length points up.
pub(crate) fn unit(a: Vec3) -> Vec3 {
    let length = dot(a, a).sqrt();
    if length > 1e-9 {
        a.map(|v| v / length)
    } else {
        [0.0, 1.0, 0.0]
    }
}
