# Bounds exported by causaloptim2 VERSION from a bound result (schema 1.0.0).
# Query: p{Y(X = 1) = 1} - p{Y(X = 0) = 1}
# Sharpness: sharp (conditions_hold, only_r_holds)
# Lower bound: max of 8 term(s). Upper bound: min of 8 term(s).
# Provenance: model hash sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193
# Solved by: causaloptim2 0.1.0 (backend cddlib)
#
# Observables (positional arguments, in this order; identifier = meaning [display form]):
#   p_X_0_Y_0__Z_0  P(X = 0, Y = 0 | Z = 0)   [p[X=0,Y=0|Z=0]]
#   p_X_1_Y_0__Z_0  P(X = 1, Y = 0 | Z = 0)   [p[X=1,Y=0|Z=0]]
#   p_X_0_Y_1__Z_0  P(X = 0, Y = 1 | Z = 0)   [p[X=0,Y=1|Z=0]]
#   p_X_1_Y_1__Z_0  P(X = 1, Y = 1 | Z = 0)   [p[X=1,Y=1|Z=0]]
#   p_X_0_Y_0__Z_1  P(X = 0, Y = 0 | Z = 1)   [p[X=0,Y=0|Z=1]]
#   p_X_1_Y_0__Z_1  P(X = 1, Y = 0 | Z = 1)   [p[X=1,Y=0|Z=1]]
#   p_X_0_Y_1__Z_1  P(X = 0, Y = 1 | Z = 1)   [p[X=0,Y=1|Z=1]]
#   p_X_1_Y_1__Z_1  P(X = 1, Y = 1 | Z = 1)   [p[X=1,Y=1|Z=1]]
#
# Testable implications (checked by the _check function):
#   p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1 >= 0
#   p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1 >= 0
#   1 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 >= 0
#   1 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 >= 0
#
# Functions: bounds_lower, bounds_upper, bounds_check (scalar; broadcast with `.`) and bounds(data).

const bounds_observables = [
    "p_X_0_Y_0__Z_0",
    "p_X_1_Y_0__Z_0",
    "p_X_0_Y_1__Z_0",
    "p_X_1_Y_1__Z_0",
    "p_X_0_Y_0__Z_1",
    "p_X_1_Y_0__Z_1",
    "p_X_0_Y_1__Z_1",
    "p_X_1_Y_1__Z_1",
]
const bounds_model_hash = "sha256:594cab0cda49b19c319ef1588ca32b7c52047d5f9c2ddc65b68177b4a244f193"

"""
    bounds_lower(p_X_0_Y_0__Z_0, p_X_1_Y_0__Z_0, p_X_0_Y_1__Z_0, p_X_1_Y_1__Z_0, p_X_0_Y_0__Z_1, p_X_1_Y_0__Z_1, p_X_0_Y_1__Z_1, p_X_1_Y_1__Z_1)

Lower bound: the maximum of 8 terms. Scalar arguments; broadcast with `bounds_lower.(...)` or use `bounds(data)`.
"""
function bounds_lower(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
)
    return max(
        -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - 2.0*p_X_0_Y_1__Z_0 - 2.0*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1,
        -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
        -p_X_0_Y_0__Z_0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
        p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
        p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - 2.0*p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2.0*p_X_1_Y_0__Z_1,
        p_X_0_Y_0__Z_0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1,
        -p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
        -p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1,
    )
end

"""
    bounds_upper(p_X_0_Y_0__Z_0, p_X_1_Y_0__Z_0, p_X_0_Y_1__Z_0, p_X_1_Y_1__Z_0, p_X_0_Y_0__Z_1, p_X_1_Y_0__Z_1, p_X_0_Y_1__Z_1, p_X_1_Y_1__Z_1)

Upper bound: the minimum of 8 terms. Scalar arguments; broadcast with `bounds_upper.(...)` or use `bounds(data)`.
"""
function bounds_upper(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
)
    return min(
        2.0 - p_X_0_Y_0__Z_0 - 2.0*p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
        1.0 + p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1 + p_X_1_Y_0__Z_0 - 2.0*p_X_1_Y_0__Z_1,
        2.0 - p_X_0_Y_0__Z_1 - 2.0*p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1,
        1.0 + p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0 - 2.0*p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1,
        1.0 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_0,
        1.0 - p_X_0_Y_1__Z_0 - p_X_1_Y_0__Z_1,
        1.0 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0,
        1.0 - p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_1,
    )
end

"""
    bounds_check(p_X_0_Y_0__Z_0, p_X_1_Y_0__Z_0, p_X_0_Y_1__Z_0, p_X_1_Y_1__Z_0, p_X_0_Y_0__Z_1, p_X_1_Y_0__Z_1, p_X_0_Y_1__Z_1, p_X_1_Y_1__Z_1; tol = 1e-10)

Testable implications: `true` if every observable constraint holds within `tol`.
The standard probability constraints (nonnegativity, sums to one) are not checked.
"""
function bounds_check(
    p_X_0_Y_0__Z_0,
    p_X_1_Y_0__Z_0,
    p_X_0_Y_1__Z_0,
    p_X_1_Y_1__Z_0,
    p_X_0_Y_0__Z_1,
    p_X_1_Y_0__Z_1,
    p_X_0_Y_1__Z_1,
    p_X_1_Y_1__Z_1,
    ;
    tol = 1e-10,
)
    ok = true
    ok &= (p_X_0_Y_0__Z_1 + p_X_0_Y_1__Z_1 - p_X_1_Y_0__Z_0 + p_X_1_Y_0__Z_1) >= -tol
    ok &= (p_X_0_Y_0__Z_0 + p_X_0_Y_1__Z_0 + p_X_1_Y_0__Z_0 - p_X_1_Y_0__Z_1) >= -tol
    ok &= (1.0 - p_X_0_Y_0__Z_0 - p_X_0_Y_1__Z_1) >= -tol
    ok &= (1.0 - p_X_0_Y_0__Z_1 - p_X_0_Y_1__Z_0) >= -tol
    return ok
end

function bounds_column(data, k::AbstractString)
    if data isa AbstractDict
        haskey(data, k) && return data[k]
        haskey(data, Symbol(k)) && return data[Symbol(k)]
        throw(KeyError(k))
    end
    return getproperty(data, Symbol(k))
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
