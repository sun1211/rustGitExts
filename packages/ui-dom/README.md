# `@gitext/ui-dom`

DOM screens shared by the desktop renderer and (later) the web app: browse window, revision grid,
left panel, diff viewer, commit dialog, all dialogs, settings pages. Depends only on `@gitext/react`,
`@gitext/tokens`, `@gitext/i18n`, and approved UI libraries. Never imports Electron or a transport
directly; the app shell injects services through a provider.
