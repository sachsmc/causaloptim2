import { createJsonEngine, createWasmTransport, WorkerTransport } from '@causaloptim2/engine';
import workerUrl from '@causaloptim2/engine/worker?worker&url';
import model from '../../../../corpus/cases/iv_ate.cobound?raw';
import slowModel from '../../../../corpus/cases/two_ivs.cobound?raw';
import covariateBase from '../../../../crates/co-cov/tests/data/jonzon_base.cobound?raw';

const output = document.querySelector('#result');
const check = (condition, message) => {
  if (!condition) throw new Error(message);
};

async function run() {
  const parsedModel = JSON.parse(model);
  const transport = new WorkerTransport({ workerUrl });
  const engine = createJsonEngine('wasm', transport.asTransport());
  try {
    const solve = await engine.solve(parsedModel);
    check(solve.ok && solve.result, `solve failed: ${JSON.stringify(solve)}`);
    const exported = await engine.export({ bounds: solve.result }, 'json');
    check(exported.ok && exported.result, `export failed: ${JSON.stringify(exported)}`);
    check(exported.result.mime === 'application/json', `unexpected MIME: ${exported.result.mime}`);
    JSON.parse(exported.result.text); // runner compares the complete JSON to native

    const sensitivityModel = {
      schema_version: '1.0.0',
      variables: [
        { name: 'Z', levels: 2 },
        { name: 'X', levels: 2 },
        { name: 'Y', levels: 2 },
      ],
      edges: [
        { from: 'Z', to: 'X' },
        { from: 'X', to: 'Y' },
      ],
      latent_sets: [{ members: ['X', 'Y'] }],
      query: 'ATE(X -> Y)',
      constraints: ['p{X(Z = 0) = 1} == delta'],
      parameters: [
        { name: 'delta', lower: '0', upper: '1' },
        { name: 'unused', lower: '1/4', upper: '1/2' },
      ],
    };
    const sensitivity = await engine.solve(sensitivityModel);
    check(sensitivity.ok, `sensitivity solve: ${JSON.stringify(sensitivity)}`);
    const probabilities = Object.fromEntries(
      Object.keys(sensitivity.result.observables).map((key) => [key, '1/4']),
    );
    const parameters = { delta: '1/2', unused: '1/4' };
    const single = await engine.evaluateWithParameters(
      sensitivity.result,
      probabilities,
      parameters,
      true,
    );
    const grid = await engine.evaluateParameterGrid(
      sensitivity.result,
      probabilities,
      [parameters, { delta: '0', unused: '1/4' }, { delta: 'bad', unused: '1/4' }],
      true,
    );
    check(
      single.ok &&
        grid.ok &&
        JSON.stringify(single.result) === JSON.stringify(grid.result.points[0].result),
      'single/grid mismatch',
    );
    check(
      single.result.lower === '-1/2' && single.result.upper === '1/2',
      'incorrect parameter bounds',
    );
    check(
      JSON.stringify(single.result.lower_active) === '[1,5,6,7]' &&
        JSON.stringify(single.result.upper_active) === '[4,5,6,7]',
      'incorrect active terms',
    );
    check(
      grid.result.points[1].error.code === 'infeasible' &&
        grid.result.points[2].error.code === 'invalid',
      'incorrect grid errors',
    );
    const rawRequest = `{"api_version":"1","bounds":${JSON.stringify(sensitivity.result)},"probabilities":${JSON.stringify(probabilities)},"points":[{"delta":0.50000000000000000001,"unused":0.25}]}`;
    const rawGrid = JSON.parse(await transport.call('evaluate_parameter_grid', rawRequest));
    check(rawGrid.result.points[0].error.code === 'infeasible', 'WASM lost decimal precision');

    const directTransport = createWasmTransport();
    const direct = createJsonEngine('wasm', directTransport);
    const cov = await engine.covariates({
      model: JSON.parse(covariateBase),
      covariate: 'W',
      levels: 2,
    });
    check(cov.ok && cov.result?.ca, `covariates failed: ${JSON.stringify(cov)}`);
    const average = cov.result.ca;
    const counts = [];
    const individuals = [];
    for (const w of [0, 1])
      for (const z of [0, 1])
        for (const x of [0, 1])
          for (const y of [0, 1]) {
            const count = w === 0 ? 0 : 1;
            counts.push([w, z, x, y, count]);
            if (count) individuals.push([w, z, x, y]);
          }
    const variables = ['W', 'Z', 'X', 'Y'];
    const inputs = [
      { counts: { variables, rows: counts } },
      { rows: { variables, rows: individuals } },
      {
        probabilities: Object.fromEntries(
          Object.entries(average.observables)
            .filter(([, o]) => o.given.W !== 0)
            .map(([symbol, o]) => [
              symbol,
              Object.keys(o.given).length === 0 ? (o.event.W === 0 ? '0' : '1') : '1/4',
            ]),
        ),
      },
    ];
    let averageRow;
    for (const input of inputs) {
      const workerResult = await engine.evaluateAny(average, input, true);
      const directResult = await direct.evaluateAny(average, input, true);
      check(
        workerResult.ok && directResult.ok,
        `average evaluation: ${JSON.stringify({ workerResult, directResult })}`,
      );
      check(
        JSON.stringify(workerResult) === JSON.stringify(directResult),
        'direct/worker average mismatch',
      );
      if (averageRow)
        check(
          JSON.stringify(workerResult.result.rows[0]) === JSON.stringify(averageRow),
          'average input mismatch',
        );
      averageRow = workerResult.result.rows[0];
    }
    check(averageRow.lower === '-1/2' && averageRow.upper === '1/2', 'average interval incorrect');
    check(
      averageRow.lower_detail.strata[0].weight === '0' &&
        averageRow.lower_detail.strata[0].bound === null,
      'empty stratum incorrect',
    );
    const fullProbabilities = Object.fromEntries(
      Object.entries(average.observables).map(([symbol, o]) => [
        symbol,
        Object.keys(o.given).length === 0 ? '1/2' : '1/4',
      ]),
    );
    fullProbabilities.p_W_0 = 'RAW_DECIMAL';
    const rawAverage = JSON.stringify({
      api_version: '1',
      bounds: average,
      probabilities: fullProbabilities,
      exact: true,
    }).replace('"RAW_DECIMAL"', '0.50000000000000000001');
    const decimalWorker = JSON.parse(await transport.call('evaluate', rawAverage));
    const decimalDirect = JSON.parse(await directTransport('evaluate', rawAverage));
    check(
      JSON.stringify(decimalWorker) === JSON.stringify(decimalDirect),
      'raw average transport mismatch',
    );
    check(
      decimalWorker.ok && !decimalWorker.result.rows[0].valid,
      'exact disjoint weights lost precision',
    );
    const rawDuplicate = rawAverage.replace(
      '"p_W_0":0.50000000000000000001',
      '"p_W_0":0,"p_W_0":1',
    );
    check(rawDuplicate !== rawAverage, 'duplicate test did not modify request');
    check(
      !JSON.parse(await transport.call('evaluate', rawDuplicate)).ok &&
        !JSON.parse(await directTransport('evaluate', rawDuplicate)).ok,
      'duplicate probability accepted',
    );
    const averageExport = await engine.exportAny(average, 'json');
    const directExport = await direct.exportAny(average, 'json');
    check(
      averageExport.ok && JSON.stringify(averageExport) === JSON.stringify(directExport),
      'average export mismatch',
    );
    const canonical = (value) => {
      if (Array.isArray(value)) return value.map(canonical);
      if (value && typeof value === 'object')
        return Object.fromEntries(
          Object.keys(value)
            .sort()
            .map((key) => [key, canonical(value[key])]),
        );
      return value;
    };
    check(
      JSON.stringify(canonical(JSON.parse(averageExport.result.text))) ===
        JSON.stringify(canonical(average)),
      'average export roundtrip mismatch',
    );

    // Cancel an actual slow solve on the already-initialized worker; no mocked
    // transport or wasm. The collateral request must fail when it is terminated.
    const generation = transport.generation;
    const initialWorker = transport.worker;
    const controller = new AbortController();
    const abortRequest = JSON.stringify({ api_version: '1', model: JSON.parse(slowModel) });
    let signalStarted;
    let settled = false;
    const started = new Promise((resolve) => {
      signalStarted = resolve;
    });
    const pending = transport.call('solve', abortRequest, {
      signal: controller.signal,
      onProgress: (progress) => {
        if (progress.phase === 'construct' && progress.fraction === 0) signalStarted();
      },
    });
    // Attach rejection handlers before abort to avoid unhandled rejections.
    const pendingResult = pending.then(
      () => {
        settled = true;
        return { resolved: true };
      },
      (error) => {
        settled = true;
        return { name: error.name, message: error.message };
      },
    );
    const collateral = transport.call('version', JSON.stringify({ api_version: '1' }));
    const collateralResult = collateral.then(
      () => ({ resolved: true }),
      (error) => ({ name: error.name, message: error.message }),
    );
    await Promise.race([
      started,
      pendingResult.then(() => {
        throw new Error('solve finished before starting');
      }),
    ]);
    await new Promise((resolve) => setTimeout(resolve, 20));
    check(!settled, 'slow solve finished before cancellation');
    check(
      transport.pendingCount === 2 && transport.worker === initialWorker,
      'worker calls not pending before cancellation',
    );
    controller.abort();
    const cancelled = await pendingResult;
    const other = await collateralResult;
    check(cancelled.name === 'AbortError', `abort outcome: ${JSON.stringify(cancelled)}`);
    check(other.name === 'WorkerTransportError', `collateral outcome: ${JSON.stringify(other)}`);
    check(transport.worker === null && transport.pendingCount === 0, 'worker not terminated');
    const again = await engine.solve(parsedModel);
    check(again.ok && again.result, `reinitialized solve failed: ${JSON.stringify(again)}`);
    check(
      transport.worker !== initialWorker && transport.generation > generation,
      'worker not recreated',
    );
    check(
      JSON.stringify(again.result) === JSON.stringify(solve.result),
      'reinitialized solve differs',
    );
    return {
      solve: solve.result,
      exported: exported.result,
      cancelled,
      other,
      generationBefore: generation,
      generationAfter: transport.generation,
    };
  } finally {
    transport.dispose();
  }
}

try {
  output.textContent = JSON.stringify(await run());
  output.dataset.status = 'done';
} catch (error) {
  output.textContent = error?.stack || String(error);
  output.dataset.status = 'error';
}
