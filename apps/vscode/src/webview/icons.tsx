/**
 * The design's icons, with the exact paths and stroke widths from design-system.html's VS Code screen
 * (24×24 viewBox, stroke-based, `currentColor` unless a token is passed).
 */
import type { ReactElement } from "react";

interface IconSpec {
  readonly paths: readonly string[];
  readonly strokeWidth: number;
  /** Extra shapes drawn as `<circle>`s (cx, cy, r). */
  readonly circles?: readonly (readonly [number, number, number])[];
}

const SPECS = {
  archive: { paths: ["M3 5h18v4H3Z", "M5 9v10h14V9", "M10 13h4"], strokeWidth: 1.7 },
  terminal: { paths: ["M4 6l5 6-5 6", "M12 18h8"], strokeWidth: 1.8 },
  reveal: {
    paths: ["M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v2", "M3 7v11a2 2 0 0 0 2 2h7", "M21 21l-1.8-1.8"],
    circles: [[17, 17, 3]],
    strokeWidth: 1.7,
  },
  log: {
    paths: ["M5 5a2 2 0 0 1 2-2h12v16H7a2 2 0 0 0-2 2Z", "M5 19V5", "M9 8h6", "M9 12h6"],
    strokeWidth: 1.7,
  },
  tree: { paths: ["M3 4h7v5H3Z", "M14 15h7v5h-7Z", "M6.5 9v8.5H14"], strokeWidth: 1.7 },
  tag: { paths: ["M3 12V4h8l10 10-8 8Z"], circles: [[7.5, 7.5, 1.5]], strokeWidth: 1.7 },
  commitNode: { paths: ["M3 12h5.5", "M15.5 12H21"], circles: [[12, 12, 3.5]], strokeWidth: 1.8 },

  folder: {
    paths: [
      "M3 6.5A2.5 2.5 0 0 1 5.5 4h4L12 6.5h6A2.5 2.5 0 0 1 20.5 9v8A2.5 2.5 0 0 1 18 19.5H5.5A2.5 2.5 0 0 1 3 17Z",
    ],
    strokeWidth: 1.7,
  },
  chevronDown: { paths: ["M6 9l6 6 6-6"], strokeWidth: 2 },
  chevronRight: { paths: ["M9 6l6 6-6 6"], strokeWidth: 2 },
  branch: {
    paths: ["M6 8v8M6 10c0 4 4 4 10 2"],
    circles: [
      [6, 6, 2],
      [6, 18, 2],
      [18, 9, 2],
    ],
    strokeWidth: 1.8,
  },
  funnel: { paths: ["M4 5h16l-6 8v5l-4 2v-7Z"], strokeWidth: 1.7 },
  download: { paths: ["M12 4v13M7 12l5 5 5-5"], strokeWidth: 1.9 },
  upload: { paths: ["M12 20V7M7 12l5-5 5 5"], strokeWidth: 1.9 },
  check: { paths: ["M20 6 9 17l-5-5"], strokeWidth: 2 },
  checkBold: { paths: ["M20 6 9 17l-5-5"], strokeWidth: 3 },
  refresh: { paths: ["M20 11A8 8 0 1 0 18.3 16", "M20 5v6h-6"], strokeWidth: 1.7 },
  close: { paths: ["M18 6 6 18M6 6l12 12"], strokeWidth: 2 },
  file: {
    paths: ["M13 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8Z", "M13 3v5h5"],
    strokeWidth: 1.7,
  },
  list: { paths: ["M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"], strokeWidth: 1.8 },
  headArrow: { paths: ["M12 4v16M6 10l6-6 6 6"], strokeWidth: 2.2 },
  search: { paths: ["m21 21-4.3-4.3"], circles: [[11, 11, 7]], strokeWidth: 2 },
  plus: { paths: ["M12 5v14M5 12h14"], strokeWidth: 1.9 },
  alert: {
    paths: [
      "M12 9v4M12 17h.01",
      "M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0Z",
    ],
    strokeWidth: 1.8,
  },
  settings: {
    paths: [
      "M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-1.8-.3 1.6 1.6 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.6 1.6 0 0 0-1-1.5 1.6 1.6 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.6 1.6 0 0 0 .3-1.8 1.6 1.6 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.6 1.6 0 0 0 1.5-1 1.6 1.6 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.6 1.6 0 0 0 1.8.3H9a1.6 1.6 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.6 1.6 0 0 0 1 1.5 1.6 1.6 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0-.3 1.8V9a1.6 1.6 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.6 1.6 0 0 0-1.5 1Z",
    ],
    circles: [[12, 12, 3]],
    strokeWidth: 1.7,
  },
} as const satisfies Record<string, IconSpec>;

export type IconName = keyof typeof SPECS;

export interface IconProps {
  readonly name: IconName;
  /** Pixel size (the design uses 10–16 depending on the control). */
  readonly size: number;
  /** A CSS color or token (`var(--label-3)`); defaults to the surrounding text color. */
  readonly color?: string;
  /** Overrides the design's stroke width for this glyph. */
  readonly strokeWidth?: number;
}

function circlesOf(spec: IconSpec): readonly (readonly [number, number, number])[] {
  return spec.circles ?? [];
}

function renderCircle(circle: readonly [number, number, number]): ReactElement {
  return <circle key={`${circle[0]}-${circle[1]}`} cx={circle[0]} cy={circle[1]} r={circle[2]} />;
}

function renderPath(d: string): ReactElement {
  return <path key={d} d={d} />;
}

export function Icon(props: IconProps): ReactElement {
  const spec: IconSpec = SPECS[props.name];
  const style = { width: `${props.size}px`, height: `${props.size}px`, flex: "none" };
  const stroke = props.color ?? "currentColor";
  const strokeWidth = props.strokeWidth ?? spec.strokeWidth;
  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke={stroke}
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      style={style}
      aria-hidden="true"
    >
      {circlesOf(spec).map(renderCircle)}
      {spec.paths.map(renderPath)}
    </svg>
  );
}
