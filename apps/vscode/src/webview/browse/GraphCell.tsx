/**
 * The graph column of one row: the design's SVG cell (40×30 viewBox stretched to the 32px row), drawn from
 * the lane layout core computed. Geometry is in `shared/graph-geometry.ts` so it is unit tested.
 */
import type { ReactElement } from "react";
import type { GraphRowModel } from "../../shared/service-contract.js";
import {
  GRAPH_MID_Y,
  GRAPH_ROW_HEIGHT,
  graphSegments,
  laneColorVar,
  laneX,
  type GraphSegment,
} from "../../shared/graph-geometry.js";

function renderSegment(segment: GraphSegment, index: number): ReactElement {
  const stroke = laneColorVar(segment.color);
  if (segment.kind === "line") {
    return (
      <line
        key={index}
        x1={segment.x1}
        y1={segment.y1}
        x2={segment.x2}
        y2={segment.y2}
        stroke={stroke}
        strokeWidth={2}
      />
    );
  }
  return <path key={index} d={segment.d} fill="none" stroke={stroke} strokeWidth={2} />;
}

function renderNode(row: GraphRowModel, isMerge: boolean): ReactElement {
  const x = laneX(row.lane);
  const fill = laneColorVar(row.nodeColor);
  // A merge node is slightly larger with a ring in the content color, as in the design's merge row
  if (isMerge) {
    return <circle cx={x} cy={GRAPH_MID_Y} r={4.5} fill={fill} stroke="var(--content)" strokeWidth={1.6} />;
  }
  return <circle cx={x} cy={GRAPH_MID_Y} r={4} fill={fill} />;
}

export interface GraphCellProps {
  readonly row: GraphRowModel;
  readonly parentCount: number;
  readonly width: number;
}

export function GraphCell(props: GraphCellProps): ReactElement {
  return (
    <svg
      viewBox={`0 0 ${props.width} ${GRAPH_ROW_HEIGHT}`}
      width={props.width}
      height={32}
      preserveAspectRatio="none"
      style={{ display: "block" }}
      aria-hidden="true"
    >
      {graphSegments(props.row).map(renderSegment)}
      {renderNode(props.row, props.parentCount > 1)}
    </svg>
  );
}

/** The "Uncommitted changes" node: dashed ring on the first lane with a line down to the history (design row 1). */
export function UncommittedGraphCell(props: { readonly width: number }): ReactElement {
  const x = laneX(0);
  return (
    <svg
      viewBox={`0 0 ${props.width} ${GRAPH_ROW_HEIGHT}`}
      width={props.width}
      height={32}
      preserveAspectRatio="none"
      style={{ display: "block" }}
      aria-hidden="true"
    >
      <line x1={x} y1={GRAPH_MID_Y} x2={x} y2={GRAPH_ROW_HEIGHT} stroke="var(--lane-1)" strokeWidth={2} />
      <circle
        cx={x}
        cy={GRAPH_MID_Y}
        r={4}
        fill="var(--window)"
        stroke="var(--lane-1)"
        strokeWidth={2}
        strokeDasharray="1.6,2"
      />
    </svg>
  );
}
