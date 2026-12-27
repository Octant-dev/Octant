/**
 * @file    vec.h
 * @brief   Vectors and attitude quaternions, double precision.
 *
 * A quaternion here turns body axes (x forward, y right, z down) into the
 * inertial frame: Earth's centre, z through the north pole, x through the
 * Greenwich meridian at time zero.
 *
 * Copyright (c) 2026 Arturo de los Rios.
 * Licensed under MIT OR Apache-2.0; see LICENSE-MIT and LICENSE-APACHE.
 */
#ifndef VEC_H
#define VEC_H

#include <math.h>

typedef struct { double x, y, z; } Vec3;
typedef struct { double w, x, y, z; } Quat;

static inline Vec3 V3(double x, double y, double z) { Vec3 r; r.x = x; r.y = y; r.z = z; return r; }
static inline Vec3 V3_Add(Vec3 a, Vec3 b) { return V3(a.x + b.x, a.y + b.y, a.z + b.z); }
static inline Vec3 V3_Sub(Vec3 a, Vec3 b) { return V3(a.x - b.x, a.y - b.y, a.z - b.z); }
static inline Vec3 V3_Scale(Vec3 a, double k) { return V3(a.x * k, a.y * k, a.z * k); }
static inline double V3_Dot(Vec3 a, Vec3 b) { return (a.x * b.x) + (a.y * b.y) + (a.z * b.z); }
static inline Vec3 V3_Cross(Vec3 a, Vec3 b)
{
    return V3((a.y * b.z) - (a.z * b.y), (a.z * b.x) - (a.x * b.z), (a.x * b.y) - (a.y * b.x));
}
static inline double V3_Len(Vec3 a) { return sqrt(V3_Dot(a, a)); }
static inline Vec3 V3_Unit(Vec3 a) { const double l = V3_Len(a); return (l > 1e-12) ? V3_Scale(a, 1.0 / l) : V3(1.0, 0.0, 0.0); }
static inline double Clamp(double v, double lo, double hi) { return (v < lo) ? lo : ((v > hi) ? hi : v); }

static inline Quat Q_Mul(Quat a, Quat b)
{
    Quat r;
    r.w = (a.w * b.w) - (a.x * b.x) - (a.y * b.y) - (a.z * b.z);
    r.x = (a.w * b.x) + (a.x * b.w) + (a.y * b.z) - (a.z * b.y);
    r.y = (a.w * b.y) - (a.x * b.z) + (a.y * b.w) + (a.z * b.x);
    r.z = (a.w * b.z) + (a.x * b.y) - (a.y * b.x) + (a.z * b.w);
    return r;
}
static inline Quat Q_Conj(Quat a) { a.x = -a.x; a.y = -a.y; a.z = -a.z; return a; }
static inline Vec3 Q_Rotate(Quat q, Vec3 v)
{
    const Vec3 u = V3(q.x, q.y, q.z);
    const Vec3 t = V3_Scale(V3_Cross(u, v), 2.0);
    return V3_Add(V3_Add(v, V3_Scale(t, q.w)), V3_Cross(u, t));
}
Quat Q_Step(Quat q, Vec3 turn);                 /* turned by a small body angle, normalised  */
Quat Q_FromAxes(Vec3 x, Vec3 y, Vec3 z);        /* the attitude whose body axes are x, y, z  */

#endif /* VEC_H */
