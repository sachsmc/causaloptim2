import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import {
  Background,
  Controls,
  MarkerType,
  ReactFlow,
  useEdgesState,
  useNodesState,
  type Edge,
  type Node,
  type OnConnect,
  type Connection,
} from '@xyflow/react';
import { AutoFit } from './AutoFit';
import { nodeTypes } from './nodes';
import '@xyflow/react/dist/style.css';
import { useAnalysis } from '../analysis/store';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import type { Cobound } from '../model/types';
import { isValidVariableName } from './edit';
import { applyFix, offendingEdge, offendingLatentIndex, THEOREM_BY_CODE } from './fixes';
import { useGraphHistory } from './graphStore';
import { graphOf } from './layout';

/** Model-size complexity thresholds: |q| at/above warn, far above is large. */
export const SIZE_WARN_AT = 1000;
export const SIZE_LARGE_AT = 10000;

export function sizeStatus(n: number): 'ok' | 'warn' | 'large' {
  if (n >= SIZE_LARGE_AT) return 'large';
  if (n >= SIZE_WARN_AT) return 'warn';
  return 'ok';
}

interface Selection {
  node?: string;
  directed?: { from: string; to: string };
  latent?: { a: string; b: string; index: number };
}

/** Editable graph pane (card A2): draw, side shading, live diagnostics, size meter. */
export function GraphPane() {
  const doc = useProject((s) => s.doc);
  const loadGeneration = useProject((s) => s.loadGeneration);
  const compile = useAnalysis((s) => s.compile);
  const hint = useGraphHistory();
  const resetHistory = useGraphHistory((s) => s.reset);
  const canvas = useRef<HTMLDivElement>(null);

  const [selection, setSelection] = useState<Selection>({});
  const [nodes, setNodes, onNodesChange] = useNodesState<Node>([]);
  const [edges, setEdges, onEdgesChange] = useEdgesState<Edge>([]);

  // History is per project: loading another file clears it. (Selection is guarded
  // against the loaded document instead of being reset in an effect.)
  useEffect(() => {
    resetHistory();
  }, [loadGeneration, resetHistory]);

  const compiled = compile.result;
  const diagnostics = compile.diagnostics;
  const sides = useMemo(() => compiled?.sides ?? doc?.sides ?? null, [compiled, doc]);

  const diagNodes = useMemo(
    () => new Set(diagnostics.flatMap((d) => d.nodes ?? [])),
    [diagnostics],
  );
  const diagEdges = useMemo(() => {
    const out = new Set<string>();
    if (!doc) return out;
    for (const d of diagnostics) {
      const e = offendingEdge(doc, d);
      if (e) out.add(`${e.from}->${e.to}`);
    }
    return out;
  }, [diagnostics, doc]);
  const diagLatent = useMemo(() => {
    const out = new Set<number>();
    for (const d of diagnostics) {
      const i = offendingLatentIndex(d);
      if (i !== null) out.add(i);
    }
    return out;
  }, [diagnostics]);

  // Sync the canvas from the document (positions, sides, highlight, added confounding).
  useEffect(() => {
    if (!doc) {
      setNodes([]);
      setEdges([]);
      return;
    }
    const g = graphOf(doc);
    const sideOf = (name: string): 'left' | 'right' | undefined =>
      sides?.left.includes(name) ? 'left' : sides?.right.includes(name) ? 'right' : undefined;
    setNodes(
      g.nodes.map((n) => ({
        id: n.id,
        position: { x: n.x, y: n.y },
        data: {
          label: n.label,
          side: n.kind === 'variable' ? sideOf(n.id) : undefined,
          diag: n.kind === 'variable' && diagNodes.has(n.id),
        },
        draggable: n.kind === 'variable',
        connectable: n.kind === 'variable',
        type: n.kind,
      })),
    );
    const added: { from: string; to: string; side: string }[] =
      compiled?.model_used?.latent_sets_added?.flatMap((a) =>
        a.members.length === 2
          ? [{ from: a.members[0] as string, to: a.members[1] as string, side: a.side }]
          : [],
      ) ?? [];
    const rfEdges: Edge[] = g.edges.map((e) => {
      const isDiag =
        (e.kind === 'directed' && diagEdges.has(`${e.source}->${e.target}`)) ||
        (e.kind === 'latent' && e.id.startsWith('l:') && diagLatent.has(Number(e.id.slice(2))));
      const isAdded = added.some((a) => a.from === e.source && a.to === e.target);
      return {
        id: e.id,
        source: e.source,
        target: e.target,
        sourceHandle: e.kind === 'directed' ? 'out' : e.bidirected ? 'top' : 'bottom',
        targetHandle: e.kind === 'directed' ? 'in' : 'top-in',
        animated: false,
        interactionWidth: 20,
        className:
          [isDiag ? 'edge-diag' : '', isAdded ? 'edge-added' : ''].filter(Boolean).join(' ') ||
          undefined,
        label: e.monotone ? 'monotone' : undefined,
        style:
          e.kind === 'latent'
            ? {
                stroke: isDiag ? 'var(--danger)' : 'var(--graph-latent)',
                strokeDasharray: '6 4',
                strokeWidth: isDiag ? 2.5 : 1.5,
              }
            : {
                stroke: isDiag ? 'var(--danger)' : 'var(--text-muted)',
                strokeWidth: isDiag ? 2.5 : e.monotone ? 3 : 1.5,
              },
        markerEnd:
          e.kind === 'latent' && !e.bidirected ? undefined : { type: MarkerType.ArrowClosed },
        markerStart: e.bidirected ? { type: MarkerType.ArrowClosed } : undefined,
      };
    });
    for (const a of added) {
      if (g.edges.some((e) => e.source === a.from && e.target === a.to && e.kind === 'latent'))
        continue;
      rfEdges.push({
        id: `added:${a.side}:${a.from}+${a.to}`,
        source: a.from,
        target: a.to,
        sourceHandle: 'top',
        targetHandle: 'top-in',
        animated: false,
        interactionWidth: 20,
        className: 'edge-added',
        style: { stroke: 'var(--warning)', strokeDasharray: '2 5', strokeWidth: 1.5 },
        markerEnd: { type: MarkerType.ArrowClosed },
        markerStart: { type: MarkerType.ArrowClosed },
      });
    }
    setEdges(rfEdges);
  }, [doc, sides, compiled, diagNodes, diagEdges, diagLatent, setNodes, setEdges]);

  if (!doc) {
    return (
      <Pane area="graph" title="Graph" shortcut="Alt+1" bodyClassName="graph-pane-body">
        <p className="placeholder" style={{ padding: 10 }}>
          Open or create a project to draw the causal graph.
        </p>
      </Pane>
    );
  }

  const names = doc.variables.map((v) => v.name);
  const onConnect: OnConnect = (c: Connection) => {
    if (!c.source || !c.target) return;
    const latent =
      c.sourceHandle === 'top' || c.targetHandle === 'top' || c.targetHandle === 'top-in';
    if (latent) hint.addLatentArc(c.source, c.target);
    else hint.addEdge(c.source, c.target);
  };

  const onNodeDragStop = (_e: unknown, node: Node) => {
    if (doc.variables.some((v) => v.name === node.id)) {
      hint.setNodePosition(node.id, node.position.x, node.position.y);
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) hint.redo();
      else hint.undo();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      hint.redo();
    }
  };

  const runFix = (index: number) => {
    const diag = diagnostics[index];
    if (!diag) return;
    const next = applyFix(doc, diag, sides);
    if (next) hint.commit(() => next);
  };

  return (
    <Pane area="graph" title="Graph" shortcut="Alt+1" bodyClassName="graph-pane-body">
      <ul className="visually-hidden" aria-label="Graph structure">
        {doc.variables.map((v) => (
          <li key={v.name}>
            Variable {v.name}, {v.levels} levels
          </li>
        ))}
        {doc.edges.map((e) => (
          <li key={`${e.from}-${e.to}`}>
            {e.from} causes {e.to}
          </li>
        ))}
        {(doc.latent_sets ?? []).map((l, i) => (
          <li key={i}>unmeasured common cause of {l.members.join(', ')}</li>
        ))}
      </ul>

      <div className="graph-editor">
        <div className="graph-toolbar" role="toolbar" aria-label="Graph editing">
          <button
            type="button"
            className="btn"
            disabled={!hint.canUndo}
            onClick={hint.undo}
            data-testid="undo"
          >
            Undo
          </button>
          <button
            type="button"
            className="btn"
            disabled={!hint.canRedo}
            onClick={hint.redo}
            data-testid="redo"
          >
            Redo
          </button>
          <button type="button" className="btn" onClick={hint.autoLayout} data-testid="auto-layout">
            Auto-layout
          </button>
          <label>
            Variable{' '}
            <input
              id="new-var-name"
              data-testid="new-var-name"
              size={8}
              defaultValue=""
              placeholder="W"
            />
          </label>
          <label>
            Levels{' '}
            <input
              id="new-var-levels"
              data-testid="new-var-levels"
              type="number"
              min={2}
              max={20}
              defaultValue={2}
              style={{ width: 52 }}
            />
          </label>
          <button
            type="button"
            className="btn"
            data-testid="add-variable"
            onClick={() => {
              const name = (
                document.getElementById('new-var-name') as HTMLInputElement
              ).value.trim();
              const levels = Number(
                (document.getElementById('new-var-levels') as HTMLInputElement).value,
              );
              if (name) hint.addVariable(name, levels || 2);
            }}
          >
            Add variable
          </button>
        </div>

        {/* The canvas handles Ctrl/Cmd+Z for undo; a labelled group with one shortcut handler. */}
        {/* eslint-disable jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/no-noninteractive-tabindex */}
        <div
          className="graph-canvas"
          data-testid="graph-canvas"
          ref={canvas}
          role="group"
          aria-label="Graph drawing"
          tabIndex={0}
          onKeyDown={onKeyDown}
        >
          <ReactFlow
            nodes={nodes}
            nodeTypes={nodeTypes}
            edges={edges}
            onNodesChange={onNodesChange}
            onEdgesChange={onEdgesChange}
            onConnect={onConnect}
            onNodeDragStop={onNodeDragStop}
            onNodeClick={(_e, n) => {
              if (names.includes(n.id)) setSelection({ node: n.id });
            }}
            onEdgeClick={(_e, e) => {
              if (e.id.startsWith('e:')) {
                setSelection({ directed: { from: e.source, to: e.target } });
              } else if (e.id.startsWith('l:')) {
                // `l:<index>` for an arc; `l:<index>:<member>` for a set with underlay nodes.
                const index = Number(e.id.slice(2).split(':')[0]);
                const set = (doc.latent_sets ?? [])[index];
                if (set) {
                  setSelection({
                    latent: { a: set.members[0] as string, b: set.members[1] as string, index },
                  });
                }
              }
            }}
            fitView
            fitViewOptions={{ padding: 0.3 }}
            proOptions={{ hideAttribution: true }}
          >
            <Background />
            <Controls showInteractive={false} />
            <AutoFit target={canvas} />
          </ReactFlow>
        </div>

        <div className="graph-side" data-testid="graph-sides">
          <span data-testid="side-left">L (conditioning): {sides?.left.join(', ') || '—'}</span>
          <span data-testid="side-right">R (outcome): {sides?.right.join(', ') || '—'}</span>
          <span className="placeholder">Shading follows the engine sides.</span>
        </div>

        <SizeMeter sizes={compiled?.sizes ?? null} pending={compile.pending} />
        <DiagnosticsOverlay diagnostics={diagnostics} onApply={runFix} />
        <AddedConfounding modelUsed={compiled?.model_used ?? null} />

        <SelectionInspector
          doc={doc}
          selection={selection}
          setSelection={setSelection}
          sides={sides}
          hint={hint}
        />
      </div>
    </Pane>
  );
}

function SizeMeter({
  sizes,
  pending,
}: {
  sizes: { n_response_types: number; n_observables: number } | null;
  pending: boolean;
}) {
  if (!sizes) {
    return (
      <div className="graph-size-meter" data-testid="size-meter">
        <span className="placeholder">{pending ? 'Checking…' : 'No size estimate yet.'}</span>
      </div>
    );
  }
  const q = sizes.n_response_types;
  const p = sizes.n_observables;
  const status = sizeStatus(q);
  return (
    <div className="graph-size-meter" data-testid="size-meter" data-status={status}>
      <span>
        |q| = {q} response types · |p| = {p} observables
      </span>
      {status !== 'ok' && (
        <span role="status" className="size-meter-warning">
          {status === 'large'
            ? `Complexity warning: |q| = ${q} is very large; the solve may be slow.`
            : `Complexity warning: |q| = ${q} is large.`}
        </span>
      )}
    </div>
  );
}

function DiagnosticsOverlay({
  diagnostics,
  onApply,
}: {
  diagnostics: {
    code: string;
    severity: string;
    message: string;
    fix: string | null;
    theorem?: string | null;
    path?: string | null;
  }[];
  onApply(index: number): void;
}) {
  const errors = diagnostics.filter((d) => d.severity === 'error');
  return (
    <div className="graph-diagnostics" data-testid="diagnostics-overlay">
      {diagnostics.length === 0 ? (
        <p className="placeholder" data-testid="no-errors">
          No diagnostics.
        </p>
      ) : (
        <ul className="diagnostics" aria-label="Graph diagnostics">
          {diagnostics.map((d, i) => (
            <li key={i} className={`sev-${d.severity}`} data-testid={`diagnostic-${d.code}`}>
              <code>{d.code}</code> {d.message}
              {THEOREM_BY_CODE[d.code] && (
                <span className="placeholder"> Lean: {THEOREM_BY_CODE[d.code]}</span>
              )}
              {d.severity === 'error' && d.fix && (
                <button
                  type="button"
                  className="btn"
                  data-testid="apply-fix"
                  data-code={d.code}
                  onClick={() => onApply(i)}
                >
                  Apply fix: {d.fix}
                </button>
              )}
            </li>
          ))}
        </ul>
      )}
      {errors.length === 0 && diagnostics.length > 0 && (
        <p className="placeholder" data-testid="no-errors">
          No errors.
        </p>
      )}
    </div>
  );
}

function AddedConfounding({
  modelUsed,
}: {
  modelUsed: { latent_sets_added?: { side: 'left' | 'right'; members: string[] }[] } | null;
}) {
  const added = modelUsed?.latent_sets_added ?? [];
  if (added.length === 0) return null;
  return (
    <div className="graph-added" data-testid="added-confounding">
      <strong>Drawn vs used (added confounding, dashed):</strong>{' '}
      {added.map((a, i) => (
        <span key={i} data-testid="added-confounding-item">
          {a.side === 'left' ? 'L' : 'R'} {`{${a.members.join(', ')}}`}
        </span>
      ))}
    </div>
  );
}

function SelectionInspector({
  doc,
  selection,
  setSelection,
  sides,
  hint,
}: {
  doc: Cobound;
  selection: Selection;
  setSelection(s: Selection): void;
  sides: { left: string[]; right: string[] } | null;
  hint: ReturnType<typeof useGraphHistory.getState>;
}) {
  const names = doc.variables.map((v) => v.name);
  const [from, setFrom] = useState(names[0] ?? '');
  const [to, setTo] = useState(names[1] ?? '');
  const [ca, setCA] = useState(names[0] ?? '');
  const [cb, setCB] = useState(names[1] ?? '');
  const [groupA, setGroupA] = useState(0);
  const [groupB, setGroupB] = useState(1);

  // Clamp stale select state during render instead of syncing it with an effect.
  const fromSel = names.includes(from) ? from : (names[0] ?? '');
  const toSel = names.includes(to) ? to : (names[1] ?? names[0] ?? '');
  const caSel = names.includes(ca) ? ca : (names[0] ?? '');
  const cbSel = names.includes(cb) ? cb : (names[1] ?? names[0] ?? '');

  // The override editor sets the partition directly (no closure): inadmissible
  // partitions are exactly what the Condition 1/2 diagnostics report, and the
  // suggested fix is what adds the forced closure back.
  const moveTo = (name: string, side: 'left' | 'right') => {
    const effective = sides ?? {
      left: names.filter((n) => n !== name),
      right: names.filter((n) => n === name),
    };
    const nextRight = new Set(effective.right);
    if (side === 'right') nextRight.add(name);
    else nextRight.delete(name);
    const right = names.filter((n) => nextRight.has(n));
    const left = names.filter((n) => !nextRight.has(n));
    hint.commit((d) => ({ ...d, sides: { left, right } }));
  };

  const mono = new Set((doc.monotone_edges ?? []).map((e) => `${e.from}->${e.to}`));
  const latentSets = doc.latent_sets ?? [];
  // Guard against a selection left behind by a project load before history reset ran.
  const nodeSel = selection.node && names.includes(selection.node) ? selection.node : null;
  const directedSel =
    selection.directed &&
    doc.edges.some((e) => e.from === selection.directed?.from && e.to === selection.directed?.to)
      ? selection.directed
      : null;
  const latentSel =
    selection.latent && selection.latent.index >= 0 && selection.latent.index < latentSets.length
      ? selection.latent
      : null;

  return (
    <div className="graph-inspector" data-testid="graph-inspector">
      <div className="graph-form-row">
        <label>
          From{' '}
          <select
            data-testid="add-edge-from"
            value={fromSel}
            onChange={(e) => setFrom(e.target.value)}
          >
            {names.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <label>
          To{' '}
          <select data-testid="add-edge-to" value={toSel} onChange={(e) => setTo(e.target.value)}>
            {names.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="btn"
          data-testid="add-edge"
          onClick={() => hint.addEdge(fromSel, toSel)}
        >
          Add edge
        </button>
        <label>
          Confounding{' '}
          <select data-testid="confounding-a" value={caSel} onChange={(e) => setCA(e.target.value)}>
            {names.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <label>
          ↔{' '}
          <select data-testid="confounding-b" value={cbSel} onChange={(e) => setCB(e.target.value)}>
            {names.map((n) => (
              <option key={n} value={n}>
                {n}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="btn"
          data-testid="add-confounding"
          onClick={() => hint.addLatentArc(caSel, cbSel)}
        >
          Add confounding
        </button>
      </div>

      <div className="graph-form-row">
        <span>Group arcs:</span>
        <label>
          First{' '}
          <select
            data-testid="group-a"
            value={groupA}
            onChange={(e) => setGroupA(Number(e.target.value))}
          >
            {latentSets.map((l, i) => (
              <option key={i} value={i}>
                #{i} {`{${l.members.join(', ')}}`}
              </option>
            ))}
          </select>
        </label>
        <label>
          Second{' '}
          <select
            data-testid="group-b"
            value={groupB}
            onChange={(e) => setGroupB(Number(e.target.value))}
          >
            {latentSets.map((l, i) => (
              <option key={i} value={i}>
                #{i} {`{${l.members.join(', ')}}`}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="btn"
          data-testid="group-latent"
          disabled={latentSets.length < 2}
          onClick={() => hint.mergeLatentSets([groupA, groupB])}
        >
          Merge into one latent set
        </button>
        <button
          type="button"
          className="btn"
          data-testid="clear-sides"
          disabled={!doc.sides}
          onClick={hint.clearSidesOverride}
        >
          Use automatic sides
        </button>
      </div>

      <div className="graph-form-row" data-testid="side-override">
        <span>Side override:</span>
        {names.map((n) => {
          const side = sides?.left.includes(n)
            ? 'left'
            : sides?.right.includes(n)
              ? 'right'
              : undefined;
          return (
            <span key={n}>
              {n}:{' '}
              <button
                type="button"
                className="btn"
                data-testid={`side-${n}-left`}
                aria-pressed={side === 'left'}
                onClick={() => moveTo(n, 'left')}
              >
                L
              </button>
              <button
                type="button"
                className="btn"
                data-testid={`side-${n}-right`}
                aria-pressed={side === 'right'}
                onClick={() => moveTo(n, 'right')}
              >
                R
              </button>
            </span>
          );
        })}
      </div>

      {nodeSel && (
        <div className="graph-form-row" data-testid="node-inspector" key={nodeSel}>
          <span>
            <strong>{nodeSel}</strong>
          </span>
          <label>
            Name <input id="rename-value" data-testid="rename-input" defaultValue={nodeSel} />
          </label>
          <button
            type="button"
            className="btn"
            data-testid="rename-variable"
            onClick={() => {
              const next = (
                document.getElementById('rename-value') as HTMLInputElement
              ).value.trim();
              if (next && isValidVariableName(next, doc)) {
                hint.renameVariable(nodeSel as string, next);
                setSelection({});
              }
            }}
          >
            Rename
          </button>
          <label>
            Levels{' '}
            <input
              id="levels-value"
              data-testid="levels-input"
              type="number"
              min={2}
              max={20}
              defaultValue={doc.variables.find((v) => v.name === nodeSel)?.levels ?? 2}
              style={{ width: 52 }}
            />
          </label>
          <button
            type="button"
            className="btn"
            data-testid="set-levels"
            onClick={() => {
              const n = Number((document.getElementById('levels-value') as HTMLInputElement).value);
              if (Number.isFinite(n)) hint.setLevels(nodeSel as string, n);
            }}
          >
            Set levels
          </button>
          <button
            type="button"
            className="btn"
            data-testid="delete-variable"
            onClick={() => {
              hint.deleteVariable(nodeSel as string);
              setSelection({});
            }}
          >
            Delete variable
          </button>
        </div>
      )}

      {directedSel && (
        <div className="graph-form-row" data-testid="edge-inspector">
          <span>
            Edge {directedSel.from} → {directedSel.to}
          </span>
          <button
            type="button"
            className="btn"
            data-testid="toggle-monotone"
            aria-pressed={mono.has(`${directedSel.from}->${directedSel.to}`)}
            onClick={() => hint.toggleMonotone(directedSel.from, directedSel.to)}
          >
            {mono.has(`${directedSel.from}->${directedSel.to}`) ? 'Monotone: on' : 'Monotone: off'}
          </button>
          <button
            type="button"
            className="btn"
            data-testid="delete-edge"
            onClick={() => {
              hint.removeEdge(directedSel.from, directedSel.to);
              setSelection({});
            }}
          >
            Delete edge
          </button>
        </div>
      )}

      {latentSel && (
        <div className="graph-form-row" data-testid="latent-inspector">
          <span>
            Confounding set {'{'}
            {((doc.latent_sets ?? [])[latentSel.index]?.members ?? []).join(', ')}
            {'}'}
          </span>
          <button
            type="button"
            className="btn"
            data-testid="delete-latent"
            onClick={() => {
              const idx = latentSel.index;
              const set = (doc.latent_sets ?? [])[idx];
              if (set && set.members.length === 2) {
                hint.removeLatentArc(set.members[0] as string, set.members[1] as string);
              } else {
                hint.removeLatentSet(idx);
              }
              setSelection({});
            }}
          >
            Delete confounding arc
          </button>
        </div>
      )}

      {!nodeSel && !directedSel && !latentSel && (
        <p className="placeholder">
          Click a variable or an edge to edit it. Drag between variables to add an edge.
        </p>
      )}
    </div>
  );
}
