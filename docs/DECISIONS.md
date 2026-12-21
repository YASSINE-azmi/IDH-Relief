# Engineering decisions

Each entry records a choice made while building IDH Relief and the reason for it.

## D1 — Continuous integration needs access to the crate repository (2026-12-21)

**Decision:** CI checks out `YASSINE-azmi/IDH-SMC` next to the app, because the app depends on the crate by path until it is published. While the crate repository is private, that checkout needs a repository secret `IDH_SMC_TOKEN` (a read-only token for the crate repository); without it, CI runs once the crate repository is public.

**Rationale:** a path dependency keeps the app and the crate in step during development without publishing pre-release versions; the checkout disappears when the app depends on the published crate.
