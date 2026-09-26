/**
 * `SegmentedControl`: a small pill group for switching between a few views of the same content
 * (docs/design/mac-refresh `.segmented`), e.g. Unified | Split in the diff toolbar. Unlike `TabControl`
 * it has no pages; the caller decides what the selected id means.
 */
import type { ReactElement } from "react";
import { Icon } from "./icon.js";
import { stripMnemonic } from "./menu-model.js";

export interface SegmentedOption<T extends string> {
  readonly id: T;
  readonly label: string;
  readonly icon?: string | undefined;
  readonly tooltip?: string | undefined;
}

export interface SegmentedControlProps<T extends string> {
  readonly options: readonly SegmentedOption<T>[];
  readonly value: T;
  readonly onValueChange: (value: T) => void;
  readonly ariaLabel: string;
  readonly testId?: string | undefined;
}

export function SegmentedControl<T extends string>(props: SegmentedControlProps<T>): ReactElement {
  return (
    <div className="ui-segmented" role="radiogroup" aria-label={props.ariaLabel} data-testid={props.testId}>
      {props.options.map((option) => renderSegment(option, props))}
    </div>
  );
}

function renderSegment<T extends string>(option: SegmentedOption<T>, props: SegmentedControlProps<T>): ReactElement {
  const isOn = option.id === props.value;
  return (
    <button
      key={option.id}
      type="button"
      role="radio"
      aria-checked={isOn}
      className={getSegmentClassName(isOn)}
      title={option.tooltip}
      data-testid={getSegmentTestId(props.testId, option.id)}
      onClick={() => props.onValueChange(option.id)}
    >
      {renderSegmentIcon(option.icon)}
      <span>{stripMnemonic(option.label)}</span>
    </button>
  );
}

function getSegmentClassName(isOn: boolean): string {
  if (isOn) {
    return "ui-segmented-item ui-segmented-item-on";
  }
  return "ui-segmented-item";
}

function getSegmentTestId(groupId: string | undefined, optionId: string): string | undefined {
  if (groupId === undefined) {
    return undefined;
  }
  return `${groupId}-${optionId}`;
}

function renderSegmentIcon(icon: string | undefined): ReactElement | undefined {
  if (icon === undefined) {
    return undefined;
  }
  return <Icon name={icon} />;
}
