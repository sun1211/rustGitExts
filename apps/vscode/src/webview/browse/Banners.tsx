/**
 * The repository-state banners (desktop `banners.tsx`): bisect (Good / Bad / Skip / Stop bisect), and any
 * operation in progress (merge, rebase with its step, cherry-pick, revert, `git am`) with Resolve… while
 * conflicts remain, Continue (disabled until they are resolved), Skip where git has one, and Abort. Every
 * button is a `gitext.*` command; the host confirms the destructive ones.
 */
import type { ReactElement } from "react";
import type { BrowseStateModel } from "../../shared/service-contract.js";
import { Icon } from "../icons.js";

interface BannerAction {
  readonly label: string;
  readonly commandId: string;
  readonly disabled?: boolean;
}

export interface BannersProps {
  readonly state: BrowseStateModel;
  onCommand(commandId: string): void;
}

/** "Rebase in progress (step 2 of 5)" and the others' leads, as the desktop's `getMessage`. */
export function operationLead(state: BrowseStateModel): string {
  switch (state.repoState) {
    case "merging":
      return "Merge in progress";
    case "rebasing":
    case "rebasing-interactive":
      return `Rebase in progress${stepText(state)}`;
    case "cherry-picking":
      return "Cherry-pick in progress";
    case "reverting":
      return "Revert in progress";
    case "applying-mailbox":
      return "Applying patches (git am)";
    default:
      return "Operation in progress";
  }
}

function stepText(state: BrowseStateModel): string {
  if (state.rebaseStep === undefined) {
    return "";
  }
  return ` (step ${state.rebaseStep.step} of ${state.rebaseStep.total})`;
}

/** The banner's buttons for an operation in progress (desktop `getActions`). */
export function operationActions(state: BrowseStateModel): readonly BannerAction[] {
  const resolve: readonly BannerAction[] = state.hasConflicts
    ? [{ label: "Resolve…", commandId: "gitext.resolveConflicts" }]
    : [];
  const proceed: BannerAction = {
    label: "Continue",
    commandId: "gitext.continueOperation",
    disabled: state.hasConflicts,
  };
  const abort: BannerAction = { label: "Abort", commandId: "gitext.abortOperation" };
  // Only a rebase and `git am` can skip the commit (patch) that stopped them
  const canSkip =
    state.repoState === "rebasing" ||
    state.repoState === "rebasing-interactive" ||
    state.repoState === "applying-mailbox";
  const skip: readonly BannerAction[] = canSkip ? [{ label: "Skip", commandId: "gitext.skipOperation" }] : [];
  return [...resolve, proceed, ...skip, abort];
}

function detailText(hasConflicts: boolean): string {
  if (hasConflicts) {
    return "there are unresolved merge conflicts. Resolve them before continuing.";
  }
  return "continue when you are ready, or abort to go back.";
}

function renderActions(
  actions: readonly BannerAction[],
  onCommand: (commandId: string) => void,
): ReactElement {
  return (
    <div className="banner-actions">
      {actions.map((action) => (
        <button
          key={action.commandId}
          className="btn btn-sm"
          disabled={action.disabled === true}
          onClick={() => onCommand(action.commandId)}
        >
          {action.label}
        </button>
      ))}
    </div>
  );
}

function bannerClass(hasConflicts: boolean): string {
  // Unresolved conflicts are the design's danger banner; an operation that is merely paused is informational
  return hasConflicts ? "banner banner-danger vsc-banner" : "banner banner-info vsc-banner";
}

function BisectBanner(props: BannersProps): ReactElement {
  return (
    <div className="banner banner-info vsc-banner" role="alert" data-testid="bisect-banner">
      <span className="bisect-progress" aria-hidden="true">
        <span className="bisect-dot bisect-dot-good" />
        <span className="bisect-progress-line" />
        <span className="bisect-dot bisect-dot-current" />
        <span className="bisect-progress-line" />
        <span className="bisect-dot bisect-dot-bad" />
      </span>
      <div className="banner-text text-sec">
        <b>Bisect in progress</b> — mark the checked-out revision, or pick one in the list.
      </div>
      {renderActions(
        [
          { label: "Good", commandId: "gitext.bisectGood" },
          { label: "Bad", commandId: "gitext.bisectBad" },
          { label: "Skip", commandId: "gitext.bisectSkip" },
          { label: "Stop bisect", commandId: "gitext.bisectStop" },
        ],
        props.onCommand,
      )}
    </div>
  );
}

export function RepoStateBanner(props: BannersProps): ReactElement | undefined {
  const { state } = props;
  if (state.repoState === "clean") {
    return undefined;
  }
  if (state.repoState === "bisecting") {
    return <BisectBanner {...props} />;
  }
  return (
    <div className={bannerClass(state.hasConflicts)} role="alert" data-testid="repo-state-banner">
      <Icon name="alert" size={15} />
      <div className="banner-text text-sec">
        <b>{operationLead(state)}</b> — {detailText(state.hasConflicts)}
      </div>
      {renderActions(operationActions(state), props.onCommand)}
    </div>
  );
}
