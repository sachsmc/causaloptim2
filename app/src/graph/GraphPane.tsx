import {
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type FormEvent,
  type KeyboardEvent,
} from 'react';
import {
  Background,
  ConnectionMode,
  Controls,
  MarkerType,
  ReactFlow,
  useEdgesState,
  useNodesState,
  type Edge,
  type Node,
  type OnConnect,
  type Connection,
  type OnBeforeDelete,
} from '@xyflow/react';
import { AutoFit, FIT_PADDING } from './AutoFit';
import { bendFor, edgeTypes } from './edges';
import { nodeTypes } from './nodes';
import '@xyflow/react/dist/style.css';
import { useAnalysis } from '../analysis/store';
import { Pane } from '../layout/Pane';
import { Splitter } from '../layout/Splitter';
import { useLayout } from '../layout/store';
import { useProject } from '../project/store';
import type { Cobound } from '../model/types';
import {
  deleteVariable,
  isValidVariableName,
  removeEdge,
  removeLatentArc,
  removeLatentSet,
} from './edit';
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

/** What a drag from one variable onto another adds. */
export type DrawMode = 'causal' | 'confounding';

interface Selection {
  node?: string;
  directed?: { from: string; to: string };
  latent?: { a: string; b: string; index: number };
}

const HELP_KEY = 'causaloptim2.graphHelp';

function initialHelpOpen(): boolean {
  try {
    return localStorage.getItem(HELP_KEY) !== 'closed';
  } catch {
    return true;
  }
}

/** Remove the drawn graph elements a Delete/Backspace press selected, as one undo step. */
export function deleteElements(
  doc: Cobound,
  nodeIds: string[],
  edges: { id: string; source: string; target: string }[],
): Cobound {
  let next = doc;
  // Latent sets first, highest index first, so earlier indexes stay valid.
  const latentIdx = [
    ...new Set(
      edges.filter((e) => e.id.startsWith('l:')).map((e) => Number(e.id.slice(2).split(':')[0])),
    ),
  ].sort((a, b) => b - a);
  for (const i of latentIdx) {
    const set = (next.latent_sets ?? [])[i];
    if (!set) continue;
    next =
      set.members.length === 2
        ? removeLatentArc(next, set.members[0] as string, set.members[1] as string)
        : removeLatentSet(next, i);
  }
  for (const e of edges) {
    if (e.id.startsWith('e:')) next = removeEdge(next, e.source, e.target);
  }
  for (const n of nodeIds) {
    if (next.variables.some((v) => v.name === n)) next = deleteVariable(next, n);
  }
  return next;
}

/** Editable graph pane (card A2): draw, side shading, live diagnostics, size meter. */
export function GraphPane() {
  const doc = useProject((s) => s.doc);
  const loadGeneration = useProject((s) => s.loadGeneration);
  const compile = useAnalysis((s) => s.compile);
  const hint = useGraphHistory();
  const resetHistory = useGraphHistory((s) => s.reset);
  const canvasSplit = useLayout((s) => s.sizes.graphCanvas);
  const setSize = useLayout((s) => s.setSize);
  const resetSize = useLayout((s) => s.resetSize);
  const canvas = useRef<HTMLDivElement>(null);

  const [selection, setSelection] = useState<Selection>({});
  const [mode, setMode] = useState<DrawMode>('causal');
  const [helpOpen, setHelpOpen] = useState(initialHelpOpen);
  const [feedback, setFeedback] = useState<{ text: string; tone: 'ok' | 'info' } | null>(null);
  const [refit, setRefit] = useState(0);
  const [newName, setNewName] = useState('');
  const [newLevels, setNewLevels] = useState(2);
  const [nameError, setNameError] = useState<string | null>(null);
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

  // Only errors and warnings outline nodes and edges; informational notes (e.g. the
  // engine adding confounding, M110) are listed below the canvas without alarming
  // red outlines on every variable.
  const flagged = useMemo(
    () => diagnostics.filter((d) => d.severity === 'error' || d.severity === 'warning'),
    [diagnostics],
  );
  const diagNodes = useMemo(() => new Set(flagged.flatMap((d) => d.nodes ?? [])), [flagged]);
  const diagEdges = useMemo(() => {
    const out = new Set<string>();
    if (!doc) return out;
    for (const d of flagged) {
      const e = offendingEdge(doc, d);
      if (e) out.add(`${e.from}->${e.to}`);
    }
    return out;
  }, [flagged, doc]);
  const diagLatent = useMemo(() => {
    const out = new Set<number>();
    for (const d of flagged) {
      const i = offendingLatentIndex(d);
      if (i !== null) out.add(i);
    }
    return out;
  }, [flagged]);

  // Sync the canvas from the document (positions, sides, highlight, added confounding).
  // React Flow's own selection state is carried over so a resync keeps the highlight.
  useEffect(() => {
    if (!doc) {
      setNodes([]);
      setEdges([]);
      return;
    }
    const g = graphOf(doc);
    const sideOf = (name: string): 'left' | 'right' | undefined =>
      sides?.left.includes(name) ? 'left' : sides?.right.includes(name) ? 'right' : undefined;
    setNodes((prev) => {
      const selected = new Set(prev.filter((n) => n.selected).map((n) => n.id));
      return g.nodes.map((n) => ({
        id: n.id,
        position: { x: n.x, y: n.y },
        data: {
          label: n.label,
          side: n.kind === 'variable' ? sideOf(n.id) : undefined,
          diag: n.kind === 'variable' && diagNodes.has(n.id),
        },
        draggable: n.kind === 'variable',
        connectable: n.kind === 'variable',
        deletable: n.kind === 'variable',
        selected: selected.has(n.id),
        type: n.kind,
      }));
    });
    const added: { from: string; to: string; side: string }[] =
      compiled?.model_used?.latent_sets_added?.flatMap((a) =>
        a.members.length === 2
          ? [{ from: a.members[0] as string, to: a.members[1] as string, side: a.side }]
          : [],
      ) ?? [];
    // Routing: bow causal edges around nodes they would cross; confounding arcs rise
    // over a row of variables (top handles) or bulge left of a column (left handles).
    const pos = new Map(g.nodes.filter((n) => n.kind === 'variable').map((n) => [n.id, n]));
    const arcDir = (a: string, b: string): 'up' | 'left' => {
      const p = pos.get(a);
      const q = pos.get(b);
      if (!p || !q) return 'up';
      return Math.abs(p.x - q.x) >= 0.8 * Math.abs(p.y - q.y) ? 'up' : 'left';
    };
    const arcHandle = (dir: 'up' | 'left') => (dir === 'up' ? 'top' : 'in');
    const rfEdges: Edge[] = g.edges.map((e) => {
      const isArc = e.kind === 'latent' && e.bidirected;
      const dir = isArc ? arcDir(e.source, e.target) : 'up';
      const s0 = pos.get(e.source);
      const t0 = pos.get(e.target);
      const bend =
        e.kind === 'directed' && s0 && t0
          ? bendFor(
              s0,
              t0,
              [...pos.values()].filter((n) => n.id !== e.source && n.id !== e.target),
            )
          : 0;
      const isDiag =
        (e.kind === 'directed' && diagEdges.has(`${e.source}->${e.target}`)) ||
        (e.kind === 'latent' && e.id.startsWith('l:') && diagLatent.has(Number(e.id.slice(2))));
      const isAdded = added.some((a) => a.from === e.source && a.to === e.target);
      return {
        id: e.id,
        source: e.source,
        target: e.target,
        type: e.kind === 'directed' ? 'causal' : isArc ? 'arc' : 'default',
        data: e.kind === 'directed' ? { bend } : { dir },
        sourceHandle: e.kind === 'directed' ? 'out' : isArc ? arcHandle(dir) : 'bottom',
        targetHandle: e.kind === 'directed' ? 'in' : isArc ? arcHandle(dir) : 'top',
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
      const dir = arcDir(a.from, a.to);
      rfEdges.push({
        id: `added:${a.side}:${a.from}+${a.to}`,
        source: a.from,
        target: a.to,
        type: 'arc',
        data: { dir },
        sourceHandle: arcHandle(dir),
        targetHandle: arcHandle(dir),
        animated: false,
        interactionWidth: 20,
        className: 'edge-added',
        deletable: false,
        selectable: false,
        style: { stroke: 'var(--warning)', strokeDasharray: '2 5', strokeWidth: 1.5 },
        markerEnd: { type: MarkerType.ArrowClosed },
        markerStart: { type: MarkerType.ArrowClosed },
      });
    }
    setEdges((prev) => {
      const selected = new Set(prev.filter((e) => e.selected).map((e) => e.id));
      return rfEdges.map((e) => (selected.has(e.id) ? { ...e, selected: true } : e));
    });
  }, [doc, sides, compiled, diagNodes, diagEdges, diagLatent, setNodes, setEdges]);

  // Feedback after a drag fades after a few seconds.
  useEffect(() => {
    if (!feedback) return;
    const t = setTimeout(() => setFeedback(null), 4000);
    return () => clearTimeout(t);
  }, [feedback]);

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

  const connect = (from: string, to: string, kind: DrawMode) => {
    if (from === to || !names.includes(from) || !names.includes(to)) return;
    if (kind === 'causal') {
      if (doc.edges.some((e) => e.from === from && e.to === to)) {
        setFeedback({ text: `${from} → ${to} is already in the graph.`, tone: 'info' });
        return;
      }
      hint.addEdge(from, to);
      setFeedback({ text: `Added the causal edge ${from} → ${to}.`, tone: 'ok' });
    } else {
      if ((doc.latent_sets ?? []).some((l) => l.members.includes(from) && l.members.includes(to))) {
        setFeedback({ text: `${from} and ${to} are already confounded.`, tone: 'info' });
        return;
      }
      hint.addLatentArc(from, to);
      setFeedback({ text: `Added unmeasured confounding ${from} ↔ ${to}.`, tone: 'ok' });
    }
  };

  const onConnect: OnConnect = (c: Connection) => {
    if (!c.source || !c.target) return;
    connect(c.source, c.target, mode);
  };

  const onBeforeDelete: OnBeforeDelete = async ({ nodes: ns, edges: es }) => {
    hint.commit((d) =>
      deleteElements(
        d,
        ns.map((n) => n.id),
        es,
      ),
    );
    setSelection({});
    // The document is the source of truth: the canvas resyncs from it.
    return false;
  };

  const onNodeDragStop = (_e: unknown, node: Node) => {
    if (doc.variables.some((v) => v.name === node.id)) {
      hint.setNodePosition(node.id, node.position.x, node.position.y);
    }
  };

  const undo = () => {
    hint.undo();
    setRefit((n) => n + 1);
  };
  const redo = () => {
    hint.redo();
    setRefit((n) => n + 1);
  };

  const onKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
      e.preventDefault();
      if (e.shiftKey) redo();
      else undo();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') {
      e.preventDefault();
      redo();
    }
  };

  const addVariable = (e: FormEvent) => {
    e.preventDefault();
    const name = newName.trim();
    if (!name) {
      setNameError('Type a name first.');
      return;
    }
    if (!isValidVariableName(name, doc)) {
      setNameError(
        names.includes(name)
          ? `${name} already exists.`
          : 'Use a letter, then letters, digits or _ (not a reserved word).',
      );
      return;
    }
    hint.addVariable(name, newLevels || 2);
    setNameError(null);
    setNewName('');
  };

  const toggleHelp = () => {
    const next = !helpOpen;
    setHelpOpen(next);
    try {
      localStorage.setItem(HELP_KEY, next ? 'open' : 'closed');
    } catch {
      // ignore unavailable storage
    }
  };

  const runFix = (index: number) => {
    const diag = diagnostics[index];
    if (!diag) return;
    const next = applyFix(doc, diag, sides);
    if (next) hint.commit(() => next);
  };

  const modeHint =
    mode === 'causal'
      ? 'Drag from a dot on one variable onto another to add a causal edge (from → to).'
      : 'Drag between two variables to add unmeasured confounding (↔): a hidden common cause.';

  return (
    <Pane
      area="graph"
      title="Graph"
      shortcut="Alt+1"
      bodyClassName="graph-pane-body"
      actions={
        <button
          type="button"
          className="btn btn-small"
          aria-expanded={helpOpen}
          aria-controls="graph-help"
          onClick={toggleHelp}
          data-testid="graph-help-toggle"
        >
          {helpOpen ? 'Hide help' : 'How to draw'}
        </button>
      }
    >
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

      <div
        className="graph-editor"
        style={{ '--graph-canvas': canvasSplit } as CSSProperties}
        data-mode={mode}
      >
        <div className="graph-toolbar" role="toolbar" aria-label="Graph editing">
          <button
            type="button"
            className="btn"
            disabled={!hint.canUndo}
            onClick={undo}
            aria-keyshortcuts="Control+Z"
            data-testid="undo"
          >
            Undo
          </button>
          <button
            type="button"
            className="btn"
            disabled={!hint.canRedo}
            onClick={redo}
            aria-keyshortcuts="Control+Shift+Z"
            data-testid="redo"
          >
            Redo
          </button>
          <button
            type="button"
            className="btn"
            onClick={() => {
              hint.autoLayout();
              setRefit((n) => n + 1);
            }}
            data-testid="auto-layout"
          >
            Auto-layout
          </button>
          <span className="toolbar-sep" aria-hidden="true" />
          <form className="graph-add-var" onSubmit={addVariable} aria-label="Add a variable">
            <label>
              Variable{' '}
              <input
                id="new-var-name"
                data-testid="new-var-name"
                size={6}
                value={newName}
                onChange={(e) => {
                  setNewName(e.target.value);
                  setNameError(null);
                }}
                placeholder="W"
                aria-invalid={nameError !== null}
                aria-describedby={nameError ? 'new-var-error' : undefined}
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
                value={newLevels}
                onChange={(e) => setNewLevels(Number(e.target.value))}
                style={{ width: 48 }}
              />
            </label>
            <button type="submit" className="btn" data-testid="add-variable">
              Add variable
            </button>
          </form>
          <span className="toolbar-sep" aria-hidden="true" />
          <fieldset className="segmented" data-testid="draw-mode">
            <legend>Drag adds</legend>
            <label className={mode === 'causal' ? 'checked' : ''}>
              <input
                type="radio"
                name="graph-draw-mode"
                value="causal"
                checked={mode === 'causal'}
                onChange={() => setMode('causal')}
                data-testid="mode-causal"
              />
              <span aria-hidden="true">→</span> Causal edge
            </label>
            <label className={mode === 'confounding' ? 'checked' : ''}>
              <input
                type="radio"
                name="graph-draw-mode"
                value="confounding"
                checked={mode === 'confounding'}
                onChange={() => setMode('confounding')}
                data-testid="mode-confounding"
              />
              <span aria-hidden="true">↔</span> Confounding
            </label>
          </fieldset>
        </div>
        {nameError && (
          <p className="graph-name-error" id="new-var-error" role="alert">
            {nameError}
          </p>
        )}
        <p
          className={`graph-hint${feedback ? ` graph-hint-${feedback.tone}` : ''}`}
          role="status"
          aria-live="polite"
          data-testid="graph-hint"
        >
          {feedback?.text ?? modeHint}
        </p>

        {/* The canvas handles Ctrl/Cmd+Z for undo; a labelled group with one shortcut handler. */}
        {/* eslint-disable jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/no-noninteractive-tabindex */}
        <div
          className="graph-canvas"
          data-testid="graph-canvas"
          role="group"
          aria-label="Graph drawing"
          tabIndex={0}
          onKeyDown={onKeyDown}
        >
          <div className="graph-flow" ref={canvas}>
            <ReactFlow
              nodes={nodes}
              nodeTypes={nodeTypes}
              edgeTypes={edgeTypes}
              edges={edges}
              onNodesChange={onNodesChange}
              onEdgesChange={onEdgesChange}
              onConnect={onConnect}
              onConnectEnd={(_e, state) => {
                if (!state.isValid && state.fromNode) {
                  setFeedback({
                    text: 'Drop the line onto another variable to connect them.',
                    tone: 'info',
                  });
                }
              }}
              connectionMode={ConnectionMode.Loose}
              connectionRadius={48}
              isValidConnection={(c) =>
                c.source !== c.target && names.includes(c.source) && names.includes(c.target)
              }
              connectionLineStyle={
                mode === 'confounding'
                  ? { stroke: 'var(--graph-latent)', strokeDasharray: '6 4', strokeWidth: 2 }
                  : { stroke: 'var(--accent)', strokeWidth: 2 }
              }
              onBeforeDelete={onBeforeDelete}
              deleteKeyCode={['Backspace', 'Delete']}
              onNodeDragStop={onNodeDragStop}
              onPaneClick={() => setSelection({})}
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
              fitViewOptions={{ padding: FIT_PADDING, maxZoom: 1.4 }}
              proOptions={{ hideAttribution: true }}
            >
              <Background />
              <Controls showInteractive={false} />
              <AutoFit target={canvas} refit={refit} />
            </ReactFlow>
            {names.length < 2 && (
              <p className="graph-empty" data-testid="graph-empty">
                {names.length === 0
                  ? 'No variables yet. Add one with the Variable box above.'
                  : 'Add a second variable, then drag between them to connect.'}
              </p>
            )}
          </div>
          {helpOpen && <GraphHelp onClose={toggleHelp} />}
        </div>
        {/* eslint-enable jsx-a11y/no-noninteractive-element-interactions, jsx-a11y/no-noninteractive-tabindex */}

        <Splitter
          orientation="horizontal"
          label="Resize the drawing and the graph details"
          value={canvasSplit}
          minPrev={120}
          minNext={40}
          onResize={(a, b) => setSize('graphCanvas', a / (a + b))}
          onReset={() => resetSize('graphCanvas')}
          testId="split-graph"
        />

        {/* Scrollable details must be keyboard reachable (axe scrollable-region-focusable). */}
        {/* eslint-disable jsx-a11y/no-noninteractive-tabindex */}
        <div
          className="graph-details"
          data-testid="graph-details"
          tabIndex={0}
          role="region"
          aria-label="Graph details"
        >
          <SelectionInspector
            doc={doc}
            selection={selection}
            setSelection={setSelection}
            hint={hint}
          />
          <AddByName doc={doc} connect={connect} />
          <DiagnosticsOverlay diagnostics={diagnostics} onApply={runFix} />
          <div className="graph-side" data-testid="graph-sides">
            <span data-testid="side-left">
              <span className="side-swatch side-swatch-left" aria-hidden="true" />L (conditioning):{' '}
              {sides?.left.join(', ') || '—'}
            </span>
            <span data-testid="side-right">
              <span className="side-swatch side-swatch-right" aria-hidden="true" />R (outcome):{' '}
              {sides?.right.join(', ') || '—'}
            </span>
          </div>
          <SizeMeter sizes={compiled?.sizes ?? null} pending={compile.pending} />
          <AddedConfounding modelUsed={compiled?.model_used ?? null} />
          <AdvancedGraph doc={doc} sides={sides} hint={hint} />
        </div>
        {/* eslint-enable jsx-a11y/no-noninteractive-tabindex */}
      </div>
    </Pane>
  );
}

/** How-to card over the canvas: drawing gestures and the legend of edge styles. */
function GraphHelp({ onClose }: { onClose(): void }) {
  return (
    <div className="graph-help" id="graph-help" data-testid="graph-help">
      <div className="graph-help-head">
        <strong>How to draw the graph</strong>
        <button
          type="button"
          className="btn btn-small"
          onClick={onClose}
          aria-label="Close the drawing help"
        >
          ×
        </button>
      </div>
      <ol>
        <li>
          <strong>Add variables</strong> with the <em>Variable</em> box (press Enter).
        </li>
        <li>
          <strong>Causal edge X → Y:</strong> with <em>Drag adds: → Causal edge</em> selected, hover
          X, drag from one of its dots and drop on Y. The edge points away from the variable you
          start from.
        </li>
        <li>
          <strong>Unmeasured confounding X ↔ Y</strong> (X and Y share a hidden common cause):
          select <em>↔ Confounding</em>, then drag between X and Y the same way.
        </li>
        <li>
          Prefer menus? Use <em>Add by name</em> below the drawing.
        </li>
        <li>
          <strong>Edit or delete:</strong> click a variable or edge; its controls appear below the
          drawing. <kbd>Delete</kbd> removes the selection, <kbd>Ctrl</kbd>+<kbd>Z</kbd> undoes.
        </li>
        <li>Drag a variable to move it; scroll to zoom; drag the background to pan.</li>
      </ol>
      <dl className="graph-legend">
        <dt>
          <svg width="40" height="10" aria-hidden="true">
            <line x1="2" y1="5" x2="32" y2="5" stroke="var(--text-muted)" strokeWidth="1.5" />
            <path d="M32 1 L39 5 L32 9 z" fill="var(--text-muted)" />
          </svg>
        </dt>
        <dd>causal edge (thick: monotone)</dd>
        <dt>
          <svg width="40" height="10" aria-hidden="true">
            <line
              x1="8"
              y1="5"
              x2="32"
              y2="5"
              stroke="var(--graph-latent)"
              strokeWidth="1.5"
              strokeDasharray="6 4"
            />
            <path d="M8 1 L1 5 L8 9 z M32 1 L39 5 L32 9 z" fill="var(--graph-latent)" />
          </svg>
        </dt>
        <dd>drawn unmeasured confounding</dd>
        <dt>
          <svg width="40" height="10" aria-hidden="true">
            <line
              x1="2"
              y1="5"
              x2="38"
              y2="5"
              stroke="var(--warning)"
              strokeWidth="1.5"
              strokeDasharray="2 5"
            />
          </svg>
        </dt>
        <dd>confounding the engine adds (allowed by the theory, not drawn)</dd>
        <dt>
          <span className="side-swatch side-swatch-left" aria-hidden="true" />
          <span className="side-swatch side-swatch-right" aria-hidden="true" />
        </dt>
        <dd>node underline: L (conditioning) or R (outcome) side</dd>
      </dl>
    </div>
  );
}

/** Menu-based alternative to dragging: pick two variables, add either kind of edge. */
function AddByName({
  doc,
  connect,
}: {
  doc: Cobound;
  connect(from: string, to: string, kind: DrawMode): void;
}) {
  const names = doc.variables.map((v) => v.name);
  const [from, setFrom] = useState(names[0] ?? '');
  const [to, setTo] = useState(names[1] ?? '');
  // Clamp stale select state during render instead of syncing it with an effect.
  const fromSel = names.includes(from) ? from : (names[0] ?? '');
  const toSel = names.includes(to) ? to : (names[1] ?? names[0] ?? '');
  const same = fromSel === toSel;
  return (
    <section className="graph-section" aria-labelledby="graph-add-by-name">
      <h3 id="graph-add-by-name">Add by name</h3>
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
          disabled={same}
          onClick={() => connect(fromSel, toSel, 'causal')}
        >
          Add causal edge {fromSel} → {toSel}
        </button>
        <button
          type="button"
          className="btn"
          data-testid="add-confounding"
          disabled={same}
          onClick={() => connect(fromSel, toSel, 'confounding')}
        >
          Add confounding {fromSel} ↔ {toSel}
        </button>
      </div>
    </section>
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
  hint,
}: {
  doc: Cobound;
  selection: Selection;
  setSelection(s: Selection): void;
  hint: ReturnType<typeof useGraphHistory.getState>;
}) {
  const names = doc.variables.map((v) => v.name);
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
      {nodeSel && (
        <div className="graph-form-row graph-selected" data-testid="node-inspector" key={nodeSel}>
          <span>
            Variable <strong>{nodeSel}</strong>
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
                hint.renameVariable(nodeSel, next);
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
              if (Number.isFinite(n)) hint.setLevels(nodeSel, n);
            }}
          >
            Set levels
          </button>
          <button
            type="button"
            className="btn btn-danger"
            data-testid="delete-variable"
            onClick={() => {
              hint.deleteVariable(nodeSel);
              setSelection({});
            }}
          >
            Delete variable
          </button>
        </div>
      )}

      {directedSel && (
        <div className="graph-form-row graph-selected" data-testid="edge-inspector">
          <span>
            Causal edge{' '}
            <strong>
              {directedSel.from} → {directedSel.to}
            </strong>
          </span>
          <button
            type="button"
            className="btn"
            data-testid="toggle-monotone"
            aria-pressed={mono.has(`${directedSel.from}->${directedSel.to}`)}
            title="Monotonicity: the effect of the cause on the effect never decreases"
            onClick={() => hint.toggleMonotone(directedSel.from, directedSel.to)}
          >
            {mono.has(`${directedSel.from}->${directedSel.to}`) ? 'Monotone: on' : 'Monotone: off'}
          </button>
          <button
            type="button"
            className="btn"
            data-testid="reverse-edge"
            onClick={() => {
              const { from, to } = directedSel;
              hint.commit((d) => {
                const removed = removeEdge(d, from, to);
                if (removed.edges.some((e) => e.from === to && e.to === from)) return removed;
                return { ...removed, edges: [...removed.edges, { from: to, to: from }] };
              });
              setSelection({ directed: { from: to, to: from } });
            }}
          >
            Reverse
          </button>
          <button
            type="button"
            className="btn btn-danger"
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
        <div className="graph-form-row graph-selected" data-testid="latent-inspector">
          <span>
            Unmeasured confounding of{' '}
            <strong>
              {'{'}
              {(latentSets[latentSel.index]?.members ?? []).join(', ')}
              {'}'}
            </strong>
          </span>
          <button
            type="button"
            className="btn btn-danger"
            data-testid="delete-latent"
            onClick={() => {
              const idx = latentSel.index;
              const set = latentSets[idx];
              if (set && set.members.length === 2) {
                hint.removeLatentArc(set.members[0] as string, set.members[1] as string);
              } else {
                hint.removeLatentSet(idx);
              }
              setSelection({});
            }}
          >
            Delete confounding
          </button>
        </div>
      )}

      {!nodeSel && !directedSel && !latentSel && (
        <p className="placeholder graph-selected-none">
          Click a variable or an edge in the drawing to rename, change levels, mark monotone or
          delete it.
        </p>
      )}
    </div>
  );
}

/** Rarely needed controls: merging confounding arcs and overriding the engine's sides. */
function AdvancedGraph({
  doc,
  sides,
  hint,
}: {
  doc: Cobound;
  sides: { left: string[]; right: string[] } | null;
  hint: ReturnType<typeof useGraphHistory.getState>;
}) {
  const names = doc.variables.map((v) => v.name);
  const latentSets = doc.latent_sets ?? [];
  const [groupA, setGroupA] = useState(0);
  const [groupB, setGroupB] = useState(1);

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

  return (
    <details className="graph-section graph-advanced" data-testid="graph-advanced">
      <summary>Advanced: merge confounding, override sides</summary>
      <div className="graph-form-row">
        <span title="Several arcs that share one hidden cause become one latent set">
          Merge confounding arcs:
        </span>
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
            <span key={n} className="side-pair">
              {n}:{' '}
              <button
                type="button"
                className="btn btn-small"
                data-testid={`side-${n}-left`}
                aria-pressed={side === 'left'}
                aria-label={`Put ${n} on the left (conditioning) side`}
                onClick={() => moveTo(n, 'left')}
              >
                L
              </button>
              <button
                type="button"
                className="btn btn-small"
                data-testid={`side-${n}-right`}
                aria-pressed={side === 'right'}
                aria-label={`Put ${n} on the right (outcome) side`}
                onClick={() => moveTo(n, 'right')}
              >
                R
              </button>
            </span>
          );
        })}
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
    </details>
  );
}
