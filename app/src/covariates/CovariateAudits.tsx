// Audits view (V3, proposal §6): the validity audit (a counterexample or
// the number of strata checked) and the sharpness audit (signed gaps and
// the counterexample distribution, Prop. 2 made computational). Signed
// gaps: gap_lower = co.lower − ca.lower, gap_upper = ca.upper − co.upper —
// positive means ca is wider (not sharp); negative means ca is narrower,
// which is a validity problem for ca only when co is sharp.
import type { CovariateAnalysis, GapDraw } from './types';

function GapDrawView({ draw, label, testid }: { draw: GapDraw; label: string; testid: string }) {
  return (
    <div data-testid={testid}>
      <p>
        {label}: ca {`[${draw.ca[0]}, ${draw.ca[1]}]`} vs co {`[${draw.co[0]}, ${draw.co[1]}]`}
        {draw.draw !== undefined ? ` (draw ${draw.draw})` : ''}
      </p>
      <p>
        Gaps: lower {draw.gap_lower}, upper {draw.gap_upper}
      </p>
      <details>
        <summary>Counterexample distributions</summary>
        <p>Observed P({draw.observed.variables.join(', ')}):</p>
        <pre className="cov-json">{JSON.stringify(draw.observed.rows, null, 1)}</pre>
        <p>Response types (q):</p>
        <pre className="cov-json">{JSON.stringify(draw.response_types, null, 1)}</pre>
        {draw.co_attained && (
          <>
            <p>
              co end attained: {draw.co_attained.side} = {draw.co_attained.value}
            </p>
            <pre className="cov-json">
              {JSON.stringify(draw.co_attained.co_response_types, null, 1)}
            </pre>
          </>
        )}
      </details>
    </div>
  );
}

interface Props {
  result: CovariateAnalysis;
}

/** Validity + sharpness audits of one `covariates` engine answer. */
export function CovariateAudits({ result }: Props) {
  const audit = result.audit;
  const verdicts = result.verdicts;
  return (
    <div data-testid="covariate-audits">
      <h3 style={{ margin: '12px 0 4px', fontSize: 14 }}>Audits</h3>
      <p data-testid="cov-verdict-ordering">{verdicts.ordering}</p>
      <p data-testid="cov-verdict-validity">{verdicts.validity}</p>
      <p data-testid="cov-verdict-sharpness">{verdicts.sharpness}</p>
      {!audit && <p>Not auditable: {verdicts.sharpness}</p>}
      {audit && (
        <>
          <h4>Validity audit</h4>
          <div data-testid="cov-validity-audit">
            <p data-testid="cov-validity-strata">
              {audit.validity.strata_checked} strata checked; violations — conditional:{' '}
              {audit.validity.conditional_violations}, cm: {audit.validity.cm_violations}, ca:{' '}
              {audit.validity.ca_violations}, co: {audit.validity.co_violations} (over {audit.used}{' '}
              distributions, {audit.skipped} skipped, {audit.rejected} rejected of {audit.requested}{' '}
              requested).
            </p>
            {audit.validity.counterexample ? (
              <p role="alert" data-testid="cov-validity-counterexample">
                Counterexample: {JSON.stringify(audit.validity.counterexample)}
              </p>
            ) : (
              <p data-testid="cov-validity-ok">No validity counterexample.</p>
            )}
          </div>
          <h4>Sharpness audit (Prop. 2)</h4>
          <div data-testid="cov-sharpness-audit">
            {audit.sharpness ? (
              <>
                <p data-testid="cov-sharpness-gaps">
                  {audit.sharpness.gap_draws} draws with a gap; ca narrower at{' '}
                  {audit.sharpness.ca_narrower}; max gap lower {audit.sharpness.max_gap_lower},
                  upper {audit.sharpness.max_gap_upper}.
                </p>
                {audit.sharpness.counterexample ? (
                  <GapDrawView
                    draw={audit.sharpness.counterexample}
                    label="Gap counterexample (ca wider than co)"
                    testid="cov-sharpness-counterexample"
                  />
                ) : (
                  <p data-testid="cov-sharpness-ok">
                    ca is not shown wider than co at any sampled distribution — consistent with
                    sharp, not a proof.
                  </p>
                )}
                {audit.sharpness.narrower_counterexample && (
                  <GapDrawView
                    draw={audit.sharpness.narrower_counterexample}
                    label="Narrower counterexample (ca narrower than co)"
                    testid="cov-narrower-counterexample"
                  />
                )}
              </>
            ) : (
              <p data-testid="cov-sharpness-na">
                Sharpness audit unavailable: {verdicts.sharpness}
              </p>
            )}
            <p>
              Ordering at the sampled distributions: co ⊆ cm {audit.containment.co_in_cm}, co ⊆ ca{' '}
              {audit.containment.co_in_ca}, ca ⊆ cm {audit.containment.ca_in_cm}, co = ca{' '}
              {audit.containment.co_eq_ca}, of {audit.containment.n}.
            </p>
          </div>
        </>
      )}
    </div>
  );
}
