import { createJsonEngine, WorkerTransport } from '@causaloptim2/engine';
import workerUrl from '@causaloptim2/engine/worker?worker&url';
import model from '../../../../corpus/cases/iv_ate.cobound?raw';
import slowModel from '../../../../corpus/cases/two_ivs.cobound?raw';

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
