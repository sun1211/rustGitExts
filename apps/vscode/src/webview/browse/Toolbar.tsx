/**
 * The Browse toolbar, laid out as the desktop's macOS main toolbar (`toolbars.tsx` `buildMacMainItems`): repo
 * pill, branch pill (whose popover also holds the branch scope, branch filter, reflog and first-parent switches,
 * as the desktop's), then the filter field, Fetch (with Pull in its menu), Push, Commit and Stash, the
 * utilities (Refresh and Terminal; Reveal in file explorer and Command log are palette-only), the Filter options funnel and Settings.
 * Every action is a `gitext.*` command (G4); the filter itself is view state.
 */
import { useState, type ChangeEvent, type KeyboardEvent, type MouseEvent, type ReactElement } from "react";
import {
  DEFAULT_REVISION_FILTER,
  isFilterActive,
  type BranchOptionModel,
  type BranchScope,
  type BrowseStateModel,
  type RevisionFilterModel,
  type TextFilterKind,
} from "../../shared/service-contract.js";
import { Icon, type IconName } from "../icons.js";
import { menuItemClass, Popover } from "./Popover.js";

export interface ToolbarProps {
  readonly state: BrowseStateModel;
  readonly filter: RevisionFilterModel;
  onFilterChange(patch: Partial<RevisionFilterModel>): void;
  onCommand(commandId: string, ...args: readonly unknown[]): void;
  onSelectRepository(path: string): void;
  loadBranches(): Promise<readonly BranchOptionModel[]>;
  /** Opens the advanced filter sheet. */
  onAdvancedFilter(): void;
  /** The filter field's keys while Smart Search is on (arrows through the hits, Enter to reveal one). */
  onFilterKeyDown(event: KeyboardEvent<HTMLInputElement>): void;
}

function pillClass(isOpen: boolean): string {
  return isOpen ? "toolbar-pill toolbar-pill-pressed" : "toolbar-pill";
}

function activeRepoName(state: BrowseStateModel): string {
  return state.repos.find((repo) => repo.path === state.activeRepo)?.name ?? "No repository";
}

function branchLabel(state: BrowseStateModel): string {
  if (state.activeRepo === undefined) {
    return "—";
  }
  return state.isDetached ? "detached HEAD" : (state.branch ?? "—");
}

function renderCheck(checked: boolean): ReactElement | undefined {
  return checked ? <Icon name="checkBold" size={15} /> : undefined;
}

/** A menu row running a `gitext.*` command, then closing the menu. */
function commandItem(
  props: ToolbarProps,
  close: () => void,
  label: string,
  commandId: string,
  icon?: IconName,
): ReactElement {
  return (
    <div
      key={commandId}
      className="menu-item"
      role="menuitem"
      onClick={() => {
        props.onCommand(commandId);
        close();
      }}
    >
      {renderMenuIcon(icon)}
      {label}
    </div>
  );
}

function renderMenuIcon(icon: IconName | undefined): ReactElement | undefined {
  if (icon === undefined) {
    return <span className="vsc-menu-icon-space" />;
  }
  return <Icon name={icon} size={15} />;
}

// ---- Repository pill ----

function renderRepoItem(
  props: ToolbarProps,
  close: () => void,
  repo: { readonly path: string; readonly name: string },
): ReactElement {
  const checked = repo.path === props.state.activeRepo;
  return (
    <div
      key={repo.path}
      className={menuItemClass(checked)}
      role="menuitem"
      title={repo.path}
      onClick={() => {
        props.onSelectRepository(repo.path);
        close();
      }}
    >
      {renderCheck(checked)}
      {repo.name}
    </div>
  );
}

function RepoPill(props: ToolbarProps): ReactElement {
  const name = activeRepoName(props.state);
  return (
    <Popover
      width={240}
      renderTrigger={(isOpen, toggle) => (
        <button
          className={pillClass(isOpen)}
          style={{ maxWidth: "220px" }}
          title={`${name} — click to switch repos`}
          onClick={toggle}
          aria-haspopup="menu"
        >
          <Icon name="folder" size={16} />
          <span className="text-body-md toolbar-pill-text">{name}</span>
          <Icon name="chevronDown" size={11} color="var(--label-3)" />
        </button>
      )}
      renderBody={(close) => (
        <>
          {/* Long repo lists scroll; "Open Repository…" below stays pinned */}
          <div className="vsc-menu-scroll">
            {props.state.repos.map((repo) => renderRepoItem(props, close, repo))}
          </div>
          <div className="menu-sep" />
          {commandItem(props, close, "Open Repository…", "gitext.openRepository", "folder")}
        </>
      )}
    />
  );
}

// ---- Branch pill ----

function renderAheadBadge(state: BrowseStateModel): ReactElement | undefined {
  if (state.ahead === 0) {
    return undefined;
  }
  return (
    <span className="badge badge-accent vsc-pill-badge" title={`${state.ahead} commit(s) to push`}>
      {state.ahead}↑
    </span>
  );
}

function renderBehindBadge(state: BrowseStateModel): ReactElement | undefined {
  if (state.behind === 0) {
    return undefined;
  }
  return (
    <span className="badge vsc-pill-badge" title={`${state.behind} commit(s) to pull`}>
      {state.behind}↓
    </span>
  );
}

function matchesQuery(branch: BranchOptionModel, query: string): boolean {
  return branch.name.toLowerCase().includes(query.trim().toLowerCase());
}

function renderBranchItem(props: ToolbarProps, close: () => void, branch: BranchOptionModel): ReactElement {
  return (
    <div
      key={`${branch.isRemote}-${branch.name}`}
      className={menuItemClass(branch.isCurrent)}
      role="menuitem"
      onClick={() => {
        // Picking the current branch again does nothing, as the desktop's popover
        if (!branch.isCurrent) {
          props.onCommand("gitext.checkoutBranch", branch.name);
        }
        close();
      }}
    >
      {renderCheck(branch.isCurrent)}
      <span className="vsc-menu-label" title={branch.name}>
        {branch.name}
      </span>
    </div>
  );
}

function renderBranchSection(
  props: ToolbarProps,
  close: () => void,
  branches: readonly BranchOptionModel[],
  heading: string,
): ReactElement | undefined {
  if (branches.length === 0) {
    return undefined;
  }
  return (
    <>
      <div className="menu-sep" />
      <div className="text-cap vsc-menu-heading">{heading}</div>
      {branches.map((branch) => renderBranchItem(props, close, branch))}
    </>
  );
}

/** One of the branch-scope rows (All branches / Current branch only / Filtered branches); the active one is checked. */
function renderScopeRow(props: ToolbarProps, scope: BranchScope, label: string): ReactElement {
  const checked = props.filter.scope === scope;
  return (
    <div
      key={scope}
      className={menuItemClass(checked)}
      role="menuitemradio"
      aria-checked={checked}
      data-testid={`scope-${scope}`}
      onClick={() => props.onFilterChange({ scope })}
    >
      {renderCheck(checked)}
      {label}
    </div>
  );
}

/** The branch filter field, shown while "Filtered branches" is the scope (desktop branch popover). */
function renderBranchFilterField(props: ToolbarProps): ReactElement | undefined {
  if (props.filter.scope !== "filtered") {
    return undefined;
  }
  return (
    <div className="field field-search vsc-menu-field">
      <Icon name="branch" size={14} />
      <input
        placeholder="Branch filter (names or expressions)"
        value={props.filter.branchFilter}
        aria-label="Branch filter"
        data-testid="branch-filter"
        onChange={(event) => props.onFilterChange({ branchFilter: event.target.value })}
      />
    </div>
  );
}

/** A yes/no row (Show reflog, Show only first parent), checked while on. */
function renderToggleRow(
  checked: boolean,
  label: string,
  testId: string,
  onToggle: () => void,
): ReactElement {
  return (
    <div
      className={menuItemClass(checked)}
      role="menuitemcheckbox"
      aria-checked={checked}
      data-testid={testId}
      onClick={onToggle}
    >
      {renderCheck(checked)}
      {label}
    </div>
  );
}

function BranchMenu(
  props: ToolbarProps & { readonly close: () => void; readonly branches: readonly BranchOptionModel[] },
): ReactElement {
  const [query, setQuery] = useState("");
  const matching = props.branches.filter((branch) => matchesQuery(branch, query));
  const locals = matching.filter((branch) => !branch.isRemote);
  const remotes = matching.filter((branch) => branch.isRemote);
  return (
    <>
      <div className="field field-search vsc-menu-field">
        <Icon name="search" size={14} />
        <input
          placeholder="Search branches…"
          value={query}
          autoFocus
          onChange={(event) => setQuery(event.target.value)}
          aria-label="Search branches"
        />
      </div>
      <div className="vsc-menu-scroll">
        {locals.map((branch) => renderBranchItem(props, props.close, branch))}
        {renderBranchSection(props, props.close, remotes, "Remote branches")}
      </div>
      <div className="menu-sep" />
      {commandItem(props, props.close, "New Branch…", "gitext.createBranch", "plus")}
      {commandItem(props, props.close, "Checkout…", "gitext.checkoutBranch", "branch")}
      <div className="menu-sep" />
      {renderScopeRow(props, "all", "All branches")}
      {renderScopeRow(props, "current", "Current branch only")}
      {renderScopeRow(props, "filtered", "Filtered branches")}
      {renderBranchFilterField(props)}
      <div className="menu-sep" />
      {renderToggleRow(props.filter.reflog, "Show reflog", "toggle-reflog", () =>
        props.onFilterChange({ reflog: !props.filter.reflog }),
      )}
      {renderToggleRow(props.filter.firstParentOnly, "Show only first parent", "toggle-first-parent", () =>
        props.onFilterChange({ firstParentOnly: !props.filter.firstParentOnly }),
      )}
    </>
  );
}

function BranchPill(props: ToolbarProps): ReactElement {
  const [branches, setBranches] = useState<readonly BranchOptionModel[]>([]);
  const label = branchLabel(props.state);
  return (
    <Popover
      width={250}
      onOpen={() => void props.loadBranches().then(setBranches, () => setBranches([]))}
      renderTrigger={(isOpen, toggle) => (
        <button
          className={pillClass(isOpen)}
          title="Switch branch"
          onClick={toggle}
          disabled={props.state.activeRepo === undefined}
          aria-haspopup="menu"
          data-testid="branch-pill"
        >
          <Icon name="branch" size={16} color="var(--branch-local)" />
          <span className="text-body-md toolbar-pill-text">{label}</span>
          {renderAheadBadge(props.state)}
          {renderBehindBadge(props.state)}
          <Icon name="chevronDown" size={11} color="var(--label-3)" />
        </button>
      )}
      renderBody={(close) => <BranchMenu {...props} close={close} branches={branches} />}
    />
  );
}

// ---- Fetch / Push / Commit / Stash ----

function isIdle(state: BrowseStateModel): boolean {
  return state.activeRepo !== undefined && state.busy === undefined;
}

/** A click on the divider or arrow opens the menu; anywhere else runs the button's main action. */
export function handleSplitClick(
  event: MouseEvent<HTMLElement>,
  openMenu: () => void,
  primary: () => void,
): void {
  const target = event.target as Element;
  if (target.closest("[data-part='menu']") !== null) {
    openMenu();
    return;
  }
  primary();
}

function renderCountBadge(count: number, prefix: string, className: string): ReactElement | undefined {
  if (count === 0) {
    return undefined;
  }
  return (
    <span className={className} style={{ marginLeft: "2px" }}>
      {prefix}
      {count}
    </span>
  );
}

/** A split button: the face runs `commandId`, the arrow opens `renderMenu`. */
function SplitButton(props: {
  readonly toolbar: ToolbarProps;
  readonly label: string;
  readonly icon: IconName;
  readonly title: string;
  readonly commandId: string;
  readonly badge: ReactElement | undefined;
  readonly testId: string;
  readonly renderMenu: (close: () => void) => ReactElement;
}): ReactElement {
  return (
    <Popover
      width={220}
      renderTrigger={(_isOpen, toggle) => (
        <button
          className="btn btn-split btn-sm"
          disabled={!isIdle(props.toolbar.state)}
          title={props.title}
          data-testid={props.testId}
          onClick={(event: MouseEvent<HTMLButtonElement>) =>
            handleSplitClick(event, toggle, () => props.toolbar.onCommand(props.commandId))
          }
        >
          <Icon name={props.icon} size={14} />
          <span>{props.label}</span>
          {props.badge}
          <span data-part="menu" style={{ display: "contents" }}>
            <span className="btn-split-div" />
            <Icon name="chevronDown" size={10} />
          </span>
        </button>
      )}
      renderBody={props.renderMenu}
    />
  );
}

function FetchButton(props: ToolbarProps): ReactElement {
  return (
    <SplitButton
      toolbar={props}
      label="Fetch"
      icon="download"
      title="Fetch from the remotes (click the arrow for Pull)"
      commandId="gitext.fetch"
      testId="fetch-button"
      badge={renderCountBadge(props.state.behind, "↓", "badge")}
      renderMenu={(close) => (
        <>
          {commandItem(props, close, "Pull - merge", "gitext.pull")}
          {commandItem(props, close, "Pull - rebase", "gitext.pullRebase")}
          <div className="menu-sep" />
          {commandItem(props, close, "Fetch", "gitext.fetch")}
          {commandItem(props, close, "Fetch all", "gitext.fetchAll")}
          {commandItem(props, close, "Fetch and prune all", "gitext.fetchPruneAll")}
        </>
      )}
    />
  );
}

function StashButton(props: ToolbarProps): ReactElement {
  return (
    <SplitButton
      toolbar={props}
      label="Stash"
      icon="archive"
      title="Stash changes (click the arrow for more)"
      commandId="gitext.stash"
      testId="stash-button"
      badge={renderCountBadge(props.state.stashCount, "", "badge")}
      renderMenu={(close) => (
        <>
          {commandItem(props, close, "Stash", "gitext.stash")}
          {commandItem(props, close, "Stash staged", "gitext.stashStaged")}
          {commandItem(props, close, "Stash pop", "gitext.stashPop")}
          <div className="menu-sep" />
          {commandItem(props, close, "Manage stashes…", "gitext.manageStashes")}
          {commandItem(props, close, "Create a stash…", "gitext.createStash")}
        </>
      )}
    />
  );
}

// ---- Filter field and options ----

function FilterField(props: ToolbarProps): ReactElement {
  const handleKeyDown = (event: KeyboardEvent<HTMLInputElement>): void => {
    // Smart Search's hit list gets the arrows, Enter and (when it is showing) Escape first
    props.onFilterKeyDown(event);
    // Nobody took the key: Escape empties a plain filter, as it always did
    if (event.key === "Escape" && !event.defaultPrevented) {
      props.onFilterChange({ text: "" });
    }
  };
  return (
    <div className="field field-search vsc-toolbar-search">
      <Icon name="funnel" size={15} />
      <input
        placeholder={getFilterPlaceholder(props.filter)}
        value={props.filter.text}
        aria-label="Filter commits"
        data-testid="toolbar-search"
        onChange={(event: ChangeEvent<HTMLInputElement>) =>
          props.onFilterChange({ text: event.target.value })
        }
        onKeyDown={handleKeyDown}
      />
      {renderFilterToggles(props)}
    </div>
  );
}

/** The four toggles inside the field (ADR 0019, D12): the only place search is configured, for the filter and for Smart Search alike. */
function renderFilterToggles(props: ToolbarProps): ReactElement {
  const { filter, onFilterChange } = props;
  return (
    <>
      {renderFieldToggle("toolbar-match-case", "Aa", "Match case", filter.matchCase, false, (isOn) => onFilterChange({ matchCase: isOn }))}
      {renderFieldToggle("toolbar-whole-word", "ab", "Match whole word", filter.wholeWord, false, (isOn) => onFilterChange({ wholeWord: isOn }))}
      {renderFieldToggle("toolbar-regex", ".*", getRegexTitle(filter), isRegexPressed(filter), filter.smart, (isOn) => onFilterChange({ regex: isOn }))}
      {renderFieldToggle("toolbar-smart", "✦", SMART_TITLE, filter.smart, false, (isOn) => onFilterChange({ smart: isOn }))}
    </>
  );
}

const REGEX_OFF_IN_SMART_TITLE = "Regular expressions apply to the filter, not to Smart search (turn Smart off to use them)";
const SMART_TITLE =
  'Smart search: rank commits by words and by meaning, listed above the grid. Match case and Whole word make it literal (no matches by meaning). Operators: author:name path:src/ since:2026-01-01 "a phrase" -exclude';

/** Regex means nothing to Smart search (ADR 0019 D4: a regex built from user input could hang the extension host). */
function getRegexTitle(filter: RevisionFilterModel): string {
  // Smart mode: the button is off and says why
  if (filter.smart) {
    return REGEX_OFF_IN_SMART_TITLE;
  }
  return "Use regular expression";
}

/** Regex shows as on only while it applies: in smart mode it is forced off, whatever it was set to before. */
function isRegexPressed(filter: RevisionFilterModel): boolean {
  // Smart mode ignores the Regex setting but keeps it, so it is back when Smart is switched off
  if (filter.smart) {
    return false;
  }
  return filter.regex;
}

function renderFieldToggle(
  testId: string,
  label: string,
  title: string,
  isOn: boolean,
  isDisabled: boolean,
  onChange: (isOn: boolean) => void,
): ReactElement {
  return (
    <button
      type="button"
      className={getFieldToggleClass(isOn)}
      aria-pressed={isOn}
      aria-label={title}
      title={title}
      disabled={isDisabled}
      data-testid={testId}
      // A mouse press must not take the focus from the input: typing goes on right after a toggle is clicked
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => onChange(!isOn)}
    >
      {label}
    </button>
  );
}

function getFieldToggleClass(isOn: boolean): string {
  // Pressed reads as an accent chip, like the VS Code search box
  if (isOn) {
    return "vsc-field-toggle vsc-field-toggle-on";
  }
  return "vsc-field-toggle";
}

/** The field's hint names what it matches, so a choice made in the funnel menu is visible without opening it. */
function getFilterPlaceholder(filter: RevisionFilterModel): string {
  // Smart mode searches instead of filtering, so the hint must not promise a filter
  if (filter.smart) {
    return "Smart search commits…";
  }
  switch (filter.textKind) {
    case "author":
      return "Filter by author…";
    case "committer":
      return "Filter by committer…";
    case "diff":
      return "Filter by diff content (slow)…";
    default:
      return "Filter commits, files…";
  }
}

function getFunnelClass(isActive: boolean): string {
  return isActive ? "btn btn-icon-sm vsc-filter-active" : "btn btn-icon-sm";
}

function getFunnelTitle(isActive: boolean): string {
  return isActive ? "Filter options (a filter is active)" : "Filter options";
}

const TEXT_KINDS: readonly { readonly kind: TextFilterKind; readonly label: string }[] = [
  { kind: "message", label: "Message" },
  { kind: "author", label: "Author" },
  { kind: "committer", label: "Committer" },
  { kind: "diff", label: "Diff contains (slow)" },
];

/**
 * The funnel at the end of the toolbar (desktop "Filter options"): what the filter field matches, then reset
 * path / reset all, then the advanced filter.
 */
function FilterOptions(props: ToolbarProps): ReactElement {
  return (
    <Popover
      width={220}
      alignRight
      renderTrigger={(_isOpen, toggle) => (
        <button
          className={getFunnelClass(isFilterActive(props.filter))}
          title={getFunnelTitle(isFilterActive(props.filter))}
          onClick={toggle}
          aria-haspopup="menu"
          data-testid="filter-options"
        >
          <Icon name="funnel" size={14} />
        </button>
      )}
      renderBody={(close) => (
        <>
          <div className="text-cap vsc-menu-heading">Filter by</div>
          {TEXT_KINDS.map((entry) => renderKindRow(props, entry.kind, entry.label))}
          <div className="menu-sep" />
          <div
            className="menu-item vsc-menu-item-indent"
            role="menuitem"
            onClick={() => {
              props.onFilterChange({ pathFilter: "" });
              close();
            }}
          >
            Reset path filter
          </div>
          <div
            className="menu-item vsc-menu-item-indent"
            role="menuitem"
            data-testid="reset-filters"
            onClick={() => {
              props.onFilterChange(DEFAULT_REVISION_FILTER);
              close();
            }}
          >
            Reset revision filters
          </div>
          <div className="menu-sep" />
          <div
            className="menu-item vsc-menu-item-indent"
            role="menuitem"
            data-testid="advanced-filter"
            onClick={() => {
              props.onAdvancedFilter();
              close();
            }}
          >
            Advanced filter…
          </div>
        </>
      )}
    />
  );
}

function renderKindRow(props: ToolbarProps, kind: TextFilterKind, label: string): ReactElement {
  const checked = props.filter.textKind === kind;
  return (
    <div
      key={kind}
      className={menuItemClass(checked)}
      role="menuitemradio"
      aria-checked={checked}
      data-testid={`kind-${kind}`}
      onClick={() => props.onFilterChange({ textKind: kind })}
    >
      {renderCheck(checked)}
      {label}
    </div>
  );
}

function renderBusy(state: BrowseStateModel): ReactElement | undefined {
  if (state.busy === undefined) {
    return undefined;
  }
  return (
    <span className="vsc-spinner-row text-cap" role="status">
      <span className="spinner" />
      {state.busy}
    </span>
  );
}

function iconButton(props: ToolbarProps, title: string, icon: IconName, commandId: string): ReactElement {
  return (
    <button
      className="btn btn-icon-sm"
      title={title}
      aria-label={title}
      disabled={props.state.activeRepo === undefined}
      onClick={() => props.onCommand(commandId)}
    >
      <Icon name={icon} size={14} />
    </button>
  );
}

export function Toolbar(props: ToolbarProps): ReactElement {
  const { state } = props;
  const idle = isIdle(state);
  return (
    <div className="toolbar vsc-toolbar" role="toolbar" aria-label="GitExt">
      <RepoPill {...props} />
      <BranchPill {...props} />
      <div style={{ flex: 1 }} />
      <FilterField {...props} />
      <FetchButton {...props} />
      <button
        className="btn btn-sm"
        disabled={!idle}
        title="Push"
        onClick={() => props.onCommand("gitext.push")}
      >
        <Icon name="upload" size={14} />
        <span>Push</span>
        {renderCountBadge(state.ahead, "", "badge")}
      </button>
      <button
        className="btn btn-primary btn-sm"
        disabled={!idle}
        title="Commit"
        onClick={() => props.onCommand("gitext.commit")}
      >
        <Icon name="check" size={14} />
        <span>Commit</span>
        {renderCountBadge(state.changedCount, "", "badge badge-on-accent")}
      </button>
      <StashButton {...props} />
      <div className="toolbar-sep" />
      {renderBusy(state)}
      {iconButton(props, "Refresh", "refresh", "gitext.refresh")}
      {/* The terminal button sits right after Refresh: it opens a terminal in the active repository's root folder */}
      {iconButton(props, "Open in terminal", "terminal", "gitext.openTerminal")}
      {/* Reveal in file explorer and Command log stay out of the toolbar (their commands are in the palette) */}
      {/* {iconButton(props, "Reveal in file explorer", "reveal", "gitext.revealInOS")} */}
      {/* {iconButton(props, "Command log", "log", "gitext.showCommandLog")} */}
      <FilterOptions {...props} />
      {/* <button
        className="btn btn-icon-sm"
        title="Settings"
        aria-label="Settings"
        onClick={() => props.onCommand("gitext.openSettings")}
      >
        <Icon name="settings" size={14} />
      </button> */}
    </div>
  );
}
