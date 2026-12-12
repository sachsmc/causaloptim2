import { useEffect, useState } from 'react';
import { getEngine, type Diagnostic, type ExplainData } from '../engine';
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
  type LpData,
} from './explainData';
import { EXPLAIN_STEPS, type ExplainStepDef } from './fragments';
import { FragmentText } from './FragmentText';
import { leanUrl } from './lean';
import { useExplain } from './store';
import { VirtualHeatMap } from './VirtualHeatMap';

const ALL_API_STEPS = [...new Set(EXPLAIN_STEPS.flatMap((s) => s.apiSteps))] as (
  'response_types' | 'p_matrix' | 'alpha' | 'lp' | 'dual_vertices' | 'term_map'
)[];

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

function Missing({ what }: { what: string }) {
  return (
    <p className="placeholder" data-testid="explain-missing">
      The engine did not return {what} for this project (the mock engine only ships the
      response-type table). The explanation and citations above still apply; solve with the real
      engine to see the numbers.
    </p>
  );
}

function Step1({ data }: { data: ExplainData | null }) {
  const rt = data ? responseTypes(data) : null;
  if (!rt) return <Missing what="the response-type table" />;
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

function Step2({ data }: { data: ExplainData | null }) {
  const p = data ? pMatrix(data) : null;
  if (!p) return <Missing what="the P matrix" />;
  return <VirtualHeatMap data={p} testId="p-heatmap" />;
}

function Step3({ data }: { data: ExplainData | null }) {
  const a = data ? alpha(data) : null;
  if (!a) return <Missing what="α" />;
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

function Step4({ data }: { data: ExplainData | null }) {
  const l = data ? lp(data) : null;
  if (!l) return <Missing what="the LP" />;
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

function Step5({ data }: { data: ExplainData | null }) {
  const dv = data ? dualVertices(data) : null;
  const map = data ? termMap(data) : [];
  if (!dv && map.length === 0) return <Missing what="the dual vertices and term map" />;
  return (
    <div data-testid="dual-vertices">
      {(['lower', 'upper'] as const).map((side) =>
        dv?.[side] ? (
          <div key={side} data-testid={`dual-${side}`}>
            <h4 style={{ margin: '8px 0 4px', fontSize: 12 }}>
              {side} bound: {dv[side]?.vertices?.length ?? 0} dual vertices
              {(dv[side]?.rays?.length ?? 0) > 0 && `, ${dv[side]?.rays?.length} rays`}
              {(dv[side]?.lines?.length ?? 0) > 0 && `, ${dv[side]?.lines?.length} lines`}
            </h4>
            {dv[side]?.coordinates && (
              <p className="placeholder">Coordinates: {dv[side]?.coordinates?.join(', ')}</p>
            )}
          </div>
        ) : null,
      )}
      {map.length > 0 && (
        <table className="data" data-testid="term-map">
          <thead>
            <tr>
              <th scope="col">dual vertex</th>
              <th scope="col">bound</th>
              <th scope="col">term</th>
            </tr>
          </thead>
          <tbody>
            {map.map((m, i) => (
              <tr key={i}>
                <td>{m.vertex}</td>
                <td>{m.bound}</td>
                <td data-testid="term-map-term">{m.term}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

/**
 * Explain mode: a step-through drawer (proposal §3.5). Each step shows the
 * shared doc fragment, the paper proposition and the Lean theorem (linked to
 * the Verso site), and the engine's `explain_data` for that step.
 */
export function ExplainDrawer() {
  const setOpen = useExplain((s) => s.setOpen);
  const doc = useProject((s) => s.doc);
  const [data, setData] = useState<ExplainData | null>(null);
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([]);
  const [step, setStep] = useState(1);

  useEffect(() => {
    if (!doc) return;
    let live = true;
    void getEngine()
      .explainData(doc, ALL_API_STEPS)
      .then((res) => {
        if (!live) return;
        setData(res.ok ? (res.result ?? null) : null);
        setDiagnostics(res.diagnostics);
      });
    return () => {
      live = false;
    };
  }, [doc]);

  const def = EXPLAIN_STEPS.find((s) => s.step === step) ?? EXPLAIN_STEPS[0];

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
            {def.step === 1 && <Step1 data={data} />}
            {def.step === 2 && <Step2 data={data} />}
            {def.step === 3 && <Step3 data={data} />}
            {def.step === 4 && <Step4 data={data} />}
            {def.step === 5 && <Step5 data={data} />}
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
          <DiagnosticList diagnostics={diagnostics} label="Explain diagnostics" />
        </>
      )}
    </Pane>
  );
}
