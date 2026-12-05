import { Handle, Position, type NodeProps } from '@xyflow/react';

/**
 * Variable and latent nodes. Causal edges run left to right (handles `in`/`out`); latent
 * confounding arcs attach to the top handles (`top`/`top-in`) so they never overlap the causal
 * edge between the same two variables.
 */
function Handles() {
  return (
    <>
      <Handle id="in" type="target" position={Position.Left} isConnectable={false} />
      <Handle id="out" type="source" position={Position.Right} isConnectable={false} />
      <Handle id="top" type="source" position={Position.Top} isConnectable={false} />
      <Handle id="top-in" type="target" position={Position.Top} isConnectable={false} />
      <Handle id="bottom" type="source" position={Position.Bottom} isConnectable={false} />
    </>
  );
}

export function VariableNode({ data }: NodeProps) {
  return (
    <div className="graph-node graph-node-variable">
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
