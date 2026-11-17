/**
 * Form controls in the original's WinForms vocabulary: Button, CheckBox, RadioGroup, TextBox,
 * NumberBox, Select, ComboBox, GroupBox, FormRow, Spinner, Banner. Each takes value-shaped
 * callbacks (`onValueChange(next)`) rather than DOM events so callers stay UI-framework-agnostic.
 */
import { useId, type ChangeEvent, type KeyboardEvent, type ReactElement, type ReactNode } from "react";
import { Icon } from "./icon.js";
import { stripMnemonic } from "./menu-model.js";

export type ButtonVariant = "default" | "primary" | "danger" | "flat";
/** `small` is the compact 22px button (docs/design/mac-refresh `.btn-sm`): banner actions, "Choose…", per-hunk actions. */
export type ButtonSize = "default" | "small";

export interface ButtonProps {
  readonly children?: ReactNode;
  readonly label?: string | undefined;
  readonly icon?: string | undefined;
  readonly variant?: ButtonVariant | undefined;
  readonly size?: ButtonSize | undefined;
  readonly type?: "button" | "submit" | undefined;
  readonly disabled?: boolean | undefined;
  readonly title?: string | undefined;
  readonly testId?: string | undefined;
  /** Takes focus when its dialog opens (read by `Dialog`'s first-field logic). */
  readonly autoFocus?: boolean | undefined;
  /**
   * The click just fired an action that's still running: swap the icon for a spinner, force
   * `disabled` (so a slow response can't be raced by a second click), and keep the label so the
   * button doesn't jump in width. Callers don't need to also pass `disabled` for this case.
   */
  readonly loading?: boolean | undefined;
  readonly onClick?: (() => void) | undefined;
}

export function Button(props: ButtonProps): ReactElement {
  return (
    <button
      type={getButtonType(props.type)}
      className={getButtonClassName(props)}
      disabled={isButtonDisabled(props)}
      title={props.title}
      aria-label={getIconButtonName(props)}
      aria-busy={props.loading}
      data-autofocus={getAutoFocusAttribute(props.autoFocus)}
      data-testid={props.testId}
      onClick={props.onClick}
    >
      {renderButtonIcon(props)}
      {renderButtonLabel(props)}
    </button>
  );
}

function getButtonClassName(props: ButtonProps): string {
  const classes = ["ui-button", `ui-button-${getVariant(props.variant)}`];
  if (props.size === "small") {
    classes.push("ui-button-sm");
  }
  if (isIconOnly(props)) {
    classes.push("ui-button-icon");
  }
  if (props.loading === true) {
    classes.push("ui-button-loading");
  }
  return classes.join(" ");
}

/** `data-autofocus="true"` only when asked: the attribute's mere presence marks the focus target. */
function getAutoFocusAttribute(autoFocus: boolean | undefined): "true" | undefined {
  if (autoFocus === true) {
    return "true";
  }
  return undefined;
}

/** An icon with no text: drawn as a square icon button (docs/design/mac-refresh `.btn-icon`). */
function isIconOnly(props: ButtonProps): boolean {
  return props.icon !== undefined && props.label === undefined && props.children === undefined;
}

/** Nothing else names an icon-only button, so its tooltip does (VoiceOver would read nothing). */
function getIconButtonName(props: ButtonProps): string | undefined {
  if (isIconOnly(props)) {
    return props.title;
  }
  return undefined;
}

function isButtonDisabled(props: ButtonProps): boolean {
  return props.disabled === true || props.loading === true;
}

function getButtonType(type: "button" | "submit" | undefined): "button" | "submit" {
  if (type === undefined) {
    return "button";
  }
  return type;
}

function getVariant(variant: ButtonVariant | undefined): ButtonVariant {
  if (variant === undefined) {
    return "default";
  }
  return variant;
}

function renderButtonIcon(props: ButtonProps): ReactElement | undefined {
  if (props.loading === true) {
    return <Spinner size={getButtonSpinnerSize(props.size)} />;
  }
  if (props.icon === undefined) {
    return undefined;
  }
  return <Icon name={props.icon} />;
}

function getButtonSpinnerSize(size: ButtonSize | undefined): number {
  if (size === "small") {
    return 11;
  }
  return 13;
}

function renderButtonLabel(props: ButtonProps): ReactNode {
  if (props.label !== undefined) {
    return stripMnemonic(props.label);
  }
  return props.children;
}

export interface LinkButtonProps {
  readonly children: ReactNode;
  readonly onClick: () => void;
  readonly title?: string | undefined;
  readonly testId?: string | undefined;
}

/** A button styled as a hyperlink (the original's `LinkLabel`). */
export function LinkButton(props: LinkButtonProps): ReactElement {
  return (
    <button type="button" className="ui-link" title={props.title} data-testid={props.testId} onClick={props.onClick}>
      {props.children}
    </button>
  );
}

export interface CheckBoxProps {
  readonly label: string;
  readonly checked: boolean;
  readonly onValueChange: (checked: boolean) => void;
  readonly disabled?: boolean | undefined;
  readonly title?: string | undefined;
  readonly testId?: string | undefined;
}

export function CheckBox(props: CheckBoxProps): ReactElement {
  return (
    <label className="ui-checkbox" title={props.title}>
      <input
        type="checkbox"
        checked={props.checked}
        disabled={props.disabled}
        data-testid={props.testId}
        onChange={(event) => props.onValueChange(event.target.checked)}
      />
      <span>{stripMnemonic(props.label)}</span>
    </label>
  );
}

export interface RadioOption<T extends string> {
  readonly value: T;
  readonly label: string;
  readonly disabled?: boolean | undefined;
  /** Shown after the label (e.g. a help icon). */
  readonly addon?: ReactNode;
}

export interface RadioGroupProps<T extends string> {
  readonly value: T;
  readonly options: readonly RadioOption<T>[];
  readonly onValueChange: (value: T) => void;
  readonly direction?: "row" | "column" | undefined;
  readonly name?: string | undefined;
}

export function RadioGroup<T extends string>(props: RadioGroupProps<T>): ReactElement {
  const generatedName = useId();
  const name = getRadioName(props.name, generatedName);
  return (
    <div className={`ui-radio-group ui-radio-group-${getDirection(props.direction)}`} role="radiogroup">
      {props.options.map((option) => renderRadio(option, name, props))}
    </div>
  );
}

function getRadioName(name: string | undefined, generated: string): string {
  if (name === undefined) {
    return generated;
  }
  return name;
}

function getDirection(direction: "row" | "column" | undefined): "row" | "column" {
  if (direction === undefined) {
    return "column";
  }
  return direction;
}

function renderRadio<T extends string>(option: RadioOption<T>, name: string, props: RadioGroupProps<T>): ReactElement {
  return (
    <label key={option.value} className="ui-radio">
      <input
        type="radio"
        name={name}
        value={option.value}
        checked={props.value === option.value}
        disabled={option.disabled}
        onChange={() => props.onValueChange(option.value)}
      />
      <span>{stripMnemonic(option.label)}</span>
      {option.addon}
    </label>
  );
}

export interface TextBoxProps {
  readonly value: string;
  readonly onValueChange?: ((value: string) => void) | undefined;
  readonly placeholder?: string | undefined;
  readonly disabled?: boolean | undefined;
  readonly readOnly?: boolean | undefined;
  readonly password?: boolean | undefined;
  readonly autoFocus?: boolean | undefined;
  readonly width?: number | string | undefined;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
  readonly list?: string | undefined;
  readonly onEnter?: (() => void) | undefined;
  /** The value failed validation: a red border and ring (docs/design/mac-refresh components "Error"). */
  readonly invalid?: boolean | undefined;
}

export function TextBox(props: TextBoxProps): ReactElement {
  return (
    <input
      type={getTextBoxType(props.password)}
      className={getTextBoxClassName(props.invalid)}
      aria-invalid={props.invalid}
      value={props.value}
      placeholder={props.placeholder}
      disabled={props.disabled}
      readOnly={props.readOnly}
      autoFocus={props.autoFocus}
      list={props.list}
      // Names, paths, refs and URLs: no spell check, autocorrect or capitalization
      spellCheck={false}
      autoCorrect="off"
      autoCapitalize="off"
      aria-label={props.ariaLabel}
      style={getWidthStyle(props.width)}
      data-testid={props.testId}
      onChange={(event: ChangeEvent<HTMLInputElement>) => props.onValueChange?.(event.target.value)}
      onKeyDown={(event) => handleEnterKey(event, props.onEnter)}
    />
  );
}

function getTextBoxClassName(invalid: boolean | undefined): string {
  if (invalid === true) {
    return "ui-textbox ui-textbox-invalid";
  }
  return "ui-textbox";
}

function handleEnterKey(event: KeyboardEvent<HTMLInputElement>, onEnter: (() => void) | undefined): void {
  if (event.key === "Enter" && onEnter !== undefined) {
    event.preventDefault();
    onEnter();
  }
}

function getTextBoxType(password: boolean | undefined): "password" | "text" {
  if (password === true) {
    return "password";
  }
  return "text";
}

function getWidthStyle(width: number | string | undefined): { readonly width: number | string } | undefined {
  if (width === undefined) {
    return undefined;
  }
  return { width };
}

export interface TextAreaProps {
  readonly value: string;
  readonly onValueChange?: ((value: string) => void) | undefined;
  readonly rows?: number | undefined;
  readonly placeholder?: string | undefined;
  readonly readOnly?: boolean | undefined;
  readonly monospace?: boolean | undefined;
  /** Prose (commit message, notes): native spell check and sentence capitalization. */
  readonly spellCheck?: boolean | undefined;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
  readonly disabled?: boolean | undefined;
}

export function TextArea(props: TextAreaProps): ReactElement {
  return (
    <textarea
      className={getTextAreaClassName(props.monospace)}
      value={props.value}
      rows={props.rows}
      placeholder={props.placeholder}
      readOnly={props.readOnly}
      disabled={props.disabled}
      // Prose fields (commit message, notes) opt in to spell check; everything else is code-like text
      spellCheck={props.spellCheck === true}
      autoCorrect="off"
      autoCapitalize={getAutoCapitalize(props.spellCheck)}
      aria-label={props.ariaLabel}
      data-testid={props.testId}
      onChange={(event) => props.onValueChange?.(event.target.value)}
    />
  );
}

function getAutoCapitalize(isProse: boolean | undefined): "sentences" | "off" {
  if (isProse === true) {
    return "sentences";
  }
  return "off";
}

function getTextAreaClassName(monospace: boolean | undefined): string {
  if (monospace === true) {
    return "ui-textbox ui-textarea ui-mono";
  }
  return "ui-textbox ui-textarea";
}

export interface NumberBoxProps {
  readonly value: number;
  readonly onValueChange: (value: number) => void;
  readonly min?: number | undefined;
  readonly max?: number | undefined;
  readonly step?: number | undefined;
  readonly width?: number | undefined;
  readonly disabled?: boolean | undefined;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
}

export function NumberBox(props: NumberBoxProps): ReactElement {
  return (
    <input
      type="number"
      className="ui-textbox ui-numberbox"
      value={props.value}
      min={props.min}
      max={props.max}
      step={props.step}
      disabled={props.disabled}
      aria-label={props.ariaLabel}
      style={getWidthStyle(props.width)}
      data-testid={props.testId}
      onChange={(event) => {
        const next = Number(event.target.value);
        if (Number.isFinite(next)) {
          props.onValueChange(next);
        }
      }}
    />
  );
}

export interface SelectOption<T extends string> {
  readonly value: T;
  readonly label: string;
  readonly disabled?: boolean | undefined;
}

export interface SelectProps<T extends string> {
  readonly value: T;
  readonly options: readonly SelectOption<T>[];
  readonly onValueChange: (value: T) => void;
  readonly disabled?: boolean | undefined;
  readonly width?: number | string | undefined;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
}

export function Select<T extends string>(props: SelectProps<T>): ReactElement {
  return (
    <select
      className="ui-select"
      value={props.value}
      disabled={props.disabled}
      aria-label={props.ariaLabel}
      style={getWidthStyle(props.width)}
      data-testid={props.testId}
      onChange={(event) => props.onValueChange(event.target.value as T)}
    >
      {props.options.map(renderSelectOption)}
    </select>
  );
}

function renderSelectOption<T extends string>(option: SelectOption<T>): ReactElement {
  return (
    <option key={option.value} value={option.value} disabled={option.disabled}>
      {option.label}
    </option>
  );
}

export interface ComboBoxProps {
  readonly value: string;
  readonly options: readonly string[];
  readonly onValueChange: (value: string) => void;
  readonly placeholder?: string | undefined;
  readonly disabled?: boolean | undefined;
  readonly width?: number | string | undefined;
  readonly testId?: string | undefined;
  readonly ariaLabel?: string | undefined;
}

/** Editable combo box: free text with suggestions from `options` (the original's `DropDown` ComboBox). */
export function ComboBox(props: ComboBoxProps): ReactElement {
  const listId = useId();
  return (
    <>
      <input
        type="text"
        className="ui-textbox ui-combobox"
        list={listId}
        value={props.value}
        placeholder={props.placeholder}
        disabled={props.disabled}
        aria-label={props.ariaLabel}
        style={getWidthStyle(props.width)}
        data-testid={props.testId}
        onChange={(event) => props.onValueChange(event.target.value)}
      />
      <datalist id={listId}>{props.options.map(renderDatalistOption)}</datalist>
    </>
  );
}

function renderDatalistOption(option: string): ReactElement {
  return <option key={option} value={option} />;
}

export interface GroupBoxProps {
  readonly title?: string | undefined;
  readonly children: ReactNode;
  readonly className?: string | undefined;
}

export function GroupBox(props: GroupBoxProps): ReactElement {
  return (
    <fieldset className={getGroupBoxClassName(props.className)}>
      {renderLegend(props.title)}
      {props.children}
    </fieldset>
  );
}

function getGroupBoxClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-groupbox";
  }
  return `ui-groupbox ${className}`;
}

function renderLegend(title: string | undefined): ReactElement | undefined {
  if (title === undefined) {
    return undefined;
  }
  return <legend>{stripMnemonic(title)}</legend>;
}

export interface FormRowProps {
  readonly label?: string | undefined;
  readonly children: ReactNode;
  readonly hint?: string | undefined;
}

/**
 * One label + control row of a two-column form (the original's `TableLayoutPanel` label/field pair).
 * The row is a `<label>` so the caption names the row's (first) control for assistive technology and
 * clicking the caption focuses it; controls that set their own `aria-label` keep that name.
 */
export function FormRow(props: FormRowProps): ReactElement {
  return (
    <label className="ui-form-row">
      <span className="ui-form-label">{renderRowLabel(props.label)}</span>
      <span className="ui-form-field">
        {props.children}
        {renderHint(props.hint)}
      </span>
    </label>
  );
}

function renderRowLabel(label: string | undefined): string | undefined {
  if (label === undefined) {
    return undefined;
  }
  return stripMnemonic(label);
}

function renderHint(hint: string | undefined): ReactElement | undefined {
  if (hint === undefined) {
    return undefined;
  }
  return <span className="ui-hint">{hint}</span>;
}

export interface SearchFieldProps {
  readonly value: string;
  readonly onValueChange: (value: string) => void;
  readonly placeholder?: string | undefined;
  readonly ariaLabel?: string | undefined;
  readonly testId?: string | undefined;
  readonly width?: number | string | undefined;
  readonly autoFocus?: boolean | undefined;
  /** Extra class on the wrapper (a screen sizes or spaces its own field). */
  readonly className?: string | undefined;
  /** Class of the `<input>` itself, for callers whose tests or styles address it directly. */
  readonly inputClassName?: string | undefined;
  readonly invalid?: boolean | undefined;
  /** The glyph in front: a magnifier (default) or a funnel for a field that filters a list in place. */
  readonly glyph?: "search" | "filter" | undefined;
  /** Values offered while typing (a native suggestion list), e.g. the branch names for a branch filter. */
  readonly suggestions?: readonly string[] | undefined;
  /** Keys typed in the input, for a field that also drives a result list (arrows, Enter, Escape). */
  readonly onKeyDown?: ((event: KeyboardEvent<HTMLInputElement>) => void) | undefined;
  /** Controls inside the field after the input: the option toggles (match case, whole word, …). */
  readonly trailing?: ReactNode | undefined;
}

/**
 * A text field with a magnifier in front (docs/design/mac-refresh `.input-search`): the filter box of
 * the sidebar, the file list, the toolbar. Only the wrapper is bordered; the input inside is bare.
 */
export function SearchField(props: SearchFieldProps): ReactElement {
  return (
    <label className={getSearchFieldClassName(props)} style={getSearchFieldStyle(props.width)}>
      {renderSearchGlyph(props.glyph)}
      <input
        type="text"
        className={getSearchInputClassName(props.inputClassName)}
        value={props.value}
        placeholder={props.placeholder}
        autoFocus={props.autoFocus}
        spellCheck={false}
        autoCorrect="off"
        autoCapitalize="off"
        aria-label={props.ariaLabel}
        aria-invalid={props.invalid}
        data-testid={props.testId}
        list={getSuggestionListId(props)}
        onChange={(event) => props.onValueChange(event.target.value)}
        onKeyDown={props.onKeyDown}
      />
      {renderSuggestions(props)}
      {props.trailing}
    </label>
  );
}

/** A `<datalist>` id is page-global, so it is built from the field's test id (or placeholder) rather than shared. */
function getSuggestionListId(props: SearchFieldProps): string | undefined {
  if (props.suggestions === undefined) {
    return undefined;
  }
  return `suggestions-${props.testId ?? props.placeholder ?? "field"}`;
}

function renderSuggestions(props: SearchFieldProps): ReactElement | undefined {
  if (props.suggestions === undefined) {
    return undefined;
  }
  return (
    <datalist id={getSuggestionListId(props)}>
      {props.suggestions.map((value) => (
        <option key={value} value={value} />
      ))}
    </datalist>
  );
}

function renderSearchGlyph(glyph: "search" | "filter" | undefined): ReactElement {
  if (glyph === "filter") {
    return (
      <svg className="ui-search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M4 5h16l-6 8v5l-4 2v-7Z" />
      </svg>
    );
  }
  return (
    <svg className="ui-search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
      <circle cx="11" cy="11" r="7" />
      <path d="m21 21-4.3-4.3" />
    </svg>
  );
}

function getSearchFieldClassName(props: SearchFieldProps): string {
  const classes = ["ui-search"];
  if (props.invalid === true) {
    classes.push("ui-search-invalid");
  }
  if (props.className !== undefined) {
    classes.push(props.className);
  }
  return classes.join(" ");
}

function getSearchInputClassName(extra: string | undefined): string {
  if (extra === undefined) {
    return "ui-search-input";
  }
  return `ui-search-input ${extra}`;
}

function getSearchFieldStyle(width: number | string | undefined): { readonly width: number | string } | undefined {
  if (width === undefined) {
    return undefined;
  }
  return { width };
}

export interface SearchToggleProps {
  /** What the button shows: `Aa`, `ab`, `.*`, … */
  readonly label: string;
  /** The tooltip and accessible name ("Match case"); the key hint goes in it too. */
  readonly title: string;
  readonly pressed: boolean;
  readonly onToggle: (pressed: boolean) => void;
  readonly testId?: string | undefined;
  /** A toggle that does not apply right now (the title says why); it stays visible so the layout does not jump. */
  readonly disabled?: boolean | undefined;
}

/**
 * A small pressed/unpressed button inside a search field, like the Aa / ab / .* buttons of the VS Code search
 * box. `aria-pressed` carries the state, so it reads as a toggle to assistive technology and to tests.
 */
export function SearchToggle(props: SearchToggleProps): ReactElement {
  return (
    <button
      type="button"
      className={getSearchToggleClassName(props.pressed)}
      aria-pressed={props.pressed}
      aria-label={props.title}
      title={props.title}
      disabled={props.disabled}
      data-testid={props.testId}
      // A mouse press must not take the focus from the input: typing goes on right after a toggle is clicked
      onMouseDown={(event) => event.preventDefault()}
      onClick={() => props.onToggle(!props.pressed)}
    >
      {props.label}
    </button>
  );
}

function getSearchToggleClassName(isPressed: boolean): string {
  if (isPressed) {
    return "ui-search-toggle ui-search-toggle-on";
  }
  return "ui-search-toggle";
}

export interface SpinnerProps {
  readonly size?: number | undefined;
  readonly label?: string | undefined;
}

export function Spinner(props: SpinnerProps): ReactElement {
  const size = getSpinnerSize(props.size);
  return (
    <span className="ui-spinner" role="status" aria-label={props.label} style={{ width: size, height: size }}>
      <span className="ui-spinner-ring" />
    </span>
  );
}

function getSpinnerSize(size: number | undefined): number {
  if (size === undefined) {
    return 16;
  }
  return size;
}

export interface SkeletonProps {
  /** Defaults to "100%" (a full-width text-line placeholder). */
  readonly width?: number | string | undefined;
  /** Defaults to "1em" (one text line's height). */
  readonly height?: number | string | undefined;
  /** A round placeholder (an avatar) instead of a rounded bar (a text line). */
  readonly circle?: boolean | undefined;
  readonly className?: string | undefined;
}

/**
 * A shimmering placeholder bar/circle for content that's still loading (design-system.html
 * "Skeleton & empty state"): a revision grid row before the first batch of commits arrives, an
 * avatar or line of text not fetched yet. Never shown alongside real content for the same spot —
 * callers swap one for the other, they don't overlap.
 */
export function Skeleton(props: SkeletonProps): ReactElement {
  const classes = props.className === undefined ? "ui-skeleton" : `ui-skeleton ${props.className}`;
  return (
    <span
      className={getSkeletonClassName(classes, props.circle === true)}
      style={getSkeletonStyle(props)}
      aria-hidden="true"
    />
  );
}

function getSkeletonStyle(props: SkeletonProps): { readonly width: number | string; readonly height: number | string } {
  return { width: getSkeletonSize(props.width, "100%"), height: getSkeletonSize(props.height, "1em") };
}

function getSkeletonSize(size: number | string | undefined, fallback: string): number | string {
  if (size === undefined) {
    return fallback;
  }
  return size;
}

function getSkeletonClassName(base: string, circle: boolean): string {
  if (circle) {
    return `${base} ui-skeleton-circle`;
  }
  return base;
}

export type BannerTone = "info" | "warning" | "error" | "success";

export interface BannerAction {
  readonly id: string;
  readonly label: string;
  readonly onClick: () => void;
  readonly disabled?: boolean | undefined;
}

export interface BannerProps {
  readonly tone?: BannerTone | undefined;
  readonly icon?: string | undefined;
  readonly message: ReactNode;
  readonly actions?: readonly BannerAction[] | undefined;
  readonly testId?: string | undefined;
}

/** A full-width notification strip with buttons (the original's `InteractiveGitActionControl`). */
export function Banner(props: BannerProps): ReactElement {
  return (
    <div className={`ui-banner ui-banner-${getBannerTone(props.tone)}`} role="status" data-testid={props.testId}>
      {renderBannerIcon(props.icon)}
      <span className="ui-banner-text">{props.message}</span>
      <span className="ui-banner-actions">{getBannerActions(props.actions).map(renderBannerAction)}</span>
    </div>
  );
}

const EMPTY_ACTIONS: readonly BannerAction[] = [];

function getBannerActions(actions: readonly BannerAction[] | undefined): readonly BannerAction[] {
  if (actions === undefined) {
    return EMPTY_ACTIONS;
  }
  return actions;
}

function getBannerTone(tone: BannerTone | undefined): BannerTone {
  if (tone === undefined) {
    return "info";
  }
  return tone;
}

function renderBannerIcon(icon: string | undefined): ReactElement | undefined {
  if (icon === undefined) {
    return undefined;
  }
  return <Icon name={icon} />;
}

function renderBannerAction(action: BannerAction): ReactElement {
  return <Button key={action.id} label={action.label} size="small" disabled={action.disabled} testId={`banner-${action.id}`} onClick={action.onClick} />;
}

export interface ProgressBarProps {
  /** 0..1; omit for an indeterminate bar. */
  readonly value?: number | undefined;
}

export function ProgressBar(props: ProgressBarProps): ReactElement {
  if (props.value === undefined) {
    return <div className="ui-progress ui-progress-indeterminate" role="progressbar" />;
  }
  const percent = Math.round(Math.min(1, Math.max(0, props.value)) * 100);
  return (
    <div className="ui-progress" role="progressbar" aria-valuenow={percent} aria-valuemin={0} aria-valuemax={100}>
      <div className="ui-progress-fill" style={{ width: `${percent}%` }} />
    </div>
  );
}
