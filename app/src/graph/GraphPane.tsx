import { useMemo, useRef } from 'react';
import { Background, Controls, MarkerType, ReactFlow, type Edge, type Node } from '@xyflow/react';
import { AutoFit } from './AutoFit';
import { nodeTypes } from './nodes';
import '@xyflow/react/dist/style.css';
import { Pane } from '../layout/Pane';
import { useProject } from '../project/store';
import { graphOf } from './layout';

/** Read-only drawing of the model. Editing (nodes, edges, latent sets) arrives with card A2. */
export function GraphPane() {
  const doc = useProject((s) => s.doc);
  const canvas = useRef<HTMLDivElement>(null);

  const { nodes, edges, summary } = useMemo(() => {
    if (!doc) return { nodes: [] as Node[], edges: [] as Edge[], summary: [] as string[] };
    const g = graphOf(doc);
    const nodes: Node[] = g.nodes.map((n) => ({
      id: n.id,
      position: { x: n.x, y: n.y },
      data: { label: n.label },
      draggable: false,
      connectable: false,
      type: n.kind,
    }));
    const edges: Edge[] = g.edges.map((e) => ({
      id: e.id,
      source: e.source,
      target: e.target,
      sourceHandle: e.kind === 'directed' ? 'out' : e.bidirected ? 'top' : 'bottom',
      targetHandle: e.kind === 'directed' ? 'in' : 'top-in',
      animated: false,
      style:
        e.kind === 'latent'
          ? { stroke: 'var(--graph-latent)', strokeDasharray: '6 4' }
          : { stroke: 'var(--text-muted)', strokeWidth: e.monotone ? 3 : 1.5 },
      markerEnd:
        e.kind === 'latent' && !e.bidirected ? undefined : { type: MarkerType.ArrowClosed },
      markerStart: e.bidirected ? { type: MarkerType.ArrowClosed } : undefined,
    }));
    const summary = [
      ...doc.edges.map((e) => `${e.from} causes ${e.to}`),
      ...(doc.latent_sets ?? []).map((l) => `unmeasured common cause of ${l.members.join(', ')}`),
    ];
    return { nodes, edges, summary };
  }, [doc]);

  return (
    <Pane area="graph" title="Graph" shortcut="Alt+1" bodyClassName="graph-pane-body">
      {doc ? (
        <>
          {/* Text alternative of the drawing for assistive technology. */}
          <ul className="visually-hidden" aria-label="Graph structure">
            {doc.variables.map((v) => (
              <li key={v.name}>
                Variable {v.name}, {v.levels} levels
              </li>
            ))}
            {summary.map((s) => (
              <li key={s}>{s}</li>
            ))}
          </ul>
          <div
            className="graph-canvas"
            data-testid="graph-canvas"
            ref={canvas}
            role="group"
            aria-label="Graph drawing"
          >
            <ReactFlow
              nodes={nodes}
              nodeTypes={nodeTypes}
              edges={edges}
              fitView
              fitViewOptions={{ padding: 0.3 }}
              nodesDraggable={false}
              nodesConnectable={false}
              elementsSelectable={false}
              proOptions={{ hideAttribution: true }}
            >
              <Background />
              <Controls showInteractive={false} />
              <AutoFit target={canvas} />
            </ReactFlow>
          </div>
        </>
      ) : (
        <p className="placeholder" style={{ padding: 10 }}>
          The causal graph appears here once a project is open. Graph editing arrives with card A2.
        </p>
      )}
    </Pane>
  );
}
