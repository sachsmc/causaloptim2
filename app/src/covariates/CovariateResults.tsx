// cm / ca / co side by side (V3, proposal §6): each bound with its
// guarantee label and the engine's sharpness explanation (message plus Lean
// theorem per reason — Props. 1–2 of Jonzon et al. 2025 are the ca reasons;
// Lean `CausalOptim.Covariates.proposition1/2`). At-data bounds whose data
// violate their observable constraints are flagged "not meaningful", and the
// at-data gaps are withheld in that case.
import type { BoundResult, SharpnessReason } from '../model/types';
import type { AnyBoundResult, BoundExpr, CovariateAnalysis } from './types';

function stratumCount(expr: BoundExpr): number {
  return expr.kind === 'average' ? expr.strata.length : 0;
}

function termCounts(b: AnyBoundResult | BoundResult): string {
  const count = (e: BoundExpr) =>
    e.kind === 'average' ? e.strata.reduce((n, s) => n + s.bound.terms.length, 0) : e.terms.length;
  return `${count(b.lower)} lower / ${count(b.upper)} upper terms`;
}

function ReasonList({ reasons, testid }: { reasons: SharpnessReason[]; testid: string }) {
  if (reasons.length === 0) return null;
  return (
    <ul data-testid={testid}>
      {reasons.map((r) => (
        <li key={r.code}>
          <code>{r.code}</code> — {r.message}
          {r.theorem ? (
            <>
              {' '}
              (<code>{r.theorem}</code>)
            </>
          ) : null}
        </li>
      ))}
    </ul>
  );
}

function Sharpness({
  result,
  labelTestid,
  reasonsTestid,
}: {
  result: AnyBoundResult | BoundResult;
  labelTestid: string;
  reasonsTestid: string;
}) {
  const label = result.sharpness?.label ?? 'unknown';
  return (
    <>
      <p>
        <span className={`chip ${label === 'sharp' ? 'chip-sharp' : ''}`} data-testid={labelTestid}>
          guarantee: {label}
        </span>{' '}
        <span className="visually-hidden">sharpness label</span>
      </p>
      <ReasonList reasons={result.sharpness?.reasons ?? []} testid={reasonsTestid} />
    </>
  );
}

function AtData({
  value,
  label,
  testid,
  violations,
  violationsTestid,
}: {
  value: [string, string] | null;
  label: string;
  testid: string;
  violations: number[];
  violationsTestid: string;
}) {
  if (!value) return null;
  const violated = violations.length > 0;
  return (
    <>
      <p>
        At your data: <code data-testid={testid}>{`[${value[0]}, ${value[1]}]`}</code>{' '}
        <span className="visually-hidden">({label})</span>
        {violated ? (
          <>
            {' '}
            <span data-testid={violationsTestid}>
              (flagged: not meaningful — the data violate {violations.length} of {label}&apos;s
              observable constraints, indices {violations.join(', ')})
            </span>
          </>
        ) : null}
      </p>
      {violated && (
        <p role="alert" data-testid={`${violationsTestid}-alert`}>
          The data violate {violations.length} observable constraint(s) of {label} (indices:{' '}
          {violations.join(', ')}); the {label} bound at these data is not meaningful.
        </p>
      )}
    </>
  );
}

interface Props {
  result: CovariateAnalysis;
  stale: boolean;
}

/** The three bounds of one `covariates` engine answer. */
export function CovariateResults({ result, stale }: Props) {
  const at = result.at_data;
  const co = result.co;
  const viols = at?.violations ?? { cm: [], ca: [], co: [] };
  const coViolated = viols.co.length > 0;
  return (
    <div data-testid="covariate-results">
      {stale && (
        <p role="status" data-testid="covariate-stale">
          The model changed since this analysis was computed — re-run it for the current model.
        </p>
      )}
      <div className="cov-grid">
        <section aria-label="Covariate-marginal bound" data-testid="cov-cm">
          <h4>cm — covariate-marginal</h4>
          <p>
            The base bound ignoring <code>{result.covariate}</code>: the bound of the model without
            <code>{result.covariate}</code>.
          </p>
          <Sharpness
            result={result.cm}
            labelTestid="cov-cm-sharpness"
            reasonsTestid="cov-cm-reasons"
          />
          <p>{termCounts(result.cm)}</p>
          {result.cm.observable_constraints && (
            <p>{result.cm.observable_constraints.length} testable observable constraints.</p>
          )}
          <AtData
            value={at?.cm ?? null}
            label="cm"
            testid="cov-cm-atdata"
            violations={viols.cm}
            violationsTestid="cov-cm-violations"
          />
        </section>
        <section aria-label="Covariate-averaged bound" data-testid="cov-ca">
          <h4>ca — covariate-averaged</h4>
          <p>
            {'L̄ = Σ_s p(s)·L_s(p(·|s))'}: the base bound conditioned on each level of{' '}
            <code>{result.covariate}</code>, averaged by <code>p(s)</code>.
          </p>
          <Sharpness
            result={result.ca}
            labelTestid="cov-ca-sharpness"
            reasonsTestid="cov-ca-guarantee"
          />
          <p>
            {stratumCount(result.ca.lower)} strata of {result.levels} levels;{' '}
            {termCounts(result.ca)}.
          </p>
          <AtData
            value={at?.ca ?? null}
            label="ca"
            testid="cov-ca-atdata"
            violations={viols.ca}
            violationsTestid="cov-ca-violations"
          />
          {at && at.strata.length > 0 && (
            <table className="cov-strata" data-testid="cov-ca-strata">
              <caption>Weights and conditional bounds at your data</caption>
              <thead>
                <tr>
                  <th>Level</th>
                  <th>p(s)</th>
                  <th>Conditional bound</th>
                </tr>
              </thead>
              <tbody>
                {at.strata.map((s) => (
                  <tr key={s.level}>
                    <td>{s.level}</td>
                    <td>{s.weight}</td>
                    <td>{`[${s.bound[0]}, ${s.bound[1]}]`}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </section>
        <section aria-label="Covariate-optimal bound" data-testid="cov-co">
          <h4>co — covariate-optimal</h4>
          {co.status === 'available' && (
            <>
              <p>
                The bound with <code>{result.covariate}</code> placed in the DAG (the S-augmented
                model).
              </p>
              <Sharpness
                result={co.result}
                labelTestid="cov-co-sharpness"
                reasonsTestid="cov-co-reasons"
              />
              <p>{termCounts(co.result)}</p>
              <AtData
                value={at?.co ?? null}
                label="co"
                testid="cov-co-atdata"
                violations={viols.co}
                violationsTestid="cov-co-violations"
              />
              {at?.gaps && !coViolated && (
                <p data-testid="cov-gaps">
                  Gaps (signed, engine convention: lower = co.lower − ca.lower, upper = ca.upper −
                  co.upper; positive means ca is wider, negative means ca is narrower): lower{' '}
                  {at.gaps.lower}, upper {at.gaps.upper}
                </p>
              )}
              {at?.gaps && coViolated && (
                <p data-testid="cov-gaps-withheld">
                  The at-data gaps are withheld: the data violate co&apos;s observable constraints
                  (see the co warning above), so the gaps are not meaningful.
                </p>
              )}
            </>
          )}
          {co.status === 'unavailable' && (
            <div data-testid="cov-co-unavailable">
              <p>co is unavailable in 2.0.</p>
              <p data-testid="cov-co-reason">{co.reason}</p>
              {co.diagnostics.length > 0 && (
                <ul className="diagnostics" aria-label="Why co is unavailable">
                  {co.diagnostics.map((d, i) => (
                    <li key={i} className="sev-error">
                      <code>{d.code}</code> — {d.message}
                      {d.fix ? ` Fix: ${d.fix}` : ''}
                      {d.theorem ? ` (${d.theorem})` : ''}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          )}
          {co.status === 'not_applicable' && (
            <p data-testid="cov-co-not-applicable">
              co is not applicable: <code>{result.covariate}</code> is ancillary (not placed in the
              DAG), so there is no S-augmented model. ca is still valid if the base model holds
              conditional on every level of S (pointwise validity, Prop. 1).
            </p>
          )}
        </section>
      </div>
      {result.hint && (
        <p data-testid="cov-hint">
          Validity hint: {result.hint.label} — holds: {result.hint.holds ? 'yes' : 'no'}. The hint
          is never shown as a guarantee.
        </p>
      )}
      {result.hint && (
        <details data-testid="cov-hint-details">
          <summary>Hint checks</summary>
          <ul>
            {result.hint.checks.map((c) => (
              <li key={c.code}>
                <code>{c.code}</code> — {c.message} ({c.holds ? 'holds' : 'fails'})
              </li>
            ))}
          </ul>
        </details>
      )}
      <p data-testid="cov-constraints-checked">
        co observable constraints computed: {result.co_constraints_checked ? 'yes' : 'no'}.
      </p>
    </div>
  );
}
