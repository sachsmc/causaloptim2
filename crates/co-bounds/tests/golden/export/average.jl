# Bounds exported by causaloptim2 VERSION from a bound result (schema 1.1.0).
# Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
# Sharpness: valid, sharpness not guaranteed (covariate_average_valid, covariate_average_sharp_iff_uniform)
# Bounds: weighted sums of stratum bounds.
# Provenance: model hash sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8
# Solved by: causaloptim2 0.1.0 (backend cddlib)
#
# Observables (positional arguments, in this order; identifier = meaning [display form]):
#   p_S_0               P(S = 0)   [p[S=0]]
#   p_X_0_Y_0__S_0_Z_0  P(X = 0, Y = 0 | S = 0, Z = 0)   [p[X=0,Y=0|S=0,Z=0]]
#   p_X_1_Y_0__S_0_Z_0  P(X = 1, Y = 0 | S = 0, Z = 0)   [p[X=1,Y=0|S=0,Z=0]]
#   p_X_0_Y_1__S_0_Z_0  P(X = 0, Y = 1 | S = 0, Z = 0)   [p[X=0,Y=1|S=0,Z=0]]
#   p_X_1_Y_1__S_0_Z_0  P(X = 1, Y = 1 | S = 0, Z = 0)   [p[X=1,Y=1|S=0,Z=0]]
#   p_X_0_Y_0__S_0_Z_1  P(X = 0, Y = 0 | S = 0, Z = 1)   [p[X=0,Y=0|S=0,Z=1]]
#   p_X_1_Y_0__S_0_Z_1  P(X = 1, Y = 0 | S = 0, Z = 1)   [p[X=1,Y=0|S=0,Z=1]]
#   p_X_0_Y_1__S_0_Z_1  P(X = 0, Y = 1 | S = 0, Z = 1)   [p[X=0,Y=1|S=0,Z=1]]
#   p_X_1_Y_1__S_0_Z_1  P(X = 1, Y = 1 | S = 0, Z = 1)   [p[X=1,Y=1|S=0,Z=1]]
#   p_S_1               P(S = 1)   [p[S=1]]
#   p_X_0_Y_0__S_1_Z_0  P(X = 0, Y = 0 | S = 1, Z = 0)   [p[X=0,Y=0|S=1,Z=0]]
#   p_X_1_Y_0__S_1_Z_0  P(X = 1, Y = 0 | S = 1, Z = 0)   [p[X=1,Y=0|S=1,Z=0]]
#   p_X_0_Y_1__S_1_Z_0  P(X = 0, Y = 1 | S = 1, Z = 0)   [p[X=0,Y=1|S=1,Z=0]]
#   p_X_1_Y_1__S_1_Z_0  P(X = 1, Y = 1 | S = 1, Z = 0)   [p[X=1,Y=1|S=1,Z=0]]
#   p_X_0_Y_0__S_1_Z_1  P(X = 0, Y = 0 | S = 1, Z = 1)   [p[X=0,Y=0|S=1,Z=1]]
#   p_X_1_Y_0__S_1_Z_1  P(X = 1, Y = 0 | S = 1, Z = 1)   [p[X=1,Y=0|S=1,Z=1]]
#   p_X_0_Y_1__S_1_Z_1  P(X = 0, Y = 1 | S = 1, Z = 1)   [p[X=0,Y=1|S=1,Z=1]]
#   p_X_1_Y_1__S_1_Z_1  P(X = 1, Y = 1 | S = 1, Z = 1)   [p[X=1,Y=1|S=1,Z=1]]
#
# Testable implications (checked by the _check function):
#   p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1 >= 0
#   p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1 >= 0
#   1 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 >= 0
#   1 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 >= 0
#   p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1 >= 0
#   p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1 >= 0
#   1 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 >= 0
#   1 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 >= 0
#
# Functions: bounds_lower, bounds_upper, bounds_check (scalar; broadcast with `.`) and bounds(data).

const bounds_observables = [
    "p_S_0",
    "p_X_0_Y_0__S_0_Z_0",
    "p_X_1_Y_0__S_0_Z_0",
    "p_X_0_Y_1__S_0_Z_0",
    "p_X_1_Y_1__S_0_Z_0",
    "p_X_0_Y_0__S_0_Z_1",
    "p_X_1_Y_0__S_0_Z_1",
    "p_X_0_Y_1__S_0_Z_1",
    "p_X_1_Y_1__S_0_Z_1",
    "p_S_1",
    "p_X_0_Y_0__S_1_Z_0",
    "p_X_1_Y_0__S_1_Z_0",
    "p_X_0_Y_1__S_1_Z_0",
    "p_X_1_Y_1__S_1_Z_0",
    "p_X_0_Y_0__S_1_Z_1",
    "p_X_1_Y_0__S_1_Z_1",
    "p_X_0_Y_1__S_1_Z_1",
    "p_X_1_Y_1__S_1_Z_1",
]
const bounds_model_hash = "sha256:5207d63fe39b2482c6d14d534520b29283c5583a2d5bc455ab7260ea36ef0ca8"

"""
    bounds_lower(p_S_0, p_X_0_Y_0__S_0_Z_0, p_X_1_Y_0__S_0_Z_0, p_X_0_Y_1__S_0_Z_0, p_X_1_Y_1__S_0_Z_0, p_X_0_Y_0__S_0_Z_1, p_X_1_Y_0__S_0_Z_1, p_X_0_Y_1__S_0_Z_1, p_X_1_Y_1__S_0_Z_1, p_S_1, p_X_0_Y_0__S_1_Z_0, p_X_1_Y_0__S_1_Z_0, p_X_0_Y_1__S_1_Z_0, p_X_1_Y_1__S_1_Z_0, p_X_0_Y_0__S_1_Z_1, p_X_1_Y_0__S_1_Z_1, p_X_0_Y_1__S_1_Z_1, p_X_1_Y_1__S_1_Z_1)

Lower bound: a weighted sum of stratum bounds. Scalar arguments; broadcast with `bounds_lower.(...)` or use `bounds(data)`.
"""
function bounds_lower(
    p_S_0,
    p_X_0_Y_0__S_0_Z_0,
    p_X_1_Y_0__S_0_Z_0,
    p_X_0_Y_1__S_0_Z_0,
    p_X_1_Y_1__S_0_Z_0,
    p_X_0_Y_0__S_0_Z_1,
    p_X_1_Y_0__S_0_Z_1,
    p_X_0_Y_1__S_0_Z_1,
    p_X_1_Y_1__S_0_Z_1,
    p_S_1,
    p_X_0_Y_0__S_1_Z_0,
    p_X_1_Y_0__S_1_Z_0,
    p_X_0_Y_1__S_1_Z_0,
    p_X_1_Y_1__S_1_Z_0,
    p_X_0_Y_0__S_1_Z_1,
    p_X_1_Y_0__S_1_Z_1,
    p_X_0_Y_1__S_1_Z_1,
    p_X_1_Y_1__S_1_Z_1,
)
    return float((p_S_0 == 0 ? 0 : p_S_0 * (max(-p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - 2.0*p_X_0_Y_1__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - 2.0*p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_1, p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1, -p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, -p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + (p_S_1 == 0 ? 0 : p_S_1 * (max(-p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - 2.0*p_X_0_Y_1__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - 2.0*p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_1, p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1, -p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, -p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1))))
end

"""
    bounds_upper(p_S_0, p_X_0_Y_0__S_0_Z_0, p_X_1_Y_0__S_0_Z_0, p_X_0_Y_1__S_0_Z_0, p_X_1_Y_1__S_0_Z_0, p_X_0_Y_0__S_0_Z_1, p_X_1_Y_0__S_0_Z_1, p_X_0_Y_1__S_0_Z_1, p_X_1_Y_1__S_0_Z_1, p_S_1, p_X_0_Y_0__S_1_Z_0, p_X_1_Y_0__S_1_Z_0, p_X_0_Y_1__S_1_Z_0, p_X_1_Y_1__S_1_Z_0, p_X_0_Y_0__S_1_Z_1, p_X_1_Y_0__S_1_Z_1, p_X_0_Y_1__S_1_Z_1, p_X_1_Y_1__S_1_Z_1)

Upper bound: a weighted sum of stratum bounds. Scalar arguments; broadcast with `bounds_upper.(...)` or use `bounds(data)`.
"""
function bounds_upper(
    p_S_0,
    p_X_0_Y_0__S_0_Z_0,
    p_X_1_Y_0__S_0_Z_0,
    p_X_0_Y_1__S_0_Z_0,
    p_X_1_Y_1__S_0_Z_0,
    p_X_0_Y_0__S_0_Z_1,
    p_X_1_Y_0__S_0_Z_1,
    p_X_0_Y_1__S_0_Z_1,
    p_X_1_Y_1__S_0_Z_1,
    p_S_1,
    p_X_0_Y_0__S_1_Z_0,
    p_X_1_Y_0__S_1_Z_0,
    p_X_0_Y_1__S_1_Z_0,
    p_X_1_Y_1__S_1_Z_0,
    p_X_0_Y_0__S_1_Z_1,
    p_X_1_Y_0__S_1_Z_1,
    p_X_0_Y_1__S_1_Z_1,
    p_X_1_Y_1__S_1_Z_1,
)
    return float((p_S_0 == 0 ? 0 : p_S_0 * (min(2.0 - p_X_0_Y_0__S_0_Z_0 - 2.0*p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1.0 + p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1 + p_X_1_Y_0__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_1, 2.0 - p_X_0_Y_0__S_0_Z_1 - 2.0*p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1.0 + p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0 - 2.0*p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1, 1.0 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_0, 1.0 - p_X_0_Y_1__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1, 1.0 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0, 1.0 - p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_1))) + (p_S_1 == 0 ? 0 : p_S_1 * (min(2.0 - p_X_0_Y_0__S_1_Z_0 - 2.0*p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1.0 + p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1 + p_X_1_Y_0__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_1, 2.0 - p_X_0_Y_0__S_1_Z_1 - 2.0*p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1.0 + p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0 - 2.0*p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1, 1.0 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_0, 1.0 - p_X_0_Y_1__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1, 1.0 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0, 1.0 - p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_1))))
end

"""
    bounds_check(p_S_0, p_X_0_Y_0__S_0_Z_0, p_X_1_Y_0__S_0_Z_0, p_X_0_Y_1__S_0_Z_0, p_X_1_Y_1__S_0_Z_0, p_X_0_Y_0__S_0_Z_1, p_X_1_Y_0__S_0_Z_1, p_X_0_Y_1__S_0_Z_1, p_X_1_Y_1__S_0_Z_1, p_S_1, p_X_0_Y_0__S_1_Z_0, p_X_1_Y_0__S_1_Z_0, p_X_0_Y_1__S_1_Z_0, p_X_1_Y_1__S_1_Z_0, p_X_0_Y_0__S_1_Z_1, p_X_1_Y_0__S_1_Z_1, p_X_0_Y_1__S_1_Z_1, p_X_1_Y_1__S_1_Z_1; tol = 1e-10)

Testable implications: `true` if every observable constraint holds within `tol`.
The standard probability constraints (nonnegativity, sums to one) are not checked.
"""
function bounds_check(
    p_S_0,
    p_X_0_Y_0__S_0_Z_0,
    p_X_1_Y_0__S_0_Z_0,
    p_X_0_Y_1__S_0_Z_0,
    p_X_1_Y_1__S_0_Z_0,
    p_X_0_Y_0__S_0_Z_1,
    p_X_1_Y_0__S_0_Z_1,
    p_X_0_Y_1__S_0_Z_1,
    p_X_1_Y_1__S_0_Z_1,
    p_S_1,
    p_X_0_Y_0__S_1_Z_0,
    p_X_1_Y_0__S_1_Z_0,
    p_X_0_Y_1__S_1_Z_0,
    p_X_1_Y_1__S_1_Z_0,
    p_X_0_Y_0__S_1_Z_1,
    p_X_1_Y_0__S_1_Z_1,
    p_X_0_Y_1__S_1_Z_1,
    p_X_1_Y_1__S_1_Z_1,
    ;
    tol = 1e-10,
)
    ok = true
    ok &= (isnan(p_X_0_Y_0__S_0_Z_1) || isnan(p_X_0_Y_1__S_0_Z_1) || isnan(p_X_1_Y_0__S_0_Z_0) || isnan(p_X_1_Y_0__S_0_Z_1) || ((p_X_0_Y_0__S_0_Z_1 + p_X_0_Y_1__S_0_Z_1 - p_X_1_Y_0__S_0_Z_0 + p_X_1_Y_0__S_0_Z_1) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_0_Z_0) || isnan(p_X_0_Y_1__S_0_Z_0) || isnan(p_X_1_Y_0__S_0_Z_0) || isnan(p_X_1_Y_0__S_0_Z_1) || ((p_X_0_Y_0__S_0_Z_0 + p_X_0_Y_1__S_0_Z_0 + p_X_1_Y_0__S_0_Z_0 - p_X_1_Y_0__S_0_Z_1) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_0_Z_0) || isnan(p_X_0_Y_1__S_0_Z_1) || ((1.0 - p_X_0_Y_0__S_0_Z_0 - p_X_0_Y_1__S_0_Z_1) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_0_Z_1) || isnan(p_X_0_Y_1__S_0_Z_0) || ((1.0 - p_X_0_Y_0__S_0_Z_1 - p_X_0_Y_1__S_0_Z_0) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_1_Z_1) || isnan(p_X_0_Y_1__S_1_Z_1) || isnan(p_X_1_Y_0__S_1_Z_0) || isnan(p_X_1_Y_0__S_1_Z_1) || ((p_X_0_Y_0__S_1_Z_1 + p_X_0_Y_1__S_1_Z_1 - p_X_1_Y_0__S_1_Z_0 + p_X_1_Y_0__S_1_Z_1) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_1_Z_0) || isnan(p_X_0_Y_1__S_1_Z_0) || isnan(p_X_1_Y_0__S_1_Z_0) || isnan(p_X_1_Y_0__S_1_Z_1) || ((p_X_0_Y_0__S_1_Z_0 + p_X_0_Y_1__S_1_Z_0 + p_X_1_Y_0__S_1_Z_0 - p_X_1_Y_0__S_1_Z_1) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_1_Z_0) || isnan(p_X_0_Y_1__S_1_Z_1) || ((1.0 - p_X_0_Y_0__S_1_Z_0 - p_X_0_Y_1__S_1_Z_1) >= -tol))
    ok &= (isnan(p_X_0_Y_0__S_1_Z_1) || isnan(p_X_0_Y_1__S_1_Z_0) || ((1.0 - p_X_0_Y_0__S_1_Z_1 - p_X_0_Y_1__S_1_Z_0) >= -tol))
    return ok
end

function bounds_column(data, k::AbstractString)
    if data isa AbstractDict
        haskey(data, k) && return data[k]
        haskey(data, Symbol(k)) && return data[Symbol(k)]
        return NaN
    end
    return hasproperty(data, Symbol(k)) ? getproperty(data, Symbol(k)) : NaN
end

"""
    bounds(data; tol = 1e-10)

Bounds on data: `data` has one column (or number) per observable, named in identifier form
(`bounds_observables`): a `NamedTuple`, a `Dict` with `String` or `Symbol` keys, or a table with
`getproperty` columns. Returns a `NamedTuple` `(lower, upper, valid)`.
"""
function bounds(data; tol = 1e-10)
    cols = [bounds_column(data, k) for k in bounds_observables]
    return (
        lower = bounds_lower.(cols...),
        upper = bounds_upper.(cols...),
        valid = bounds_check.(cols...; tol = tol),
    )
end
