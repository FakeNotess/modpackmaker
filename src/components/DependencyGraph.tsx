import { useMemo } from "react";
import {
  Background,
  Controls,
  Edge,
  MarkerType,
  Node,
  ReactFlow,
} from "@xyflow/react";
import "@xyflow/react/dist/style.css";

export interface GraphMod {
  name: string;
  slug: string;
  project_id: string;
  version_number: string;
  side: string;
  enabled: boolean;
  required_by: string[];
}

interface DependencyGraphProps {
  mods: GraphMod[];
  onClose: () => void;
}

export function DependencyGraph({ mods, onClose }: DependencyGraphProps) {
  const { nodes, edges } = useMemo(() => {
    const roots = mods.filter((m) => m.required_by.length === 0);
    const deps = mods.filter((m) => m.required_by.length > 0);
    const slugToId = new Map<string, string>();
    for (const m of mods) {
      slugToId.set(m.slug, m.project_id);
    }

    const builtNodes: Node[] = [];
    roots.forEach((m, i) => {
      builtNodes.push({
        id: m.project_id,
        position: { x: 40 + (i % 3) * 260, y: 40 + Math.floor(i / 3) * 110 },
        data: {
          label: (
            <div className="text-left">
              <div className="font-semibold text-xs text-[var(--ink)] truncate">
                {m.name}
              </div>
              <div className="text-[10px] text-[var(--accent)] font-mono">
                {m.version_number} • {m.side}
              </div>
            </div>
          ),
        },
        style: {
          background: m.enabled ? "var(--surface)" : "var(--bg-well)",
          border: m.enabled ? "1px solid var(--accent)" : "1px solid var(--border-strong)",
          borderRadius: 4,
          padding: "8px 12px",
          width: 220,
        },
      });
    });

    const depStartY = 40 + Math.max(1, Math.ceil(roots.length / 3)) * 120 + 60;
    deps.forEach((m, i) => {
      builtNodes.push({
        id: m.project_id,
        position: {
          x: 40 + (i % 3) * 260,
          y: depStartY + Math.floor(i / 3) * 110,
        },
        data: {
          label: (
            <div className="text-left">
              <div className="font-semibold text-xs text-[var(--ink)] truncate">
                {m.name}
              </div>
              <div className="text-[10px] text-[var(--danger)] font-mono">
                library • {m.version_number}
              </div>
            </div>
          ),
        },
        style: {
          background: "var(--surface-2)",
          border: "1px solid var(--danger)",
          borderRadius: 4,
          padding: "8px 12px",
          width: 220,
        },
      });
    });

    const builtEdges: Edge[] = [];
    for (const m of deps) {
      for (const parentSlug of m.required_by) {
        const sourceId = slugToId.get(parentSlug);
        if (sourceId) {
          builtEdges.push({
            id: `${sourceId}->${m.project_id}`,
            source: sourceId,
            target: m.project_id,
            animated: true,
            style: { stroke: "var(--accent)" },
            markerEnd: { type: MarkerType.ArrowClosed, color: "var(--accent)" },
          });
        }
      }
    }

    return { nodes: builtNodes, edges: builtEdges };
  }, [mods]);

  return (
    <div className="flex-1 flex flex-col min-h-0 bg-[var(--bg-well)]">
      <div className="h-10 px-4 border-b border-[var(--border)] bg-[var(--surface)] flex items-center justify-between text-xs">
        <div className="flex items-center gap-3">
          <span className="font-semibold text-[var(--ink)]">
            Interactive Dependency Graph ({mods.length} mods)
          </span>
          <span className="text-[11px] text-[var(--accent)]">■ Root Mod</span>
          <span className="text-[11px] text-[var(--danger)]">■ Library Dependency</span>
        </div>
        <button
          type="button"
          onClick={onClose}
          className="text-[var(--muted)] hover:text-[var(--ink)]"
        >
          Close Graph
        </button>
      </div>
      <div className="flex-1 min-h-0">
        {mods.length === 0 ? (
          <div className="h-full flex items-center justify-center text-xs text-[var(--faint)]">
            No locked mods to visualize yet.
          </div>
        ) : (
          <ReactFlow
            nodes={nodes}
            edges={edges}
            fitView
            proOptions={{ hideAttribution: true }}
          >
            <Background color="var(--grid-dot)" gap={20} />
            <Controls />
          </ReactFlow>
        )}
      </div>
    </div>
  );
}
