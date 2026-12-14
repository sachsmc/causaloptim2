import { Handle, Position, type NodeProps } from '@xyflow/react';

/**
 * Variable and latent nodes. Causal edges are drawn left to right (`out` → `in`);
 * latent confounding arcs attach to the `top` handles so they never overlap the
 * causal edge between the same two variables.
 *
 * Every handle is a *source* and the canvas runs in loose connection mode, so a
 * drag always starts at the variable it leaves: dragging from any dot on X and
 * dropping anywhere on Y gives X → Y (or X ↔ Y in confounding mode). Which dot is
 * used does not matter; the graph pane's drawing mode decides the edge kind.
 */
function Handles({ connectable }: { connectable: boolean }) {
  return (
    <>
      <Handle id="in" type="source" position={Position.Left} isConnectable={connectable} />
      <Handle id="out" type="source" position={Position.Right} isConnectable={connectable} />
      <Handle id="top" type="source" position={Position.Top} isConnectable={connectable} />
      <Handle id="bottom" type="source" position={Position.Bottom} isConnectable={connectable} />
    </>
  );
}

function classFor(data: Record<string, unknown>): string {
  const side = data.side === 'left' ? 'side-left' : data.side === 'right' ? 'side-right' : '';
  const diag = data.diag ? 'graph-node-diag' : '';
  return `graph-node graph-node-variable ${side} ${diag}`.trim();
}

export function VariableNode({ data }: NodeProps) {
  return (
    <div
      className={classFor(data)}
      title={`${String(data.label)}: drag a dot onto another variable to connect; click to edit`}
    >
      <Handles connectable />
      {String(data.label)}
    </div>
  );
}

export function LatentNode({ data }: NodeProps) {
  return (
    <div className="graph-node graph-node-latent" title="unmeasured common cause">
      <Handles connectable={false} />
      {String(data.label)}
    </div>
  );
}

export const nodeTypes = { variable: VariableNode, latent: LatentNode };
