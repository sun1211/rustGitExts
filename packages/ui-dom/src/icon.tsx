/**
 * Icons are looked up by name through a resolver the app installs (`IconProvider`), so this package
 * never bundles image files itself — desktop maps names to the original's PNG set via Vite, the web
 * app can map them to something else. An unknown name renders a blank spacer so layout stays aligned.
 */
import { createContext, useContext, type ReactElement, type ReactNode } from "react";

export type IconResolver = (name: string) => string | undefined;

const IconContext = createContext<IconResolver>(() => undefined);

export interface IconProviderProps {
  readonly resolve: IconResolver;
  readonly children: ReactNode;
}

export function IconProvider(props: IconProviderProps): ReactElement {
  return <IconContext.Provider value={props.resolve}>{props.children}</IconContext.Provider>;
}

export interface IconProps {
  readonly name?: string | undefined;
  readonly size?: number | undefined;
  readonly className?: string | undefined;
}

const DEFAULT_ICON_SIZE = 16;

export function Icon(props: IconProps): ReactElement {
  const resolve = useContext(IconContext);
  const size = getIconSize(props.size);
  const url = getIconUrl(resolve, props.name);
  return renderIconElement(url, size, getIconClassName(props.className));
}

function getIconSize(size: number | undefined): number {
  if (size === undefined) {
    return DEFAULT_ICON_SIZE;
  }
  return size;
}

function getIconUrl(resolve: IconResolver, name: string | undefined): string | undefined {
  if (name === undefined) {
    return undefined;
  }
  return resolve(name);
}

function getIconClassName(className: string | undefined): string {
  if (className === undefined) {
    return "ui-icon";
  }
  return `ui-icon ${className}`;
}

function renderIconElement(url: string | undefined, size: number, className: string): ReactElement {
  if (url === undefined) {
    return <span className={`${className} ui-icon-blank`} style={{ width: size, height: size }} aria-hidden="true" />;
  }
  return <img className={className} src={url} width={size} height={size} alt="" draggable={false} />;
}
