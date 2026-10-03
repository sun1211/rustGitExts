/**
 * The toolbar of the design screen: repo pill, branch pill, filter field, Fetch / Push / Commit, then
 * Refresh, Filter options and Settings. No sidebar toggle and no commit counter: the design drops both
 * because VS Code's own views already provide navigation. Every action is a `gitext.*` command (G4).
 */
import { useState, type ChangeEvent, type KeyboardEvent, type MouseEvent, type ReactElement } from "react";
import type { BranchOptionModel, BrowseStateModel } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";
import type { ViewState } from "../view-state.js";
import { menuItemClass, Popover } from "./Popover.js";

export interface ToolbarProps {
  readonly state: BrowseStateModel;
  readonly view: ViewState;
  onViewChange(patch: Partial<ViewState>): void;
  onCommand(commandId: string, ...args: readonly unknown[]): void;
  onSelectRepository(path: string): void;
  loadBranches(): Promise<readonly BranchOptionModel[]>;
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

function renderCheck(checked: boolean): ReactElement | undefined {
  return checked ? <Icon name="checkBold" size={15} /> : undefined;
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
          {props.state.repos.map((repo) => renderRepoItem(props, close, repo))}
          <div className="menu-sep" />
          <div
            className="menu-item"
            role="menuitem"
            onClick={() => {
              props.onCommand("gitext.openRepository");
              close();
            }}
          >
            <Icon name="folder" size={15} />
            Open Repository…
          </div>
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
    <span
      className="badge badge-accent"
      style={{ height: "14px", minWidth: "14px", fontSize: "9px", flex: "none" }}
      title={`${state.ahead} commit(s) to push`}
    >
      {state.ahead}↑
    </span>
  );
}

function renderBehindBadge(state: BrowseStateModel): ReactElement | undefined {
  if (state.behind === 0) {
    return undefined;
  }
  return (
    <span
      className="badge"
      style={{ height: "14px", minWidth: "14px", fontSize: "9px", flex: "none" }}
      title={`${state.behind} commit(s) to pull`}
    >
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
        props.onCommand("gitext.checkoutBranch", branch.name);
        close();
      }}
    >
      {renderCheck(branch.isCurrent)}
      {branch.name}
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
      <div className="text-cap" style={{ padding: "2px 8px", color: "var(--label-3)" }}>
        {heading}
      </div>
      {branches.map((branch) => renderBranchItem(props, close, branch))}
    </>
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
      <div
        className="field field-search"
        style={{
          marginBottom: "5px",
          padding: "0 6px",
          border: "1px solid var(--separator-strong)",
          borderRadius: "5px",
          height: "22px",
        }}
      >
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
      <div
        className="menu-item"
        role="menuitem"
        onClick={() => {
          props.onCommand("gitext.createBranch");
          props.close();
        }}
      >
        <Icon name="plus" size={15} />
        New Branch…
      </div>
    </>
  );
}

function BranchPill(props: ToolbarProps): ReactElement {
  const [branches, setBranches] = useState<readonly BranchOptionModel[]>([]);
  const label = branchLabel(props.state);
  return (
    <Popover
      width={230}
      onOpen={() => void props.loadBranches().then(setBranches, () => setBranches([]))}
      renderTrigger={(isOpen, toggle) => (
        <button
          className={pillClass(isOpen)}
          title={label}
          onClick={toggle}
          disabled={props.state.activeRepo === undefined}
          aria-haspopup="menu"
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

// ---- Fetch / Push / Commit ----

function isIdle(state: BrowseStateModel): boolean {
  return state.activeRepo !== undefined && state.busy === undefined;
}

function FetchButton(props: ToolbarProps): ReactElement {
  const disabled = !isIdle(props.state);
  const menuItem = (close: () => void, label: string, commandId: string): ReactElement => (
    <div
      className="menu-item"
      role="menuitem"
      onClick={() => {
        props.onCommand(commandId);
        close();
      }}
    >
      {label}
    </div>
  );
  return (
    <Popover
      width={200}
      renderTrigger={(_isOpen, toggle) => (
        <button
          className="btn btn-split btn-sm"
          disabled={disabled}
          title="Fetch (click the arrow for more)"
          onClick={(event: MouseEvent<HTMLButtonElement>) =>
            handleSplitClick(event, toggle, () => props.onCommand("gitext.fetch"))
          }
        >
          <Icon name="download" size={14} />
          <span>Fetch</span>
          <span data-part="menu" style={{ display: "contents" }}>
            <span className="btn-split-div" />
            <Icon name="chevronDown" size={10} />
          </span>
        </button>
      )}
      renderBody={(close) => (
        <>
          {menuItem(close, "Fetch", "gitext.fetch")}
          {menuItem(close, "Fetch all remotes", "gitext.fetchAll")}
          {menuItem(close, "Fetch all and prune", "gitext.fetchPruneAll")}
          <div className="menu-sep" />
          {menuItem(close, "Pull (merge)", "gitext.pull")}
          {menuItem(close, "Pull (rebase)", "gitext.pullRebase")}
        </>
      )}
    />
  );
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

function renderPushBadge(state: BrowseStateModel): ReactElement | undefined {
  return state.ahead > 0 ? (
    <span className="badge" style={{ marginLeft: "2px" }}>
      {state.ahead}
    </span>
  ) : undefined;
}

function renderCommitBadge(state: BrowseStateModel): ReactElement | undefined {
  return state.changedCount > 0 ? (
    <span className="badge badge-on-accent" style={{ marginLeft: "2px" }}>
      {state.changedCount}
    </span>
  ) : undefined;
}

// ---- Filter field and options ----

function FilterField(props: ToolbarProps): ReactElement {
  const clearOnEscape = (event: KeyboardEvent<HTMLInputElement>): void => {
    if (event.key === "Escape") {
      props.onViewChange({ filterText: "" });
    }
  };
  return (
    <div
      className="field field-search"
      style={{
        width: "190px",
        padding: "0 8px",
        border: "1px solid var(--separator-strong)",
        borderRadius: "6px",
        height: "30px",
      }}
    >
      <Icon name="funnel" size={15} />
      <input
        placeholder="Filter commits, files…"
        value={props.view.filterText}
        aria-label="Filter commits"
        onChange={(event: ChangeEvent<HTMLInputElement>) =>
          props.onViewChange({ filterText: event.target.value })
        }
        onKeyDown={clearOnEscape}
      />
    </div>
  );
}

function renderOption(label: string, checked: boolean, onToggle: () => void): ReactElement {
  return (
    <div className={menuItemClass(checked)} role="menuitemcheckbox" aria-checked={checked} onClick={onToggle}>
      {renderCheck(checked)}
      {label}
    </div>
  );
}

function FilterOptions(props: ToolbarProps): ReactElement {
  const { view } = props;
  return (
    <Popover
      width={200}
      alignRight
      renderTrigger={(_isOpen, toggle) => (
        <button className="btn btn-icon-sm" title="Filter options" onClick={toggle} aria-haspopup="menu">
          <Icon name="funnel" size={14} />
        </button>
      )}
      renderBody={(close) => (
        <>
          {renderOption("All branches", view.allBranches, () =>
            props.onViewChange({ allBranches: !view.allBranches }),
          )}
          {renderOption("First parent only", view.firstParentOnly, () =>
            props.onViewChange({ firstParentOnly: !view.firstParentOnly }),
          )}
          {renderOption("Hide merge commits", view.hideMerges, () =>
            props.onViewChange({ hideMerges: !view.hideMerges }),
          )}
          <div className="menu-sep" />
          <div
            className="menu-item vsc-menu-item-indent"
            role="menuitem"
            onClick={() => {
              props.onViewChange({
                filterText: "",
                allBranches: false,
                firstParentOnly: false,
                hideMerges: false,
              });
              close();
            }}
          >
            Reset filters
          </div>
        </>
      )}
    />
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
        {renderPushBadge(state)}
      </button>
      <button
        className="btn btn-primary btn-sm"
        disabled={!idle}
        title="Commit"
        onClick={() => props.onCommand("gitext.commit")}
      >
        <Icon name="check" size={14} />
        <span>Commit</span>
        {renderCommitBadge(state)}
      </button>
      <div className="toolbar-sep" />
      {renderBusy(state)}
      <button
        className="btn btn-icon-sm"
        title="Refresh"
        disabled={state.activeRepo === undefined}
        onClick={() => props.onCommand("gitext.refresh")}
      >
        <Icon name="refresh" size={14} />
      </button>
      <FilterOptions {...props} />
      <button
        className="btn btn-icon-sm"
        title="Settings"
        onClick={() => props.onCommand("gitext.openSettings")}
      >
        <Icon name="settings" size={14} />
      </button>
    </div>
  );
}
