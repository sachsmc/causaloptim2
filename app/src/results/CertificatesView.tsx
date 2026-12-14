import { useEffect, useRef, useState } from 'react';
import { getEngine } from '../engine';
import type { BoundResult, Certificates } from '../model/types';
import { defaultProbabilities } from './probs';
import { useElapsed } from './useElapsed';

function asCertificates(value: unknown): Certificates | null {
  if (!value || typeof value !== 'object') return null;
  const c = value as Certificates;
  return Array.isArray(c.validity) ? c : null;
}

/**
 * Certificates view (C1): per-term validity ✓ from the dual vectors, the
 * sharpness witnesses, `unattained` terms shown as attained nowhere, and an
 * on-demand sharpness witness at the user's data (`certify_at`).
 */
export function CertificatesView({
  result,
  dataProbabilities,
}: {
  result: BoundResult;
  dataProbabilities: Record<string, string> | null;
}) {
  // Fetched certificates are tagged with the result they belong to, so a new solve
  // never shows another result's certificates.
  const [fetched, setFetched] = useState<{ for: BoundResult; certs: Certificates } | null>(null);
  const [witness, setWitness] = useState<Certificates | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [pending, setPending] = useState<{ for: BoundResult; since: number } | null>(null);
  const controller = useRef<AbortController | null>(null);
  const computing = pending?.for === result;
  const elapsed = useElapsed(computing ? (pending?.since ?? null) : null);

  // Abandon an in-flight computation when the view unmounts.
  useEffect(() => () => controller.current?.abort(), []);

  const certs = result.certificates ?? (fetched?.for === result ? fetched.certs : null);
  const parameterized = Object.keys(result.parameters ?? {}).length > 0;

  async function compute() {
    setError(null);
    controller.current?.abort();
    const c = new AbortController();
    controller.current = c;
    const forResult = result;
    setPending({ for: forResult, since: Date.now() });
    const res = await getEngine().certificates({ bounds: forResult }, undefined, {
      signal: c.signal,
    });
    if (controller.current !== c) return;
    controller.current = null;
    setPending(null);
    if (c.signal.aborted) return;
    const parsed = res.ok ? asCertificates(res.result) : null;
    if (parsed) setFetched({ for: forResult, certs: parsed });
    else setError(res.diagnostics[0]?.message ?? 'Certificate computation failed.');
  }

  function cancel() {
    controller.current?.abort();
    controller.current = null;
    setPending(null);
  }

  async function witnessAtData() {
    setError(null);
    const at = dataProbabilities ?? defaultProbabilities(result);
    const res = await getEngine().certificates({ bounds: result }, { at });
    const parsed = res.ok ? asCertificates(res.result) : null;
    if (parsed) setWitness(parsed);
    else setError(res.diagnostics[0]?.message ?? 'No sharpness witness at the data.');
  }

  return (
    <section aria-label="Certificates" data-testid="certificates">
      <h3 style={{ margin: '12px 0 4px', fontSize: 13 }}>Certificates</h3>
      {parameterized && (
        <p data-testid="certificates-unavailable">
          Certificates are not available for parameterized results.
        </p>
      )}
      {!parameterized && !certs && !computing && (
        <p>
          No certificates were computed with this solve.{' '}
          <button
            type="button"
            className="btn"
            onClick={() => void compute()}
            data-testid="compute-certificates"
          >
            Compute certificates
          </button>
        </p>
      )}
      {!parameterized && !certs && computing && (
        <p data-testid="certificates-pending">
          <progress aria-label="Computing certificates" /> Computing certificates…{' '}
          {Math.floor(elapsed / 1000)} s{' '}
          <button type="button" className="btn" onClick={cancel} data-testid="cancel-certificates">
            Cancel
          </button>
        </p>
      )}
      {certs && (
        <div data-testid="certificates-table">
          <table className="data">
            <thead>
              <tr>
                <th>Bound</th>
                <th>Term</th>
                <th>Validity</th>
                <th>Sharpness witness</th>
              </tr>
            </thead>
            <tbody>
              {['lower', 'upper'].map((bound) =>
                result[bound as 'lower' | 'upper'].terms.map((_, term) => {
                  const v = certs.validity?.find((x) => x.bound === bound && x.term === term);
                  const w = certs.sharpness?.find((x) => x.bound === bound && x.term === term);
                  const un = certs.unattained?.some((x) => x.bound === bound && x.term === term);
                  return (
                    <tr key={`${bound}-${term}`}>
                      <td>{bound}</td>
                      <td>{term}</td>
                      <td data-testid={`cert-validity-${bound}-${term}`}>{v ? '✓' : '—'}</td>
                      <td>
                        {un
                          ? 'attained nowhere'
                          : w
                            ? `✓ (${w.origin ?? 'witness'}, ${w.method ?? 'restricted_lp'})`
                            : '—'}
                      </td>
                    </tr>
                  );
                }),
              )}
            </tbody>
          </table>
          <p>
            <button
              type="button"
              className="btn"
              onClick={() => void witnessAtData()}
              data-testid="witness-at-data"
            >
              Sharpness witness at the data
            </button>{' '}
            <span data-testid="witness-at-data-origin-label">
              ({dataProbabilities ? 'your data' : 'default probabilities'})
            </span>
          </p>
          {witness && (
            <div data-testid="witness-at-data-result">
              <table className="data">
                <thead>
                  <tr>
                    <th>Bound</th>
                    <th>Term</th>
                    <th>Origin</th>
                    <th>Primal (response types)</th>
                  </tr>
                </thead>
                <tbody>
                  {(witness.sharpness ?? []).map((w, i) => (
                    <tr key={i}>
                      <td>{w.bound}</td>
                      <td>{w.term}</td>
                      <td data-testid={`witness-origin-${w.bound}-${w.term}`}>{w.origin ?? '—'}</td>
                      <td>
                        {Object.entries(w.primal)
                          .map(([k, v]) => `${k}: ${v}`)
                          .join(', ') || '—'}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {(witness.sharpness ?? []).length === 0 && (
                <p>
                  No witness: the data point is outside the model (violates the testable
                  implications).
                </p>
              )}
            </div>
          )}
        </div>
      )}
      {error && (
        <p role="alert" data-testid="certificates-error">
          {error}
        </p>
      )}
    </section>
  );
}
