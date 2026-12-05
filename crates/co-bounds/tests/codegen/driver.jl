# Driver for the generated Julia code (crates/co-bounds/tests/export.rs).
# Usage: julia driver.jl DIR CASE...
# For each CASE: include DIR/CASE.jl into a fresh module, read DIR/CASE.csv (one column per
# observable), call the wrapper CASE(data) on a Dict of columns and write DIR/CASE.jl.out
# (lower,upper,valid per row). The NamedTuple form and the scalar CASE_lower are checked against
# it. (A fresh module per file, so a base name never clashes with this driver.)
dir = ARGS[1]
for c in ARGS[2:end]
    # (base names start with a letter, so the module's own name `_m` never clashes)
    m = Module(:_m)
    Base.include(m, joinpath(dir, c * ".jl"))
    lines = readlines(joinpath(dir, c * ".csv"))
    header = String.(split(lines[1], ","))
    vals = [parse.(Float64, split(l, ",")) for l in lines[2:end] if !isempty(l)]
    data = Dict(h => [v[i] for v in vals] for (i, h) in enumerate(header))
    f = getfield(m, Symbol(c))
    res = Base.invokelatest(f, data)
    nt = NamedTuple{Tuple(Symbol.(header))}(Tuple(data[h] for h in header))
    res2 = Base.invokelatest(f, nt)
    @assert res2.lower == res.lower && res2.upper == res.upper
    flo = getfield(m, Symbol(c * "_lower"))
    @assert Base.invokelatest(flo, vals[1]...) == res.lower[1]
    open(joinpath(dir, c * ".jl.out"), "w") do io
        for i in eachindex(res.lower)
            println(io, repr(res.lower[i]), ",", repr(res.upper[i]), ",", res.valid[i] ? 1 : 0)
        end
    end
end
