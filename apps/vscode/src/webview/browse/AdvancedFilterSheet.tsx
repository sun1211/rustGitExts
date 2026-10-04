/**
 * The advanced filter (desktop `RevisionFilterDialog`): since/until, author, committer, message, diff contains,
 * limit, path, branches, and the reflog / current-branch / first-parent / hide-merges switches. Applying it
 * clears the toolbar text, as the desktop does, so the two never contradict each other. A sheet inside the
 * webview: it edits view state only, nothing runs until the grid asks the host for the filtered history.
 */
import { useState, type FormEvent, type ReactElement } from "react";
import type { AdvancedFilterModel, BranchScope, RevisionFilterModel } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";

export interface AdvancedFilterSheetProps {
  readonly filter: RevisionFilterModel;
  onApply(filter: RevisionFilterModel): void;
  onClose(): void;
}

const DAY_PATTERN = /^\d{4}-\d{2}-\d{2}$/;

/** A date field's error: empty is fine, anything else must be `YYYY-MM-DD` (what the host accepts). */
export function dateError(text: string): string | undefined {
  if (text.trim().length === 0 || DAY_PATTERN.test(text.trim())) {
    return undefined;
  }
  return "Use a date like 2026-01-31.";
}

function trimmed(text: string): string | undefined {
  const value = text.trim();
  return value.length > 0 ? value : undefined;
}

/** The scope the switches imply (desktop `apply`): current-only wins, then a branch list, else every branch. */
export function scopeFor(currentOnly: boolean, branches: string, previous: BranchScope): BranchScope {
  if (currentOnly) {
    return "current";
  }
  if (branches.trim().length > 0) {
    return "filtered";
  }
  return previous === "current" || previous === "filtered" ? "all" : previous;
}

interface FieldProps {
  readonly label: string;
  readonly value: string;
  readonly placeholder?: string;
  readonly error?: string | undefined;
  readonly testId: string;
  onChange(value: string): void;
}

function renderError(error: string | undefined): ReactElement | undefined {
  if (error === undefined) {
    return undefined;
  }
  return <div className="field-caption field-caption-error">{error}</div>;
}

function fieldClass(error: string | undefined): string {
  return error === undefined ? "field vsc-sheet-input" : "field field-error vsc-sheet-input";
}

function Field(props: FieldProps): ReactElement {
  return (
    <label className="vsc-form-row">
      <span className="text-cap vsc-form-label">{props.label}</span>
      <span className="vsc-form-value">
        <input
          className={fieldClass(props.error)}
          value={props.value}
          placeholder={props.placeholder}
          aria-label={props.label}
          data-testid={props.testId}
          onChange={(event) => props.onChange(event.target.value)}
        />
        {renderError(props.error)}
      </span>
    </label>
  );
}

function checkboxClass(checked: boolean): string {
  return checked ? "checkbox checkbox-on" : "checkbox";
}

function renderTick(checked: boolean): ReactElement | undefined {
  if (!checked) {
    return undefined;
  }
  return <Icon name="checkBold" size={10} />;
}

function CheckRow(props: {
  readonly label: string;
  readonly checked: boolean;
  readonly testId: string;
  onToggle(): void;
}): ReactElement {
  return (
    <div
      className="vsc-check-row"
      role="checkbox"
      aria-checked={props.checked}
      data-testid={props.testId}
      onClick={props.onToggle}
      tabIndex={0}
    >
      <span className={checkboxClass(props.checked)}>{renderTick(props.checked)}</span>
      <span className="text-body">{props.label}</span>
    </div>
  );
}

export function AdvancedFilterSheet(props: AdvancedFilterSheetProps): ReactElement {
  const initial = props.filter.advanced;
  const [since, setSince] = useState(initial.since ?? "");
  const [until, setUntil] = useState(initial.until ?? "");
  const [author, setAuthor] = useState(initial.author ?? "");
  const [committer, setCommitter] = useState(initial.committer ?? "");
  const [message, setMessage] = useState(initial.message ?? "");
  const [diff, setDiff] = useState(initial.diff ?? "");
  const [limit, setLimit] = useState(initial.limit === undefined ? "" : String(initial.limit));
  const [path, setPath] = useState(props.filter.pathFilter);
  const [branches, setBranches] = useState(props.filter.branchFilter);
  const [reflog, setReflog] = useState(props.filter.reflog);
  const [currentOnly, setCurrentOnly] = useState(props.filter.scope === "current");
  const [firstParent, setFirstParent] = useState(props.filter.firstParentOnly);
  const [hideMerges, setHideMerges] = useState(initial.hideMerges === true);

  const limitValue = Number.parseInt(limit, 10);
  const limitError =
    limit.trim().length > 0 && (Number.isNaN(limitValue) || limitValue < 0) ? "A whole number." : undefined;
  const sinceError = dateError(since);
  const untilError = dateError(until);
  const hasErrors = sinceError !== undefined || untilError !== undefined || limitError !== undefined;

  function apply(event: FormEvent): void {
    event.preventDefault();
    if (hasErrors) {
      return;
    }
    const advanced: AdvancedFilterModel = {
      ...(trimmed(since) === undefined ? {} : { since: since.trim() }),
      ...(trimmed(until) === undefined ? {} : { until: until.trim() }),
      ...(trimmed(author) === undefined ? {} : { author: author.trim() }),
      ...(trimmed(committer) === undefined ? {} : { committer: committer.trim() }),
      ...(trimmed(message) === undefined ? {} : { message: message.trim() }),
      ...(trimmed(diff) === undefined ? {} : { diff: diff.trim() }),
      ...(limitValue > 0 ? { limit: limitValue } : {}),
      ...(hideMerges ? { hideMerges: true } : {}),
    };
    props.onApply({
      ...props.filter,
      advanced,
      pathFilter: path.trim(),
      branchFilter: branches.trim(),
      reflog,
      scope: scopeFor(currentOnly, branches, props.filter.scope),
      firstParentOnly: firstParent,
      // The toolbar text would be applied on top of these fields: cleared, as the desktop does
      text: "",
    });
    props.onClose();
  }

  return (
    <>
      <div className="sheet-scrim" onClick={props.onClose} />
      <form
        className="sheet vsc-sheet"
        role="dialog"
        aria-label="Advanced filter"
        data-testid="advanced-filter-sheet"
        onSubmit={apply}
      >
        <div className="sheet-header">
          <Icon name="funnel" size={18} />
          <span className="text-title">Advanced filter</span>
        </div>
        <div className="sheet-body vsc-form">
          <Field
            label="Since"
            value={since}
            placeholder="YYYY-MM-DD"
            error={sinceError}
            testId="filter-since"
            onChange={setSince}
          />
          <Field
            label="Until"
            value={until}
            placeholder="YYYY-MM-DD"
            error={untilError}
            testId="filter-until"
            onChange={setUntil}
          />
          <Field label="Author" value={author} testId="filter-author" onChange={setAuthor} />
          <Field label="Committer" value={committer} testId="filter-committer" onChange={setCommitter} />
          <Field label="Message" value={message} testId="filter-message" onChange={setMessage} />
          <Field label="Diff contains" value={diff} testId="filter-diff" onChange={setDiff} />
          <Field
            label="Limit"
            value={limit}
            placeholder="No limit"
            error={limitError}
            testId="filter-limit"
            onChange={setLimit}
          />
          <Field
            label="Path filter"
            value={path}
            placeholder="src/app.ts"
            testId="filter-path"
            onChange={setPath}
          />
          <Field
            label="Branches"
            value={branches}
            placeholder="main feature/x"
            testId="filter-branches"
            onChange={setBranches}
          />
          <div className="vsc-check-list">
            <CheckRow
              label="Show reflog"
              checked={reflog}
              testId="filter-reflog"
              onToggle={() => setReflog(!reflog)}
            />
            <CheckRow
              label="Show current branch only"
              checked={currentOnly}
              testId="filter-current-only"
              onToggle={() => setCurrentOnly(!currentOnly)}
            />
            <CheckRow
              label="Show only first parent"
              checked={firstParent}
              testId="filter-first-parent"
              onToggle={() => setFirstParent(!firstParent)}
            />
            <CheckRow
              label="Hide merge commits"
              checked={hideMerges}
              testId="filter-hide-merges"
              onToggle={() => setHideMerges(!hideMerges)}
            />
          </div>
        </div>
        <div className="sheet-footer">
          <button type="button" className="btn btn-sm" onClick={props.onClose}>
            Cancel
          </button>
          <button
            type="submit"
            className="btn btn-primary btn-sm"
            disabled={hasErrors}
            data-testid="filter-apply"
          >
            OK
          </button>
        </div>
      </form>
    </>
  );
}
