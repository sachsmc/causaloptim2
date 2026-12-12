// "Add covariate" flow (V3, proposal §6): name and levels of S, its role
// (ancillary — not placed — or placed in the DAG, then edges are edited in
// the graph editor), a data panel with an S column for evaluating ca, and
// the run against `covariates`, rendering cm/ca/co side by side plus the
// audits. The CSV parser is the one from results/csv.ts; only the S-column
// check is covariate-specific.
import { useState } from 'react';
import { DiagnosticList } from '../layout/DiagnosticList';
import { useProject } from '../project/store';
import { useGraphHistory } from '../graph/graphStore';
import { effectiveRole, useCovariate } from './store';
import { CovariateResults } from './CovariateResults';
import { CovariateAudits } from './CovariateAudits';

/** The covariate workflow, mounted inside Results. */
export function CovariatePane() {
  const doc = useProject((s) => s.doc);
  const revision = useProject((s) => s.revision);
  const addVariable = useGraphHistory((s) => s.addVariable);
  const cov = useCovariate((s) => s);
  const [fileBusy, setFileBusy] = useState(false);
  const inDag = doc ? doc.variables.some((v) => v.name === cov.covariate) : false;
  const role = effectiveRole(doc, cov);
  const stale = cov.resultRevision !== null && cov.resultRevision !== revision;

  async function onFile(file: File | undefined) {
    setFileBusy(true);
    try {
      if (file) cov.loadDataCsv(file.name, await file.text());
      else cov.clearData();
    } finally {
      setFileBusy(false);
    }
  }

  return (
    <section aria-label="Covariates" data-testid="covariate-pane" style={{ marginTop: 16 }}>
      <h3 style={{ margin: '0 0 4px', fontSize: 14 }}>Covariates</h3>
      <p>
        Add a covariate <code>S</code> and compare the covariate-marginal (cm), covariate-averaged
        (ca) and covariate-optimal (co) bounds side by side.
      </p>
      {!doc && <p className="placeholder">Open a project to add a covariate.</p>}
      {doc && (
        <>
          <p>
            <label>
              Covariate name{' '}
              <input
                type="text"
                value={cov.covariate}
                onChange={(e) => cov.setCovariate(e.target.value.trim())}
                data-testid="cov-name"
                size={6}
              />
            </label>{' '}
            <label>
              Levels{' '}
              <input
                type="number"
                min={2}
                value={cov.levels}
                onChange={(e) => cov.setLevels(parseInt(e.target.value, 10) || 2)}
                data-testid="cov-levels"
                size={4}
              />
            </label>{' '}
            <label>
              <input
                type="radio"
                name="cov-role"
                value="ancillary"
                checked={role === 'ancillary'}
                onChange={() => cov.setRole('ancillary')}
                data-testid="cov-role-ancillary"
              />{' '}
              ancillary (not placed)
            </label>{' '}
            <label>
              <input
                type="radio"
                name="cov-role"
                value="placed"
                checked={role === 'placed'}
                onChange={() => cov.setRole('placed')}
                data-testid="cov-role-placed"
              />{' '}
              placed in the DAG
            </label>
          </p>
          {role === 'placed' && !inDag && (
            <p data-testid="cov-add-to-dag-hint">
              <code>{cov.covariate}</code> is not in the DAG yet.{' '}
              <button
                type="button"
                className="btn"
                onClick={() => addVariable(cov.covariate, cov.levels)}
                data-testid="cov-add-to-dag"
              >
                Add {cov.covariate} to DAG
              </button>{' '}
              Then edit its edges in the graph editor.
            </p>
          )}
          {role === 'placed' && inDag && (
            <p data-testid="cov-placed-hint">
              Edit the edges of <code>{cov.covariate}</code> in the graph editor; cm is computed
              from the base model with <code>{cov.covariate}</code> removed.
            </p>
          )}
          {role === 'ancillary' && (
            <p data-testid="cov-ancillary-hint">
              Ancillary: {cov.covariate} stays out of the DAG. ca is valid if the base model holds
              conditional on every level of {cov.covariate} (pointwise validity, Prop. 1); co does
              not apply.
            </p>
          )}
          <p>
            <label>
              Audit samples{' '}
              <input
                type="number"
                min={0}
                value={cov.samples}
                onChange={(e) => cov.setSamples(parseInt(e.target.value, 10) || 0)}
                data-testid="cov-samples"
                size={6}
              />
            </label>{' '}
            <label>
              Seed{' '}
              <input
                type="number"
                value={cov.seed}
                onChange={(e) => cov.setSeed(parseInt(e.target.value, 10) || 1)}
                data-testid="cov-seed"
                size={6}
              />
            </label>
          </p>
          <div>
            <h4 style={{ margin: '8px 0 4px', fontSize: 13 }}>
              Data with an {cov.covariate} column
            </h4>
            <p>
              Upload a CSV (columns = variables, including <code>{cov.covariate}</code>; a trailing
              count/n/weight column makes it a counts table) to evaluate ca at your data.
            </p>
            <input
              type="file"
              accept=".csv,text/csv"
              data-testid="cov-data-upload"
              aria-label={`Upload a CSV with a ${cov.covariate} column`}
              onChange={(e) => void onFile(e.target.files?.[0])}
            />
            {fileBusy && <p>Reading…</p>}
            {cov.data && (
              <p data-testid="cov-data-summary">
                {cov.dataName} ({cov.data.counts ? 'counts table' : 'individual rows'},{' '}
                {cov.data.variables.join(', ')})
                <button
                  type="button"
                  className="btn"
                  onClick={() => cov.clearData()}
                  data-testid="cov-data-remove"
                >
                  Remove data
                </button>
              </p>
            )}
            {cov.dataError && (
              <p role="alert" data-testid="cov-data-error">
                {cov.dataError}
              </p>
            )}
          </div>
          <p>
            <button
              type="button"
              className="btn btn-primary"
              disabled={cov.status === 'running'}
              onClick={() => void cov.run()}
              data-testid="cov-run"
            >
              {cov.status === 'running' ? 'Running covariate analysis…' : 'Run covariate analysis'}
            </button>
          </p>
          {cov.status === 'failed' && (
            <p role="alert" data-testid="cov-error">
              {cov.error}
            </p>
          )}
          <DiagnosticList diagnostics={cov.diagnostics} label="Covariate diagnostics" />
          {cov.result && <CovariateResults result={cov.result} stale={stale} />}
          {cov.result && <CovariateAudits result={cov.result} />}
        </>
      )}
    </section>
  );
}
