import { Handle, Position, type NodeProps } from '@xyflow/react';

/**
 * Variable and latent nodes. Causal edges run left to right (`in`/`out`); latent
 * confounding arcs attach to the top handles (`top`/`top-in`) so they never overlap
 * the causal edge between the same two variables. Handles stay connectable: dragging
 * between two variable nodes adds an edge (card A2).
 */
function Handles() {
  return (
    <>
      <Handle id="in" type="target" position={Position.Left} isConnectable />
      <Handle id="out" type="source" position={Position.Right} isConnectable />
      <Handle id="top" type="source" position={Position.Top} isConnectable />
      <Handle id="top-in" type="target" position={Position.Top} isConnectable />
      <Handle id="bottom" type="source" position={Position.Bottom} isConnectable />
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
    <div className={classFor(data)}>
      <Handles />
      {String(data.label)}
    </div>
  );
}

export function LatentNode({ data }: NodeProps) {
  return (
    <div className="graph-node graph-node-latent" title="unmeasured common cause">
      <Handles />
      {String(data.label)}
    </div>
  );
}

export const nodeTypes = { variable: VariableNode, latent: LatentNode };
