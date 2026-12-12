import { useEffect, useRef, useState } from 'react';
import { getEngine, type Diagnostic, type ExplainData, type ExplainStep } from '../engine';
import { DiagnosticList } from '../layout/DiagnosticList';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import {
  alpha,
  dualVertices,
  lp,
  pMatrix,
  responseTypes,
  rhsText,
  termMap,
  termText,
  type LpData,
} from './explainData';
import { EXPLAIN_STEPS, type ExplainStepDef } from './fragments';
import { FragmentText } from './FragmentText';
import { leanUrl } from './lean';
import { useExplain } from './store';
import { VirtualHeatMap } from './VirtualHeatMap';

/**
 * Fetch groups: construction-only steps are cheap, α/LP need the query, and
 * dual_vertices/term_map run a full dual-vertex solve. Fetching per group —
 * and the dual group lazily, only when step 5 is shown — keeps one failing
 * step (e.g. B303, no query) from blanking the others and avoids queueing a
 * dual solve on every edit.
 */
const FETCH_GROUPS: ExplainStep[][] = [
  ['response_types', 'p_matrix'],
  ['alpha', 'lp'],
  ['dual_vertices', 'term_map'],
];

function groupOfStep(step: number): number {
  return step <= 2 ? 0 : step <= 4 ? 1 : 2;
}

interface GroupState {
  data: ExplainData | null;
  diagnostics: Diagnostic[];
  /** The doc this data was fetched for; anything else is stale (loading). */
  docRef: unknown;
  status: 'idle' | 'loading' | 'done';
}

const IDLE: GroupState = { data: null, diagnostics: [], docRef: null, status: 'idle' };

function Citations({ def }: { def: ExplainStepDef }) {
  return (
    <div data-testid={`explain-citations-${def.step}`}>
      <h4 style={{ margin: '8px 0 4px', fontSize: 12 }}>Citations</h4>
      <ul aria-label="Citations">
        {def.citations.map((c, i) => {
          const url = c.theorem ? leanUrl(c.theorem) : null;
          return (
            <li key={i}>
              {c.proposition}
              {c.theorem &&
                (url ? (
                  <>
                    {' '}
                    — Lean:{' '}
                    <a
                      href={url}
                      target="_blank"
                      rel="noreferrer"
                      data-testid={`lean-link-${def.step}`}
                    >
                      <code>CausalOptim.{c.theorem.replace(/^CausalOptim\./, '')}</code>
                    </a>
                  </>
                ) : (
                  <>
                    {' '}
                    — Lean: <code>CausalOptim.{c.theorem.replace(/^CausalOptim\./, '')}</code> (no
                    Verso page found)
                  </>
                ))}
            </li>
          );
        })}
      </ul>
    </div>
  );
}

function Missing({ what, group }: { what: string; group: GroupState }) {
  const errors = group.diagnostics.filter((d) => d.severity === 'error');
  return (
    <div data-testid="explain-missing">
      {errors.length > 0 ? (
        <>
          <p className="placeholder">The engine could not produce {what} for this project:</p>
          <ul>
            {errors.map((d, i) => (
              <li key={i} data-testid="explain-missing-diagnostic">
                <code>{d.code}</code> {d.message}
              </li>
            ))}
          </ul>
        </>
      ) : (
        <p className="placeholder">
          {group.status === 'loading' ? (
            <>Loading {what}…</>
          ) : getEngine().kind === 'mock' ? (
            <>
              The engine did not return {what} for this project (the mock engine only ships the
              response-type table). The explanation and citations above still apply; solve with the
              real engine to see the numbers.
            </>
          ) : (
            <>
              The engine did not return {what} for this project. The explanation and citations above
              still apply.
            </>
          )}
        </p>
      )}
    </div>
  );
}

function Step1({ group }: { group: GroupState }) {
  const data = group.data;
  const rt = data ? responseTypes(data) : null;
  if (!rt) return <Missing what="the response-type table" group={group} />;
  return (
    <table className="data" data-testid="response-types">
      <thead>
        <tr>
          {rt.columns.map((c) => (
            <th key={c} scope="col">
              {c}
            </th>
          ))}
          <th scope="col">familiar name</th>
        </tr>
      </thead>
      <tbody>
        {rt.rows.map((row, i) => (
          <tr key={i}>
            {row.map((cell, j) => (
              <td key={j}>{cell}</td>
            ))}
            <td data-testid="response-type-label">{rt.labels[i] ?? ''}</td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

function Step2({ group }: { group: GroupState }) {
  const data = group.data;
  const p = data ? pMatrix(data) : null;
  if (!p) return <Missing what="the P matrix" group={group} />;
  return <VirtualHeatMap data={p} testId="p-heatmap" />;
}

function Step3({ group }: { group: GroupState }) {
  const data = group.data;
  const a = data ? alpha(data) : null;
  if (!a) return <Missing what="α" group={group} />;
  return (
    <div data-testid="alpha">
      <p>
        Constant c₀ = <code>{a.constant}</code> (α already includes it, since Σq = 1).
      </p>
      <table className="data" data-testid="alpha-table">
        <thead>
          <tr>
            <th scope="col">response type</th>
            <th scope="col">α</th>
          </tr>
        </thead>
        <tbody>
          {a.column_names.map((name, i) => (
            <tr key={name}>
              <td>{name}</td>
              <td>{a.alpha[i]}</td>
            </tr>
          ))}
        </tbody>
      </table>
      {a.terms_full && a.terms_full.length > 0 && (
        <>
          <h4 style={{ margin: '8px 0 4px', fontSize: 12 }}>Query terms (expanded)</h4>
          <ul data-testid="alpha-terms">
            {a.terms_full.map((t, i) => (
              <li key={i}>
                <code>{t.coefficient}</code> · <code>{t.probability}</code>
              </li>
            ))}
          </ul>
        </>
      )}
    </div>
  );
}

function Step4({ group }: { group: GroupState }) {
  const data = group.data;
  const l = data ? lp(data) : null;
  if (!l) return <Missing what="the LP" group={group} />;
  const table = (label: string, A: string[][], b: LpData['b_eq'], names: string[] | undefined) => (
    <div data-testid={`lp-${label}`}>
      <h4 style={{ margin: '8px 0 4px', fontSize: 12 }}>
        {label === 'eq' ? 'Equalities A_eq q = b_eq' : 'Inequalities A_ineq q ≤ b_ineq'}
      </h4>
      {A.length === 0 ? (
        <p className="placeholder">None.</p>
      ) : (
        <table className="data">
          <thead>
            <tr>
              <th scope="col">row</th>
              {l.variable_names.map((v) => (
                <th key={v} scope="col">
                  {v}
                </th>
              ))}
              <th scope="col">rhs</th>
            </tr>
          </thead>
          <tbody>
            {A.map((row, i) => (
              <tr key={i}>
                <td>{names?.[i] ?? i}</td>
                {row.map((cell, j) => (
                  <td key={j}>{cell}</td>
                ))}
                <td>{rhsText(b[i] as string)}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
  return (
    <div data-testid="lp">
      <p>
        Sense: {l.sense.join(' / ') || 'min / max'}; variables q ≥ 0 over {l.variable_names.length}{' '}
        response types ({l.variable_names.join(', ')}).
      </p>
      {l.objective && (
        <p>
          Objective αᵀq with c₀ = <code>{l.objective.constant}</code>; see step 3 for α itself.
        </p>
      )}
      {table('eq', l.A_eq, l.b_eq, l.row_names?.eq)}
      {table('ineq', l.A_ineq, l.b_ineq as LpData['b_eq'], l.row_names?.ineq)}
    </div>
  );
}

function Step5({ group }: { group: GroupState }) {
  const data = group.data;
  const dv = data ? dualVertices(data) : null;
  const map = data ? termMap(data) : [];
  if (!dv && map.length === 0)
    return <Missing what="the dual vertices and term map" group={group} />;
  return (
    <div data-testid="dual-vertices">
      {(['lower', 'upper'] as const).map((side) => {
        const sideData = dv?.[side];
        const entries = map.filter((m) => m.bound === side);
        if (!sideData && entries.length === 0) return null;
        const coordinates = sideData?.coordinates ?? [];
        return (
          <div key={side} data-testid={`dual-${side}`}>
            <h4 style={{ margin: '8px 0 4px', fontSize: 12 }}>
              {side} bound: {sideData?.vertices?.length ?? 0} dual vertices
              {(sideData?.rays?.length ?? 0) > 0 && `, ${sideData?.rays?.length} rays`}
              {(sideData?.lines?.length ?? 0) > 0 && `, ${sideData?.lines?.length} lines`}
            </h4>
            {coordinates.length > 0 && (
              <table className="data" data-testid={`dual-vertices-${side}`}>
                <thead>
                  <tr>
                    <th scope="col">dual vertex (coordinates: {coordinates.join(', ')})</th>
                    <th scope="col">term it yields</th>
                  </tr>
                </thead>
                <tbody>
                  {entries.map((m) => {
                    const vertex = sideData?.vertices?.[m.vertex];
                    const text = termText(m);
                    return (
                      <tr key={m.vertex} data-testid="dual-vertex-row">
                        <td data-testid="dual-vertex-vector">
                          {vertex ? `(${vertex.join(', ')})` : `vertex ${m.vertex}`}
                        </td>
                        <td data-testid="dual-term-text">
                          {text ??
                            (m.term === null
                              ? 'pruned (dominated)'
                              : `term ${m.term} (expression not shipped)`)}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            )}
            {coordinates.length === 0 && (
              <table className="data" data-testid="term-map">
                <thead>
                  <tr>
                    <th scope="col">dual vertex</th>
                    <th scope="col">bound</th>
                    <th scope="col">term</th>
                  </tr>
                </thead>
                <tbody>
                  {entries.map((m) => (
                    <tr key={m.vertex}>
                      <td>{m.vertex}</td>
                      <td>{m.bound}</td>
                      <td data-testid="term-map-term">
                        {termText(m) ?? (m.term === null ? 'pruned' : String(m.term))}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        );
      })}
    </div>
  );
}

/**
 * Explain mode: a step-through drawer (proposal §3.5). Each step shows the
 * shared doc fragment, the paper proposition and the Lean theorem (linked to
 * the Verso site), and the engine's `explain_data` for that step. Data is
 * fetched per group (see FETCH_GROUPS), debounced on edits, and only the group
 * containing the current step is requested — step 5's dual solve runs only
 * when step 5 is shown.
 */
export function ExplainDrawer() {
  const setOpen = useExplain((s) => s.setOpen);
  const doc = useProject((s) => s.doc);
  const [groups, setGroups] = useState<GroupState[]>([IDLE, IDLE, IDLE]);
  const [step, setStep] = useState(1);
  const seq = useRef(0);

  const group = groupOfStep(step);

  useEffect(() => {
    if (!doc) return;
    const mySeq = ++seq.current;
    // Debounced: typing should not queue an explain_data call per keystroke.
    const timer = setTimeout(() => {
      void getEngine()
        .explainData(doc, FETCH_GROUPS[group] ?? [])
        .then((res) => {
          if (seq.current !== mySeq) return; // superseded by a newer edit/step
          setGroups((gs) =>
            gs.map((g, i) =>
              i === group
                ? {
                    data: res.ok ? (res.result ?? null) : null,
                    diagnostics: res.diagnostics,
                    docRef: doc,
                    status: 'done' as const,
                  }
                : g,
            ),
          );
        });
    }, 300);
    return () => clearTimeout(timer);
  }, [doc, group]);

  const def = EXPLAIN_STEPS.find((s) => s.step === step) ?? EXPLAIN_STEPS[0];
  const fetched = groups[group] ?? IDLE;
  // Data fetched for an older doc is stale: show the loading state, not old numbers.
  const current: GroupState =
    fetched.docRef === doc
      ? fetched
      : { data: null, diagnostics: [], docRef: doc, status: 'loading' };

  return (
    <Pane
      area="explain"
      title="Explain"
      shortcut="Alt+5"
      actions={
        <button
          type="button"
          className="btn"
          onClick={() => setOpen(false)}
          data-testid="close-explain"
        >
          Close
        </button>
      }
    >
      {!doc && <p className="placeholder">Open a project to see how its bounds are derived.</p>}
      {doc && def && (
        <>
          <nav aria-label="Explain steps" data-testid="explain-steps">
            {EXPLAIN_STEPS.map((s) => (
              <button
                key={s.step}
                type="button"
                className="btn"
                aria-current={s.step === step ? 'step' : undefined}
                onClick={() => setStep(s.step)}
                data-testid={`explain-step-${s.step}`}
              >
                {s.step}. {s.label}
              </button>
            ))}
          </nav>
          <p data-testid="explain-progress">
            Step {def.step} of {EXPLAIN_STEPS.length}: {def.label}
          </p>
          <section aria-label={def.label} data-testid={`explain-panel-${def.step}`}>
            <FragmentText text={def.fragment} />
            <Citations def={def} />
            {def.step === 1 && <Step1 group={current} />}
            {def.step === 2 && <Step2 group={current} />}
            {def.step === 3 && <Step3 group={current} />}
            {def.step === 4 && <Step4 group={current} />}
            {def.step === 5 && <Step5 group={current} />}
          </section>
          <div>
            <button
              type="button"
              className="btn"
              disabled={step <= 1}
              onClick={() => setStep(step - 1)}
              data-testid="explain-back"
            >
              Back
            </button>{' '}
            <button
              type="button"
              className="btn"
              disabled={step >= EXPLAIN_STEPS.length}
              onClick={() => setStep(step + 1)}
              data-testid="explain-next"
            >
              Next
            </button>
          </div>
          <DiagnosticList diagnostics={current.diagnostics} label="Explain diagnostics" />
        </>
      )}
    </Pane>
  );
}
