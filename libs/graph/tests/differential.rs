// Integration-test file: failing loudly is the intended behaviour, so the product-code lints against
// unwrap/expect/panic are relaxed here only.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Differential test (P2-01): `fixtures/graph/cases.json` holds what the REAL `$SRC` graph code produced for 70 seeded
//! random histories (merges, octopus merges, roots, parents beyond the page, priority line, HEAD, uncommitted gap, both
//! `maxLanesPerRow` values, and growing prefixes through the incremental layout and decorations). The Rust port must
//! produce the same JSON, byte for byte once serialised.

use gx_git_model::RefKind;
use gx_graph::{
    compute_graph_highlight, compute_graph_spans, compute_relatives, layout_revision_graph, GraphCommit,
    GraphLayoutOptions, GraphRow, GraphRowHighlight, GraphRowSpans, GraphSpan, GraphSpanGap, GraphSpanKind,
    GraphSpanLayout, GraphSpanOptions, IncrementalGraphDecorations, IncrementalGraphLayout,
    DEFAULT_GRAPH_COLOR_COUNT,
};
use serde_json::{json, Value};
use std::sync::Arc;

fn row_json(row: &GraphRow) -> Value {
    json!({
        "objectId": row.object_id, "lane": row.lane, "parentLanes": row.parent_lanes, "laneCount": row.lane_count,
        "isBranchTip": row.is_branch_tip, "passThroughLanes": row.pass_through_lanes, "nodeColor": row.node_color,
        "parentColors": row.parent_colors, "passThroughColors": row.pass_through_colors,
        "joinLanes": row.join_lanes, "joinColors": row.join_colors,
    })
}

fn span_json(span: &GraphSpan) -> Value {
    json!({
        "kind": match span.kind { GraphSpanKind::Edge => "edge", GraphSpanKind::Join => "join" },
        "fromRow": span.from_row, "fromLane": span.from_lane, "toRow": span.to_row, "toLane": span.to_lane,
        "fromY": span.from_y, "toY": span.to_y, "color": span.color, "index": span.index,
    })
}

fn row_spans_json(entry: &GraphRowSpans) -> Value {
    json!({
        "spans": entry.spans.iter().map(|s| span_json(s)).collect::<Vec<_>>(),
        "heldEdges": entry.held_edges, "heldArrivals": entry.held_arrivals, "heldJoins": entry.held_joins,
        "hiddenLanes": entry.hidden_lanes, "topCutLanes": entry.top_cut_lanes, "bottomCutLanes": entry.bottom_cut_lanes,
    })
}

fn spans_json(layout: &GraphSpanLayout) -> Value {
    json!({ "rows": layout.rows.iter().map(row_spans_json).collect::<Vec<_>>(), "gap": row_spans_json(&layout.gap) })
}

fn highlight_json(h: &GraphRowHighlight) -> Value {
    json!({
        "isRelative": h.is_relative, "incomingRelative": h.incoming_relative,
        "passThroughRelative": h.pass_through_relative, "joinRelative": h.join_relative,
    })
}

fn commits_of(case: &Value) -> Vec<GraphCommit> {
    case["commits"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| GraphCommit {
            object_id: c["objectId"].as_str().unwrap().to_string(),
            parent_ids: c["parentIds"]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| p.as_str().unwrap().to_string())
                .collect(),
            refs: c["refs"]
                .as_array()
                .unwrap()
                .iter()
                .map(|r| {
                    let kind = match r["kind"].as_str().unwrap() {
                        "head" => RefKind::Head,
                        "remote" => RefKind::Remote,
                        "tag" => RefKind::Tag,
                        _ => RefKind::Other,
                    };
                    (kind, r["name"].as_str().unwrap().to_string())
                })
                .collect(),
        })
        .collect()
}

fn gap_of(case: &Value) -> Option<GraphSpanGap> {
    let g = &case["gap"];
    (!g.is_null()).then(|| GraphSpanGap {
        before_row: g["beforeRow"].as_u64().unwrap() as usize,
        rows: g["rows"].as_u64().unwrap() as usize,
        lane: g["lane"].as_u64().unwrap() as usize,
    })
}

fn load() -> Vec<Value> {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/graph/cases.json"
    ))
    .unwrap();
    serde_json::from_str::<Vec<Value>>(&text).unwrap()
}

fn rows_json(rows: &[Arc<GraphRow>]) -> Value {
    Value::Array(rows.iter().map(|r| row_json(r)).collect())
}

#[test]
fn graph_differential_full_layout_spans_relatives_and_highlight_equal_src() {
    let cases = load();
    assert_eq!(cases.len(), 70);
    for case in &cases {
        let seed = &case["seed"];
        let commits = commits_of(case);
        let priority_id = case["priorityId"].as_str().map(str::to_string);
        let options = GraphLayoutOptions { priority_id };
        // 1. The lane layout.
        let rows = layout_revision_graph(&commits, DEFAULT_GRAPH_COLOR_COUNT, &options);
        assert_eq!(rows_json(&rows), case["rows"], "layout of seed {seed}");
        // 2. The spans (gap and lanes-per-row as exported).
        let spans = compute_graph_spans(
            &rows,
            &GraphSpanOptions {
                max_lanes_per_row: case["maxLanesPerRow"].as_u64().unwrap() as usize,
                gap: gap_of(case),
            },
        );
        assert_eq!(spans_json(&spans), case["spans"], "spans of seed {seed}");
        // 3. Relatives and the highlight.
        let relatives = compute_relatives(&commits, case["headId"].as_str());
        let mut sorted: Vec<&String> = relatives.iter().flatten().collect();
        sorted.sort();
        let expected: Vec<&str> = case["relatives"]
            .as_array()
            .map(|a| a.iter().map(|v| v.as_str().unwrap()).collect())
            .unwrap_or_default();
        assert_eq!(
            sorted.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
            expected,
            "relatives of seed {seed}"
        );
        assert_eq!(
            relatives.is_some(),
            !case["relatives"].is_null(),
            "relatives presence of seed {seed}"
        );
        let highlight = compute_graph_highlight(&commits, &rows, relatives.as_ref(), Some(&spans));
        assert_eq!(
            Value::Array(highlight.iter().map(highlight_json).collect()),
            case["highlight"],
            "highlight of seed {seed}"
        );
    }
}

// The same cases for `grow` and `update_with` (RES-L1), which read a commit when they need it instead of a copy of all of them.
#[test]
fn graph_differential_growing_equals_src_and_asks_for_new_rows_only() {
    for case in &load() {
        let seed = &case["seed"];
        let commits = commits_of(case);
        let options = GraphLayoutOptions {
            priority_id: case["priorityId"].as_str().map(str::to_string),
        };
        let head = case["headId"].as_str();
        let mut layout = IncrementalGraphLayout::new(DEFAULT_GRAPH_COLOR_COUNT);
        let mut decorations =
            IncrementalGraphDecorations::new(case["maxLanesPerRow"].as_u64().unwrap() as usize);
        let mut known = 0;
        for step in case["steps"].as_array().unwrap() {
            let cut = step["cut"].as_u64().unwrap() as usize;
            let asked = std::cell::Cell::new(0);
            let rows = layout.grow(
                cut,
                |index| {
                    asked.set(asked.get() + 1);
                    commits[index].clone()
                },
                &options,
            );
            assert_eq!(rows_json(&rows), step["rows"], "rows of seed {seed} cut {cut}");
            assert_eq!(asked.get(), cut.saturating_sub(known), "seed {seed} cut {cut}");
            known = cut;
            let input = gx_graph::GraphDecorationsInput {
                commits: &[],
                layout: &rows,
                head_id: head,
                highlight: head.is_some(),
                gap: gap_of(case),
            };
            decorations.update_with(&input, |index| commits.get(index).cloned());
            assert_eq!(
                spans_json(decorations.spans()),
                step["spans"],
                "seed {seed} cut {cut}"
            );
            let highlights: Vec<Value> = decorations.highlights().iter().map(highlight_json).collect();
            let expected = step["highlights"].as_array().cloned().unwrap_or_default();
            assert_eq!(highlights, expected, "highlights of seed {seed} cut {cut}");
            assert_eq!(
                decorations.lane_count(),
                step["laneCount"].as_u64().unwrap() as usize
            );
        }
    }
}

#[test]
fn graph_differential_incremental_layout_and_decorations_equal_src_at_every_step() {
    for case in &load() {
        let seed = &case["seed"];
        let commits = commits_of(case);
        let options = GraphLayoutOptions {
            priority_id: case["priorityId"].as_str().map(str::to_string),
        };
        let head = case["headId"].as_str();
        let mut layout = IncrementalGraphLayout::new(DEFAULT_GRAPH_COLOR_COUNT);
        let mut decorations =
            IncrementalGraphDecorations::new(case["maxLanesPerRow"].as_u64().unwrap() as usize);
        for step in case["steps"].as_array().unwrap() {
            let cut = step["cut"].as_u64().unwrap() as usize;
            let prefix = &commits[..cut];
            let rows = layout.layout(prefix, &options);
            // The incremental layout equals the full layout of the same prefix (the `$SRC` contract) ...
            assert_eq!(
                rows_json(&rows),
                step["rows"],
                "incremental rows of seed {seed} cut {cut}"
            );
            assert_eq!(
                rows_json(&rows),
                rows_json(&layout_revision_graph(
                    prefix,
                    DEFAULT_GRAPH_COLOR_COUNT,
                    &options
                ))
            );
            // ... and the decorations equal `$SRC`'s.
            let result = decorations.update(&gx_graph::GraphDecorationsInput {
                commits: prefix,
                layout: &rows,
                head_id: head,
                highlight: head.is_some(),
                gap: gap_of(case),
            });
            assert_eq!(
                spans_json(result.spans),
                step["spans"],
                "decoration spans of seed {seed} cut {cut}"
            );
            let highlights = result.highlights.map_or(Value::Null, |h| {
                Value::Array(h.iter().map(highlight_json).collect())
            });
            assert_eq!(
                highlights, step["highlights"],
                "decoration highlights of seed {seed} cut {cut}"
            );
            assert_eq!(
                result.lane_count,
                step["laneCount"].as_u64().unwrap() as usize,
                "lane count of seed {seed} cut {cut}"
            );
            let index_of: Vec<Value> = prefix
                .iter()
                .map(|c| result.index_of(&c.object_id).map_or(Value::Null, |i| json!(i)))
                .collect();
            assert_eq!(
                Value::Array(index_of),
                step["indexOf"],
                "indexOf of seed {seed} cut {cut}"
            );
        }
    }
}

// The fixture must exercise the hard parts, otherwise equality proves little.
#[test]
fn graph_differential_fixture_covers_spans_joins_gaps_priority_and_highlight() {
    let cases = load();
    let any = |f: &dyn Fn(&Value) -> bool| cases.iter().filter(|c| f(c)).count();
    assert!(
        any(&|c| c["spans"]["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| !r["spans"].as_array().unwrap().is_empty()))
            >= 30
    );
    assert!(
        any(&|c| c["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|r| !r["joinLanes"].as_array().unwrap().is_empty()))
            >= 25
    );
    assert!(
        any(&|c| !c["gap"].is_null()
            && c["spans"]["rows"]
                .as_array()
                .unwrap()
                .iter()
                .any(|r| !r["spans"].as_array().unwrap().is_empty()))
            >= 5
    );
    assert!(any(&|c| !c["priorityId"].is_null()) >= 30);
    assert!(any(&|c| !c["relatives"].is_null()) >= 30);
    assert!(
        any(&|c| c["commits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["parentIds"].as_array().unwrap().len() >= 3))
            >= 5
    );
}
